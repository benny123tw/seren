use std::{fs, path::PathBuf, sync::OnceLock, time::Instant};
use tauri::{http, Manager, WebviewUrl, WebviewWindowBuilder};

mod gen;
#[cfg(target_os = "macos")]
mod mac;

static CACHE: OnceLock<PathBuf> = OnceLock::new();

fn root() -> PathBuf {
    std::env::var_os("WALL_ROOT").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")))
}

fn env(k: &str) -> String {
    std::env::var(k).unwrap_or_default()
}

#[tauri::command]
fn config() -> serde_json::Value {
    serde_json::json!({
        "run": env("WALL_RUN"),
        "label": env("WALL_LABEL"),
        "mode": env("WALL_MODE"),
        "over": env("WALL_OVER"),
        "nounder": env("WALL_NO_UNDER") == "1",
        "only": env("WALL_ONLY"),
        "seconds": env("WALL_SECONDS").parse::<u32>().unwrap_or(180),
        "native": cfg!(target_os = "macos"),
        "os": std::env::consts::OS,
    })
}

#[tauri::command]
fn manifest() -> Result<serde_json::Value, String> {
    let s = fs::read_to_string(CACHE.get().unwrap().join("manifest.json")).map_err(|e| e.to_string())?;
    serde_json::from_str(&s).map_err(|e| e.to_string())
}

#[tauri::command]
async fn fling(window: tauri::WebviewWindow, x: f64, y: f64, peak: f64, ms: u64) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return mac::fling(window, x, y, peak, ms).await;
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, x, y, peak, ms);
        Err("unsupported".into())
    }
}

#[tauri::command]
async fn memory(window: tauri::WebviewWindow) -> Result<serde_json::Value, String> {
    #[cfg(target_os = "macos")]
    return mac::memory(window).await;
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        Err("unsupported".into())
    }
}

#[tauri::command]
async fn snapshot(window: tauri::WebviewWindow, name: String) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    {
        let out = root().join("results").join(format!("{}.png", name.replace(['/', '.'], "_")));
        fs::create_dir_all(out.parent().unwrap()).map_err(|e| e.to_string())?;
        return mac::snapshot(window, out).await;
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, name);
        Err("unsupported".into())
    }
}

#[tauri::command]
async fn probe(window: tauri::WebviewWindow, height: Option<f64>) -> Result<Vec<(f64, f64)>, String> {
    #[cfg(target_os = "macos")]
    return match height {
        Some(h) => mac::probe_start(&window, h).map(|_| vec![]),
        None => Ok(mac::probe_stop()),
    };
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, height);
        Ok(vec![])
    }
}

#[tauri::command]
async fn watch(window: tauri::WebviewWindow, ms: u64, name: String) -> Result<Vec<(f64, f64, f64, f64, f64, f64)>, String> {
    #[cfg(target_os = "macos")]
    {
        let dir = root().join("results");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        return mac::watch(window, ms, dir.join(format!("{}.png", name.replace(['/', '.'], "_")))).await;
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, ms, name);
        Err("unsupported".into())
    }
}

#[tauri::command]
async fn layers(window: tauri::WebviewWindow) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    return mac::dump(&window);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        Err("unsupported".into())
    }
}

#[tauri::command]
fn progress(line: String) {
    println!("{line}");
}

#[tauri::command]
fn report(app: tauri::AppHandle, data: serde_json::Value) -> Result<(), String> {
    let dir = root().join("results");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let label = data["label"].as_str().filter(|s| !s.is_empty()).unwrap_or("run");
    let path = dir.join(format!("{}.json", label.replace(['/', '.'], "_")));
    fs::write(&path, serde_json::to_string_pretty(&data).unwrap()).map_err(|e| e.to_string())?;
    println!("REPORT {}", path.display());
    app.exit(0);
    Ok(())
}

fn main() {
    let cache = root().join("cache");
    if !cache.join("manifest.json").exists() {
        let t = Instant::now();
        println!("making thumbnails...");
        gen::generate(&cache, 1204);
        println!("done in {:.1} s", t.elapsed().as_secs_f32());
    }
    CACHE.set(cache).unwrap();
    if std::env::args().any(|a| a == "--gen-only") {
        return;
    }

    tauri::Builder::default()
        .register_asynchronous_uri_scheme_protocol("thumb", |_ctx, req, responder| {
            let rel = req.uri().path().trim_start_matches('/').to_string();
            tauri::async_runtime::spawn_blocking(move || {
                let ok = !rel.contains("..") && rel.ends_with(".jpg");
                let body = if ok { fs::read(CACHE.get().unwrap().join(&rel)).ok() } else { None };
                let r = http::Response::builder().header("Access-Control-Allow-Origin", "*");
                responder.respond(match body {
                    Some(b) => r
                        .header("Content-Type", "image/jpeg")
                        .header("Cache-Control", "max-age=31536000, immutable")
                        .body(b)
                        .unwrap(),
                    None => r.status(404).body(Vec::new()).unwrap(),
                });
            });
        })
        .invoke_handler(tauri::generate_handler![config, manifest, fling, memory, snapshot, layers, probe, watch, progress, report])
        .setup(|app| {
            let (mut w, mut h) = (1296.0, 776.0);
            if let Some((a, b)) = env("WALL_SIZE").split_once('x') {
                w = a.parse()?;
                h = b.parse()?;
            }
            let auto = !env("WALL_RUN").is_empty();
            WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("Seren photo wall experiment")
                .inner_size(w, h)
                .center()
                .always_on_top(auto) // WebKit slows down when covered, which spoils the numbers
                .focused(!auto)
                .build()?;
            let _ = app.get_webview_window("main");
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("run");
}

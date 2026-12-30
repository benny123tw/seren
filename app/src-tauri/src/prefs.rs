use crate::{House, Reply, at, shelf::{Fail, Place}, tell};
use seren_core::login::Login;
#[cfg(target_os = "macos")]
use tauri::Manager;
use tauri::{AppHandle, State, WebviewWindow};

/// Settings are a separate window on macOS and a page in the main window on Windows.
pub const WINDOW: &str = "settings";

#[tauri::command(async)]
pub fn folders(h: State<House>) -> Reply<Vec<Place>> {
    Ok(at(&h)?.shelf.places()?)
}

#[tauri::command(async)]
pub fn narrow(w: WebviewWindow, h: State<House>, folder: i64, width: u32) -> Reply<usize> {
    let h = at(&h)?;
    let n = h.shelf.narrow(folder, width)?;
    h.rescan()?;
    tell(&w);
    Ok(n)
}

/// A dev build needs the dev server to show anything, so starting it at login is useless and not offered.
pub fn login(app: &AppHandle) -> Option<Login> {
    if tauri::is_dev() {
        return None;
    }
    let id = &app.config().identifier;
    #[cfg(all(feature = "probe", target_os = "macos"))]
    if let Some(dir) = crate::probe::beside("login") {
        return Login::at(&dir, id).ok();
    }
    Login::new(id).ok()
}

#[tauri::command(async)]
pub fn login_on(app: AppHandle) -> Option<bool> {
    login(&app).map(|l| l.on())
}

#[tauri::command(async)]
pub fn login_set(app: AppHandle, on: bool) -> Reply<()> {
    let l = login(&app).ok_or(Fail { code: "login", message: "打包後的 app 才能用".into() })?;
    Ok(l.set(on)?)
}

/// Built hidden; the page shows itself once it has drawn.
#[tauri::command(async)]
pub fn prefs(app: AppHandle) -> Reply<()> {
    #[cfg(target_os = "macos")]
    open(&app).map_err(|e| Fail { code: "window", message: e.to_string() })?;
    let _ = app;
    Ok(())
}

#[cfg(target_os = "macos")]
fn open(app: &AppHandle) -> tauri::Result<()> {
    use crate::shelf::hold;
    use std::sync::Mutex;
    use tauri::{LogicalPosition, TitleBarStyle, WebviewUrl, WebviewWindowBuilder};
    const SIZE: (f64, f64) = (660.0, 488.0);
    // Tauri does not stop two windows with the same name from being built at once
    static ONE: Mutex<()> = Mutex::new(());
    let _one = hold(&ONE);
    if let Some(w) = app.get_webview_window(WINDOW) {
        // If it is not shown yet, it will show itself once it has drawn
        return if w.is_visible()? { w.set_focus() } else { Ok(()) };
    }
    let w = WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App("index.html".into()))
        .title("設定")
        .inner_size(SIZE.0, SIZE.1)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .title_bar_style(TitleBarStyle::Overlay)
        .hidden_title(true)
        .traffic_light_position(LogicalPosition::new(20.0, 27.0))
        .visible(false);
    let main = app.get_webview_window("main").filter(|w| w.is_visible().unwrap_or(false));
    let w = match main.and_then(|m| Some((m.outer_position().ok()?, m.outer_size().ok()?, m.scale_factor().ok()?))) {
        Some((p, s, k)) => w.position((p.x as f64 + s.width as f64 / 2.0) / k - SIZE.0 / 2.0, (p.y as f64 + s.height as f64 / 2.0) / k - SIZE.1 / 2.0),
        // With no position, the system puts it a bit above center. center() asks for the primary monitor, which crashes on some displays (tao 0.38.1)
        None => w,
    };
    #[cfg(feature = "probe")]
    let w = crate::probe::script(w);
    w.build().map(drop)
}

use crate::{House, Reply, at, shelf::{Fail, Place}, tell};
use seren_core::login::Login;
#[cfg(target_os = "macos")]
use tauri::Manager;
use tauri::{AppHandle, State, WebviewWindow};

/// mac 的設定是另一個視窗，Windows 是主視窗裡的一頁。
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

/// 開發版要靠開發伺服器才有畫面，登入時打開也沒用，所以沒有。
pub fn login(app: &AppHandle) -> Option<Login> {
    if tauri::is_dev() {
        return None;
    }
    let id = &app.config().identifier;
    #[cfg(all(feature = "probe", target_os = "macos"))]
    if let Some(dir) = crate::probe::beside("登入") {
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

/// 建好之後先藏著，網頁畫好了自己打開。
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
    // 同時建兩個同名的視窗，Tauri 不會擋
    static ONE: Mutex<()> = Mutex::new(());
    let _one = hold(&ONE);
    if let Some(w) = app.get_webview_window(WINDOW) {
        // 還沒打開的話，它畫好會自己打開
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
        // 沒給位置，系統會放在中間偏上。center() 會去問主螢幕，有些螢幕問了會當掉（tao 0.38.1）
        None => w,
    };
    #[cfg(feature = "probe")]
    let w = crate::probe::script(w);
    w.build().map(drop)
}

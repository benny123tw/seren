//! 在真的桌面上試看：主視窗收起來，桌面下方留一條小面板，一張一張換。
//! 換桌布是 `Shelf` 的事，這裡只管兩個視窗和要試哪些圖。
use crate::{
    House, Reply, at,
    shelf::{Fail, Tile},
};
use seren_core::{color::Swatch, display::Display};
use serde::Serialize;
use std::{
    sync::{Mutex, MutexGuard},
    time::Duration,
};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

const PANEL: &str = "try";
/// 面板多大、離工作列或 Dock 多遠。
const SIZE: (f64, f64) = (820.0, 146.0);
const GAP: f64 = 20.0;

struct Now {
    display: Display,
    /// 正在看的這張。
    image: i64,
    /// 可以換的圖，照圖牆上的順序。
    list: Vec<i64>,
    /// 主視窗本來是全螢幕，結束後要放回去。
    full: bool,
}
#[derive(Default)]
pub struct Trial {
    now: Mutex<Option<Now>>,
    /// 換圖和結束一次只做一件。不然剛按下一張就按 Esc，會先還原、又換成下一張，桌布就回不去了。
    turn: Mutex<()>,
}

impl Trial {
    fn now(&self) -> MutexGuard<'_, Option<Now>> {
        self.now.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn turn(&self) -> MutexGuard<'_, ()> {
        self.turn.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn on(&self) -> bool {
        self.now().is_some()
    }
}

/// 面板要的東西。
#[derive(Serialize)]
pub struct Info {
    screen: String,
    /// 試的是主螢幕，介面的顏色要跟著圖變。
    main: bool,
    tiles: Vec<Tile>,
    image: i64,
    palette: Vec<Swatch>,
}

/// 試看結束，告訴主視窗。
#[derive(Clone, Serialize)]
struct Tried {
    image: i64,
    kept: bool,
    fail: Option<Fail>,
}

fn trouble(e: tauri::Error) -> Fail {
    Fail { code: "window", message: e.to_string() }
}

#[tauri::command(async)]
pub fn try_start(app: AppHandle, h: State<House>, trial: State<Trial>, display: String, image: i64, list: Vec<i64>) -> Reply<()> {
    let shelf = &at(&h)?.shelf;
    let _turn = trial.turn();
    if trial.on() {
        return Ok(());
    }
    let display = shelf.display(&display)?;
    shelf.try_on(&display.id, image)?;
    *trial.now() = Some(Now { display, image, list, full: false });
    if let Err(e) = panel(&app) {
        *trial.now() = None;
        shelf.try_back()?;
        return Err(trouble(e));
    }
    Ok(())
}

#[tauri::command(async)]
pub fn try_info(h: State<House>, trial: State<Trial>) -> Reply<Option<Info>> {
    let shelf = &at(&h)?.shelf;
    let (screen, main, image, list) = match &*trial.now() {
        Some(n) => (n.display.name.clone(), n.display.main, n.image, n.list.clone()),
        None => return Ok(None),
    };
    let palette = if main { shelf.palette(image)? } else { shelf.screens()?.into_iter().find(|s| s.main).map(|s| s.palette).unwrap_or_default() };
    Ok(Some(Info { screen, main, tiles: shelf.some(&list), image, palette }))
}

/// 面板畫好了才換它上場，中間不會空一段。
#[tauri::command(async)]
pub fn try_ready(app: AppHandle, trial: State<Trial>, panel: WebviewWindow) -> Reply<()> {
    let main = app.get_webview_window("main");
    // 全螢幕自己占一個空間，看不到桌布，要先離開
    if let Some(w) = &main
        && leave_full(w).map_err(trouble)?
        && let Some(n) = &mut *trial.now()
    {
        n.full = true;
    }
    panel.show().and_then(|_| panel.set_focus()).map_err(trouble)?;
    main.map_or(Ok(()), |w| w.hide()).map_err(trouble)
}

/// 離開全螢幕，等動畫走完。回傳本來是不是全螢幕。
fn leave_full(w: &WebviewWindow) -> tauri::Result<bool> {
    if !w.is_fullscreen().unwrap_or(false) {
        return Ok(false);
    }
    w.set_fullscreen(false)?;
    for _ in 0..30 {
        std::thread::sleep(Duration::from_millis(100));
        if !w.is_fullscreen().unwrap_or(false) {
            break;
        }
    }
    Ok(true)
}

/// 把主視窗收起來。全螢幕時直接收，會留下一個空的空間。
#[cfg(target_os = "macos")]
pub fn tuck(w: &WebviewWindow) {
    let _ = leave_full(w);
    let _ = w.hide();
}

/// 換成這張。回傳它的主色。
#[tauri::command(async)]
pub fn try_show(h: State<House>, trial: State<Trial>, image: i64) -> Reply<Vec<Swatch>> {
    let shelf = &at(&h)?.shelf;
    let _turn = trial.turn();
    let Some(display) = trial.now().as_ref().map(|n| n.display.id.clone()) else { return Ok(vec![]) };
    shelf.try_on(&display, image)?;
    if let Some(n) = &mut *trial.now() {
        n.image = image;
    }
    Ok(shelf.palette(image)?)
}

/// `keep` 是留下現在這張，不然就換回原本的。
#[tauri::command(async)]
pub fn try_end(app: AppHandle, keep: bool) -> Reply<()> {
    end(&app, keep)
}

fn end(app: &AppHandle, keep: bool) -> Reply<()> {
    let (h, trial) = (app.state::<House>(), app.state::<Trial>());
    let shelf = &at(&h)?.shelf;
    let _turn = trial.turn();
    let Some(image) = trial.now().as_ref().map(|n| n.image) else { return Ok(()) };
    if keep {
        shelf.try_keep(image)?; // 留不下來就待在面板上說明
    }
    let Some(now) = trial.now().take() else { return Ok(()) };
    let fail = if keep { None } else { shelf.try_back().err().map(Fail::from) };
    at(&h)?.changed(); // 試看時錯過的輪播，現在補上
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show().and_then(|_| w.set_focus());
        if now.full {
            let _ = w.set_fullscreen(true);
        }
    }
    let _ = app.emit("tried", Tried { image, kept: keep, fail });
    if let Some(p) = app.get_webview_window(PANEL) {
        let _ = p.destroy();
    }
    Ok(())
}

fn panel(app: &AppHandle) -> tauri::Result<()> {
    let (at, size) = place(app)?;
    let w = WebviewWindowBuilder::new(app, PANEL, WebviewUrl::App("index.html".into()))
        .title("試看")
        .inner_size(size.width, size.height)
        .position(at.x, at.y)
        .decorations(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .accept_first_mouse(true)
        .visible(false);
    #[cfg(target_os = "macos")]
    let w = {
        use tauri::window::{Effect, EffectState, EffectsBuilder};
        // 後面是桌面，不是網頁，CSS 模糊不到，要用系統的玻璃
        w.transparent(true).effects(EffectsBuilder::new().effect(Effect::Popover).state(EffectState::Active).radius(18.0).build())
    };
    #[cfg(all(feature = "probe", target_os = "macos"))]
    let w = crate::probe::script(w);
    let w = w.build()?;
    #[cfg(target_os = "macos")]
    stay(&w);
    // 從別的地方被關掉（例如 ⌘W）也要換回原本的桌布
    let app = app.clone();
    w.on_window_event(move |e| {
        if let WindowEvent::CloseRequested { api, .. } = e {
            api.prevent_close();
            let app = app.clone();
            std::thread::spawn(move || end(&app, false));
        }
    });
    Ok(())
}

/// 試看的那個螢幕下方正中間，讓開 Dock 和工作列。
fn place(app: &AppHandle) -> tauri::Result<(LogicalPosition<f64>, LogicalSize<f64>)> {
    let trial = app.state::<Trial>();
    let frame = trial.now().as_ref().map(|n| n.display.frame);
    // mac 的排列用點，Windows 用像素；Tauri 的都是像素
    let unit = |k: f64| if cfg!(target_os = "macos") { k } else { 1.0 };
    let here = app.available_monitors()?.into_iter().find(|m| {
        let (p, k) = (m.position(), unit(m.scale_factor()));
        frame.is_some_and(|f| (f.x - p.x as f64 / k).abs() < 2.0 && (f.y - p.y as f64 / k).abs() < 2.0)
    });
    let here = match here {
        Some(m) => Some(m),
        None => app.primary_monitor()?,
    };
    let Some(m) = here else { return Ok((LogicalPosition::new(0.0, 0.0), LogicalSize::new(SIZE.0, SIZE.1))) };
    let (k, area) = (m.scale_factor(), m.work_area());
    let (x, y) = (area.position.x as f64 / k, area.position.y as f64 / k);
    let (w, h) = (area.size.width as f64 / k, area.size.height as f64 / k);
    let wide = SIZE.0.min(w - GAP * 2.0);
    Ok((LogicalPosition::new(x + (w - wide) / 2.0, y + h - SIZE.1 - GAP), LogicalSize::new(wide, SIZE.1)))
}

/// 使用者按「顯示桌面」把其他視窗推開時，面板留在原地。
#[cfg(target_os = "macos")]
fn stay(w: &WebviewWindow) {
    use objc2::{msg_send, runtime::AnyObject};
    const STATIONARY: usize = 1 << 4;
    let _ = w.with_webview(|v| unsafe {
        let win: *mut AnyObject = v.ns_window().cast();
        let _: () = msg_send![win, setCollectionBehavior: STATIONARY];
    });
}

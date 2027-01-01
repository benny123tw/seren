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

pub const PANEL: &str = "try";
const SIZE: (f64, f64) = (820.0, 146.0);
const GAP: f64 = 20.0;

struct Now {
    display: Display,
    image: i64,
    list: Vec<i64>,
    full: bool,
}
#[derive(Default)]
pub struct Trial {
    now: Mutex<Option<Now>>,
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

#[derive(Serialize)]
pub struct Info {
    screen: String,
    main: bool,
    tiles: Vec<Tile>,
    image: i64,
    palette: Vec<Swatch>,
}

#[derive(Clone, Serialize)]
struct Tried {
    image: i64,
    kept: bool,
    /// False when what was kept had been up before the try-on.
    changed: bool,
    fail: Option<Fail>,
}

pub fn trouble(e: tauri::Error) -> Fail {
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
    crate::tray::away(&app);
    shelf.try_on(&display.id, image)?;
    at(&h)?.changed();
    *trial.now() = Some(Now { display, image, list, full: false });
    if let Err(e) = panel(&app) {
        *trial.now() = None;
        shelf.try_back()?;
        at(&h)?.changed();
        return Err(trouble(e));
    }
    crate::tray::away(&app);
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

#[tauri::command(async)]
pub fn try_ready(app: AppHandle, trial: State<Trial>, panel: WebviewWindow) -> Reply<()> {
    let main = app.get_webview_window("main");
    // Full screen has a Space of its own that hides the wallpaper, so leave it first
    if let Some(w) = &main
        && leave_full(w).map_err(trouble)?
        && let Some(n) = &mut *trial.now()
    {
        n.full = true;
    }
    if let Some(w) = app.get_webview_window(crate::prefs::WINDOW) {
        let _ = w.close();
    }
    panel.show().and_then(|_| panel.set_focus()).map_err(trouble)?;
    main.map_or(Ok(()), |w| w.hide()).map_err(trouble)
}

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

/// Hiding a full-screen window on macOS leaves an empty Space behind.
pub fn tuck(w: &WebviewWindow) {
    let _ = leave_full(w);
    let _ = w.hide();
}

#[tauri::command(async)]
pub fn try_show(h: State<House>, trial: State<Trial>, image: i64) -> Reply<Vec<Swatch>> {
    let shelf = &at(&h)?.shelf;
    let _turn = trial.turn();
    let Some(display) = trial.now().as_ref().map(|n| n.display.id.clone()) else { return Ok(vec![]) };
    shelf.try_on(&display, image)?;
    at(&h)?.changed();
    if let Some(n) = &mut *trial.now() {
        n.image = image;
    }
    Ok(shelf.palette(image)?)
}

#[tauri::command(async)]
pub fn try_end(app: AppHandle, keep: bool) -> Reply<()> {
    end(&app, keep)
}

fn end(app: &AppHandle, keep: bool) -> Reply<()> {
    let (h, trial) = (app.state::<House>(), app.state::<Trial>());
    let shelf = &at(&h)?.shelf;
    let _turn = trial.turn();
    let Some(image) = trial.now().as_ref().map(|n| n.image) else { return Ok(()) };
    let changed = keep && shelf.try_keep(image)?;
    let Some(now) = trial.now().take() else { return Ok(()) };
    let fail = if keep { None } else { shelf.try_back().err().map(Fail::from) };
    at(&h)?.changed();
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show().and_then(|_| w.set_focus());
        if now.full {
            let _ = w.set_fullscreen(true);
        }
    }
    let _ = app.emit("tried", Tried { image, kept: keep, changed, fail });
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
        .minimizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .accept_first_mouse(true)
        .browser_accelerator_keys(false)
        .visible(false);
    #[cfg(target_os = "macos")]
    let w = {
        use tauri::window::{Effect, EffectState, EffectsBuilder};
        // Behind it is the desktop, not the page, so CSS can't blur it; use the system's glass
        w.transparent(true).effects(EffectsBuilder::new().effect(Effect::Popover).state(EffectState::Active).radius(18.0).build())
    };
    #[cfg(all(feature = "probe", target_os = "macos"))]
    let w = crate::probe::script(w);
    let w = w.build()?;
    #[cfg(target_os = "macos")]
    stay(&w);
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

fn place(app: &AppHandle) -> tauri::Result<(LogicalPosition<f64>, LogicalSize<f64>)> {
    let trial = app.state::<Trial>();
    let frame = trial.now().as_ref().map(|n| n.display.frame);
    // The display layout is in points on macOS and pixels on Windows; Tauri's is always pixels
    let unit = |k: f64| if cfg!(target_os = "macos") { k } else { 1.0 };
    let here = app.available_monitors()?.into_iter().find(|m| {
        let (p, k) = (m.position(), unit(m.scale_factor()));
        frame.is_some_and(|f| (f.x - p.x as f64 / k).abs() < 2.0 && (f.y - p.y as f64 / k).abs() < 2.0)
    });
    let here = match here {
        Some(m) => Some(m),
        // Asking for the primary monitor can crash on macOS (see prefs.rs); the first in the list is the primary
        None if cfg!(target_os = "macos") => app.available_monitors()?.into_iter().next(),
        None => app.primary_monitor()?,
    };
    let Some(m) = here else { return Ok((LogicalPosition::new(0.0, 0.0), LogicalSize::new(SIZE.0, SIZE.1))) };
    let (k, area) = (m.scale_factor(), m.work_area());
    let (x, y) = (area.position.x as f64 / k, area.position.y as f64 / k);
    let (w, h) = (area.size.width as f64 / k, area.size.height as f64 / k);
    let wide = SIZE.0.min(w - GAP * 2.0);
    Ok((LogicalPosition::new(x + (w - wide) / 2.0, y + h - SIZE.1 - GAP), LogicalSize::new(wide, SIZE.1)))
}

#[cfg(target_os = "macos")]
fn stay(w: &WebviewWindow) {
    use objc2::{msg_send, runtime::AnyObject};
    const STATIONARY: usize = 1 << 4;
    // always_on_top is level 3, the same as other apps' floating windows, which would cover it
    const ABOVE_FLOATING: isize = 5;
    let _ = w.with_webview(|v| unsafe {
        let win: *mut AnyObject = v.ns_window().cast();
        let _: () = msg_send![win, setCollectionBehavior: STATIONARY];
        let _: () = msg_send![win, setLevel: ABOVE_FLOATING];
    });
}

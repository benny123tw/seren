use crate::{House, Reply, albums::Glance, at, emerge, shelf::hold, tell, trial, update};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, Rect, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
    tray::{MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
};

pub const WINDOW: &str = "tray";
const SIZE: (f64, f64) = (352.0, 362.0);
/// One more line in the menu, when there is a new version.
const LINE: f64 = 32.0;
const GAP: f64 = if cfg!(target_os = "macos") { 6.0 } else { 12.0 };
/// System menus open on press; the Windows system tray opens on release.
const PRESS: MouseButtonState = if cfg!(target_os = "macos") { MouseButtonState::Down } else { MouseButtonState::Up };
const JUST: Duration = Duration::from_millis(300);
static GONE: Mutex<Option<Instant>> = Mutex::new(None);
const LATE: Duration = Duration::from_millis(150);
/// The icon was clicked and the window is not shown yet.
static WANTED: Mutex<Option<Instant>> = Mutex::new(None);

/// Its name inside the app
pub const ICON: &str = "seren";

pub fn set(app: &AppHandle) -> tauri::Result<()> {
    let t = TrayIconBuilder::with_id(ICON).tooltip("Seren").on_tray_icon_event(|t, e| {
        if let TrayIconEvent::Click { rect, button_state, .. } = e
            && button_state == PRESS
        {
            let t = t.clone();
            // On Windows, building a window inside the event handler deadlocks
            std::thread::spawn(move || {
                if let Err(e) = toggle(&t, rect) {
                    eprintln!("could not open the popover: {e}");
                }
            });
        }
    });
    #[cfg(target_os = "macos")]
    let t = t.icon_templated(tauri::include_image!("icons/menubar.png"));
    #[cfg(not(target_os = "macos"))]
    let t = t.icon(app.default_window_icon().cloned().unwrap_or(tauri::include_image!("icons/32x32.png")));
    t.build(app).map(drop)
}

fn toggle(t: &TrayIcon, icon: Rect) -> tauri::Result<()> {
    let app = t.app_handle();
    if app.state::<trial::Trial>().on() {
        return app.get_webview_window(trial::PANEL).map_or(Ok(()), |w| w.unminimize().and_then(|_| w.set_focus()));
    }
    static ONE: Mutex<()> = Mutex::new(());
    let _one = hold(&ONE);
    // Clicking the icon while it is open hides the window first through lost focus; don't reopen it
    if hold(&GONE).is_some_and(|t| t.elapsed() < JUST) {
        return Ok(());
    }
    let high = SIZE.1 + if update::offered(app) { LINE } else { 0.0 };
    let put = |w: &WebviewWindow| {
        w.set_size(LogicalSize::new(SIZE.0, high))?;
        spot(t, icon).map_or(Ok(()), |s| place(w, s.corner(high)))
    };
    let Some(w) = app.get_webview_window(WINDOW) else {
        *hold(&WANTED) = Some(Instant::now());
        return put(&build(app)?);
    };
    if w.is_visible()? {
        return hide(&w);
    }
    put(&w)?;
    *hold(&WANTED) = Some(Instant::now());
    w.emit("glance", ())?;
    // The page calls `tray_ready` once it has reloaded. Hidden for long it may be asleep, so show it if that takes too long
    std::thread::sleep(LATE);
    show(&w)
}

/// Another app was clicked. Also cancels a pending show, but not for the click on the icon itself.
#[cfg(target_os = "macos")]
fn elsewhere(w: &WebviewWindow) {
    if w.is_visible().unwrap_or(false) {
        let _ = hide(w);
    } else {
        let _ = hold(&WANTED).take_if(|t| t.elapsed() > LATE);
    }
}

fn hide(w: &WebviewWindow) -> tauri::Result<()> {
    *hold(&WANTED) = None;
    *hold(&GONE) = Some(Instant::now());
    w.hide()
}

pub fn away(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(WINDOW) {
        let _ = hide(&w);
    }
}

/// Hidden when first built; the page calls `tray_ready` once it has drawn.
fn build(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let w = WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App("index.html".into()))
        .title("Seren")
        .inner_size(SIZE.0, SIZE.1)
        .decorations(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .accept_first_mouse(true)
        .browser_accelerator_keys(false)
        .focused(false)
        .visible(false);
    #[cfg(target_os = "macos")]
    let w = {
        use tauri::window::{Effect, EffectState, EffectsBuilder};
        w.transparent(true).effects(EffectsBuilder::new().effect(Effect::Popover).state(EffectState::Active).radius(18.0).build())
    };
    #[cfg(all(feature = "probe", target_os = "macos"))]
    let w = crate::probe::script(w);
    let w = w.build()?;
    #[cfg(target_os = "macos")]
    mac::float(&w)?;
    let me = w.clone();
    w.on_window_event(move |e| match e {
        WindowEvent::Focused(false) => _ = hide(&me),
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            let _ = hide(&me);
        }
        _ => {}
    });
    Ok(w)
}

/// Stays away during a try-on: its buttons would change the wallpaper being tried.
fn show(w: &WebviewWindow) -> tauri::Result<()> {
    let trying = || w.state::<trial::Trial>().on();
    if hold(&WANTED).take().is_none() || trying() {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    mac::show(w)?;
    #[cfg(not(target_os = "macos"))]
    w.show().and_then(|_| w.set_focus())?;
    if trying() { hide(w) } else { Ok(()) }
}

/// Left, top, width, height. Points on macOS, pixels on Windows.
type Area = [f64; 4];

#[derive(Clone, Copy)]
struct Spot {
    icon: Area,
    screen: Area,
    /// Without the menu bar, Dock or taskbar.
    work: Area,
    scale: f64,
}

impl Spot {
    /// Below the icon if it is in the top half of the screen, above it if in the bottom half.
    fn corner(&self, high: f64) -> (f64, f64) {
        let Spot { icon: [ix, iy, iw, ih], screen: [_, sy, _, sh], work: [x, y, w, h], scale } = *self;
        let (gap, wide, high) = (GAP * scale, SIZE.0 * scale, high * scale);
        let left = (ix + iw / 2.0 - wide / 2.0).min(x + w - wide - gap).max(x + gap);
        let top = if iy + ih / 2.0 < sy + sh / 2.0 { y.max(iy + ih) + gap } else { (y + h).min(iy) - high - gap };
        (left, top)
    }
}

/// The event's position is already scaled, so with mixed scale factors it can't identify the screen; ask the icon's window instead.
#[cfg(target_os = "macos")]
fn spot(t: &TrayIcon, _: Rect) -> Option<Spot> {
    mac::spot(t)
}
#[cfg(not(target_os = "macos"))]
fn spot(t: &TrayIcon, icon: Rect) -> Option<Spot> {
    let (p, s) = (icon.position.to_physical::<f64>(1.0), icon.size.to_physical::<f64>(1.0));
    let (x, y) = (p.x + s.width / 2.0, p.y + s.height / 2.0);
    let area = |p: &tauri::PhysicalPosition<i32>, s: &tauri::PhysicalSize<u32>| [p.x as f64, p.y as f64, s.width as f64, s.height as f64];
    let has = |m: &tauri::Monitor| {
        let [l, t, w, h] = area(m.position(), m.size());
        (l..l + w).contains(&x) && (t..t + h).contains(&y)
    };
    let app = t.app_handle();
    let m = app.available_monitors().ok()?.into_iter().find(has).or_else(|| app.primary_monitor().ok()?)?;
    let work = m.work_area();
    Some(Spot { icon: [p.x, p.y, s.width, s.height], screen: area(m.position(), m.size()), work: area(&work.position, &work.size), scale: m.scale_factor() })
}

#[cfg(target_os = "macos")]
fn place(w: &WebviewWindow, (x, y): (f64, f64)) -> tauri::Result<()> {
    w.set_position(tauri::LogicalPosition::new(x, y))
}
#[cfg(not(target_os = "macos"))]
fn place(w: &WebviewWindow, (x, y): (f64, f64)) -> tauri::Result<()> {
    w.set_position(tauri::PhysicalPosition::new(x.round() as i32, y.round() as i32))
}

#[tauri::command(async)]
pub fn tray_ready(w: WebviewWindow) -> tauri::Result<()> {
    show(&w)
}

#[tauri::command(async)]
pub fn glance(h: State<House>) -> Reply<Glance> {
    Ok(at(&h)?.shelf.glance()?)
}

#[tauri::command(async)]
pub fn halt(w: WebviewWindow, h: State<House>, display: String, on: bool) -> Reply<()> {
    let h = at(&h)?;
    let done = h.shelf.halt(&display, on);
    h.changed();
    tell(&w);
    Ok(done?)
}

#[tauri::command(async)]
pub fn ban(w: WebviewWindow, h: State<House>, image: i64, on: bool, display: Option<String>) -> Reply<()> {
    let h = at(&h)?;
    let done = h.shelf.ban(image, on, display.as_deref());
    h.changed();
    tell(&w);
    Ok(done?)
}

#[tauri::command(async)]
pub fn unban(w: WebviewWindow, h: State<House>, image: i64) -> Reply<()> {
    let h = at(&h)?;
    let done = h.shelf.unban(image);
    h.changed();
    tell(&w);
    Ok(done?)
}

#[tauri::command(async)]
pub fn see(app: AppHandle, image: Option<i64>) -> Reply<()> {
    emerge(&app).and_then(|_| image.map_or(Ok(()), |i| app.emit_to("main", "see", i))).map_err(trial::trouble)
}

#[tauri::command(async)]
pub fn leave(app: AppHandle) {
    app.exit(0);
}

#[cfg(target_os = "macos")]
mod mac {
    use super::{Spot, elsewhere};
    use block2::RcBlock;
    use objc2::{
        class, msg_send,
        rc::Retained,
        runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel},
        sel,
    };
    use objc2_foundation::NSRect;
    use std::{ptr::NonNull, sync::LazyLock};
    use tauri::{WebviewWindow, tray::TrayIcon};

    const NONACTIVATING: usize = 1 << 7;
    const EVERY_SPACE: usize = 1 << 0;
    const OUT_OF_CYCLE: usize = 1 << 6;
    const OVER_FULL_SCREEN: usize = 1 << 8;
    const STATUS_LEVEL: isize = 25;
    const LEFT_RIGHT_OTHER_DOWN: u64 = 1 << 1 | 1 << 3 | 1 << 25;

    static PANEL: LazyLock<&'static AnyClass> = LazyLock::new(|| {
        extern "C-unwind" fn yes(_: &AnyObject, _: Sel) -> Bool {
            Bool::YES
        }
        let mut c = ClassBuilder::new(c"SerenPanel", class!(NSPanel)).expect("the name is unused");
        // A window without a title bar gets no keyboard input by default
        unsafe { c.add_method(sel!(canBecomeKeyWindow), yes as extern "C-unwind" fn(_, _) -> _) };
        c.register()
    });

    /// A normal window that takes the keyboard activates the whole app and brings the main window forward. `NSPanel` doesn't, but Tauri can't build one, so the class is swapped afterwards.
    /// By the rules the new class should subclass the original, but then AppKit aborts. `NSPanel` stores nothing of its own and is the same size, so the swap touches no other memory.
    pub fn float(w: &WebviewWindow) -> tauri::Result<()> {
        let me = w.clone();
        w.with_webview(move |v| unsafe {
            let win = &*v.ns_window().cast::<AnyObject>();
            if class!(NSPanel).instance_variables().is_empty() && PANEL.instance_size() == win.class().instance_size() {
                AnyObject::set_class(win, *PANEL);
                let mask: usize = msg_send![win, styleMask];
                let _: () = msg_send![win, setStyleMask: mask | NONACTIVATING];
                let _: () = msg_send![win, setHidesOnDeactivate: false];
            }
            // Changing the style after the window is built doesn't make the system record "clicks don't activate"; only this private method does
            let can: bool = msg_send![win, respondsToSelector: sel!(_setPreventsActivation:)];
            if can {
                let _: () = msg_send![win, _setPreventsActivation: true];
            }
            let _: () = msg_send![win, setLevel: STATUS_LEVEL];
            let _: () = msg_send![win, setCollectionBehavior: EVERY_SPACE | OUT_OF_CYCLE | OVER_FULL_SCREEN];
            // We were never activated, so clicking back into the other app may not take focus away
            let away = RcBlock::new(move |_: NonNull<AnyObject>| elsewhere(&me));
            let _: *mut AnyObject = msg_send![class!(NSEvent), addGlobalMonitorForEventsMatchingMask: LEFT_RIGHT_OTHER_DOWN, handler: &*away];
        })
    }

    pub fn show(w: &WebviewWindow) -> tauri::Result<()> {
        w.with_webview(|v| unsafe {
            let win = &*v.ns_window().cast::<AnyObject>();
            let _: () = msg_send![win, orderFrontRegardless];
            let _: () = msg_send![win, makeKeyWindow];
        })
    }

    pub fn spot(t: &TrayIcon) -> Option<Spot> {
        let find = |item: &AnyObject| unsafe {
            let button: *mut AnyObject = msg_send![item, button];
            let win: *mut AnyObject = msg_send![button.as_ref()?, window];
            let screen: *mut AnyObject = msg_send![win.as_ref()?, screen];
            let all: *mut AnyObject = msg_send![class!(NSScreen), screens];
            let first: *mut AnyObject = msg_send![all.as_ref()?, firstObject];
            let (screen, whole): (_, NSRect) = (screen.as_ref()?, msg_send![first.as_ref()?, frame]);
            let area = |r: NSRect| [r.origin.x, whole.size.height - r.origin.y - r.size.height, r.size.width, r.size.height];
            Some(Spot { icon: area(msg_send![win, frame]), screen: area(msg_send![screen, frame]), work: area(msg_send![screen, visibleFrame]), scale: 1.0 })
        };
        t.with_inner_tray_icon(move |t| t.ns_status_item().and_then(|i| find(unsafe { &*Retained::as_ptr(&i).cast() }))).ok()?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_stays_next_to_the_icon_and_on_its_screen() {
        let bar = |x: f64| Spot { icon: [x, -98.0, 34.0, 30.0], screen: [1512.0, -98.0, 1920.0, 1080.0], work: [1512.0, -68.0, 1920.0, 1050.0], scale: 1.0 }.corner(SIZE.1);
        assert_eq!(bar(2400.0), (2417.0 - SIZE.0 / 2.0, -68.0 + GAP));
        assert_eq!(bar(3390.0).0, 3432.0 - SIZE.0 - GAP);
        assert_eq!(bar(1520.0).0, 1512.0 + GAP);

        let taskbar = Spot { icon: [3000.0, 2090.0, 48.0, 48.0], screen: [0.0, 0.0, 3840.0, 2160.0], work: [0.0, 0.0, 3840.0, 2070.0], scale: 1.5 };
        assert_eq!(taskbar.corner(SIZE.1), (3024.0 - SIZE.0 * 0.75, 2070.0 - (SIZE.1 + GAP) * 1.5));
        assert_eq!(taskbar.corner(SIZE.1 + LINE).1, taskbar.corner(SIZE.1).1 - LINE * 1.5, "the longer one grows away from the taskbar");
    }
}

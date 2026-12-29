use crate::{House, Reply, albums::Glance, at, emerge, shelf::hold, tell, trial};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{
    AppHandle, Emitter, Manager, Rect, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
    image::Image,
    tray::{MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
};

pub const WINDOW: &str = "tray";
const SIZE: (f64, f64) = (352.0, 362.0);
const GAP: f64 = if cfg!(target_os = "macos") { 6.0 } else { 12.0 };
/// 系統的選單都是按下去就開，Windows 的系統匣是放開才開。
const PRESS: MouseButtonState = if cfg!(target_os = "macos") { MouseButtonState::Down } else { MouseButtonState::Up };
const JUST: Duration = Duration::from_millis(300);
static GONE: Mutex<Option<Instant>> = Mutex::new(None);
const LATE: Duration = Duration::from_millis(150);
/// 按了圖示，還沒打開。
static WANTED: Mutex<Option<Instant>> = Mutex::new(None);

pub fn set(app: &AppHandle) -> tauri::Result<()> {
    let t = TrayIconBuilder::with_id("seren").tooltip("Seren").on_tray_icon_event(|t, e| {
        if let TrayIconEvent::Click { rect, button_state, .. } = e
            && button_state == PRESS
        {
            let t = t.clone();
            // Windows 在事件裡直接建視窗會卡死
            std::thread::spawn(move || {
                if let Err(e) = toggle(&t, rect) {
                    eprintln!("小視窗打不開：{e}");
                }
            });
        }
    });
    #[cfg(target_os = "macos")]
    let t = t.icon_templated(bars());
    #[cfg(not(target_os = "macos"))]
    let t = match app.default_window_icon() {
        Some(i) => t.icon(i.clone()),
        None => t.icon(bars()),
    };
    t.build(app).map(drop)
}

/// 六條直線，每一點兩個像素。
fn bars() -> Image<'static> {
    const SIZE: (u32, u32) = (36, 44);
    let ink = |x: u32, y: u32| {
        let on = |c: f64| ((x as f64 + 1.0).min(c + 1.7) - (x as f64).max(c - 1.7)).clamp(0.0, 1.0);
        if (11..33).contains(&y) { (0..6).map(|n| on(3.0 + 6.0 * n as f64)).sum::<f64>().min(1.0) } else { 0.0 }
    };
    let px = |(x, y)| [0, 0, 0, (ink(x, y) * 255.0).round() as u8];
    Image::new_owned((0..SIZE.1).flat_map(|y| (0..SIZE.0).map(move |x| (x, y))).flat_map(px).collect(), SIZE.0, SIZE.1)
}

fn toggle(t: &TrayIcon, icon: Rect) -> tauri::Result<()> {
    let app = t.app_handle();
    if app.state::<trial::Trial>().on() {
        return app.get_webview_window(trial::PANEL).map_or(Ok(()), |w| w.unminimize().and_then(|_| w.set_focus()));
    }
    static ONE: Mutex<()> = Mutex::new(());
    let _one = hold(&ONE);
    // 開著時點圖示，視窗會先因為失去焦點收起來，不要又打開
    if hold(&GONE).is_some_and(|t| t.elapsed() < JUST) {
        return Ok(());
    }
    let put = |w: &WebviewWindow| spot(t, icon).map_or(Ok(()), |s| place(w, s.corner()));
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
    // 網頁重讀完會自己叫 `tray_ready`。藏久了可能睡著，等不到就先打開
    std::thread::sleep(LATE);
    show(&w)
}

/// 點了別的 app。還沒打開的也取消，不過要避開按圖示的那一下。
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

/// 第一次建好先藏著，網頁畫好才叫 `tray_ready`。
fn build(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let w = WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App("index.html".into()))
        .title("Seren")
        .inner_size(SIZE.0, SIZE.1)
        .decorations(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .accept_first_mouse(true)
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

/// 試看時不能出來，按了會動到正在試的桌布。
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

/// 左、上、寬、高。mac 用點，Windows 用像素。
type Area = [f64; 4];

#[derive(Clone, Copy)]
struct Spot {
    icon: Area,
    screen: Area,
    /// 扣掉選單列、Dock 或工作列。
    work: Area,
    scale: f64,
}

impl Spot {
    /// 圖示在螢幕上半就放它下面，在下半就放上面。
    fn corner(&self) -> (f64, f64) {
        let Spot { icon: [ix, iy, iw, ih], screen: [_, sy, _, sh], work: [x, y, w, h], scale } = *self;
        let (gap, wide, high) = (GAP * scale, SIZE.0 * scale, SIZE.1 * scale);
        let left = (ix + iw / 2.0 - wide / 2.0).min(x + w - wide - gap).max(x + gap);
        let top = if iy + ih / 2.0 < sy + sh / 2.0 { y.max(iy + ih) + gap } else { (y + h).min(iy) - high - gap };
        (left, top)
    }
}

/// 事件給的位置乘過倍率，幾個螢幕倍率不同時分不出是哪一個，所以直接問圖示的視窗。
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
        let mut c = ClassBuilder::new(c"SerenPanel", class!(NSPanel)).expect("名字沒人用");
        // 沒有標題列的視窗，預設收不到鍵盤
        unsafe { c.add_method(sel!(canBecomeKeyWindow), yes as extern "C-unwind" fn(_, _) -> _) };
        c.register()
    });

    /// 一般視窗收得到鍵盤，就會啟動整個 app，把主視窗也帶到前面。`NSPanel` 不會，但 Tauri 建不出來，只好建好之後換類別。
    /// 照規定新類別要接在原本的下面，可是那樣 AppKit 會自己中止。`NSPanel` 自己沒有存東西，大小也一樣，換了不會動到別的記憶體。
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
            // 視窗建好後才改樣式，系統不會跟著記「點了不啟動」，只有這個沒公開的方法補得上
            let can: bool = msg_send![win, respondsToSelector: sel!(_setPreventsActivation:)];
            if can {
                let _: () = msg_send![win, _setPreventsActivation: true];
            }
            let _: () = msg_send![win, setLevel: STATUS_LEVEL];
            let _: () = msg_send![win, setCollectionBehavior: EVERY_SPACE | OUT_OF_CYCLE | OVER_FULL_SCREEN];
            // 我們沒被啟動，點回原本那個 app 時不一定會失去焦點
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
        let bar = |x: f64| Spot { icon: [x, -98.0, 34.0, 30.0], screen: [1512.0, -98.0, 1920.0, 1080.0], work: [1512.0, -68.0, 1920.0, 1050.0], scale: 1.0 }.corner();
        assert_eq!(bar(2400.0), (2417.0 - SIZE.0 / 2.0, -68.0 + GAP));
        assert_eq!(bar(3390.0).0, 3432.0 - SIZE.0 - GAP);
        assert_eq!(bar(1520.0).0, 1512.0 + GAP);

        let taskbar = Spot { icon: [3000.0, 2090.0, 48.0, 48.0], screen: [0.0, 0.0, 3840.0, 2160.0], work: [0.0, 0.0, 3840.0, 2070.0], scale: 1.5 };
        assert_eq!(taskbar.corner(), (3024.0 - SIZE.0 * 0.75, 2070.0 - (SIZE.1 + GAP) * 1.5));
    }
}

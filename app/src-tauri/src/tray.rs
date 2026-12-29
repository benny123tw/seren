use crate::{House, Reply, albums::Glance, at, emerge, shelf::hold, tell, trial};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{
    AppHandle, Emitter, LogicalPosition, Manager, PhysicalPosition, Position, Rect, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
    image::Image,
    tray::{MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

pub const WINDOW: &str = "tray";
const SIZE: (f64, f64) = (352.0, 362.0);
const GAP: f64 = if cfg!(target_os = "macos") { 6.0 } else { 12.0 };
/// 系統的選單都是按下去就開，Windows 的系統匣是放開才開。
const PRESS: MouseButtonState = if cfg!(target_os = "macos") { MouseButtonState::Down } else { MouseButtonState::Up };
const JUST: Duration = Duration::from_millis(300);
static GONE: Mutex<Option<Instant>> = Mutex::new(None);

pub fn set(app: &AppHandle) -> tauri::Result<()> {
    let t = TrayIconBuilder::with_id("seren").tooltip("Seren").on_tray_icon_event(|t, e| {
        if let TrayIconEvent::Click { rect, button_state, .. } = e
            && button_state == PRESS
        {
            // Windows 在事件裡直接建視窗會卡死
            let app = t.app_handle().clone();
            std::thread::spawn(move || toggle(&app, rect));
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

fn toggle(app: &AppHandle, icon: Rect) -> tauri::Result<()> {
    if app.state::<trial::Trial>().on() {
        return app.get_webview_window(trial::PANEL).map_or(Ok(()), |w| w.set_focus());
    }
    static ONE: Mutex<()> = Mutex::new(());
    let _one = hold(&ONE);
    // 開著時點圖示，視窗會先因為失去焦點收起來，不要又打開
    if hold(&GONE).is_some_and(|t| t.elapsed() < JUST) {
        return Ok(());
    }
    let Some(w) = app.get_webview_window(WINDOW) else {
        return place(app, icon, &build(app)?);
    };
    if w.is_visible()? {
        return hide(&w);
    }
    place(app, icon, &w)?;
    show(&w)?;
    w.emit("glance", ())
}

fn hide(w: &WebviewWindow) -> tauri::Result<()> {
    *hold(&GONE) = Some(Instant::now());
    w.hide()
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

fn show(w: &WebviewWindow) -> tauri::Result<()> {
    #[cfg(target_os = "macos")]
    return mac::show(w);
    #[cfg(not(target_os = "macos"))]
    return w.show().and_then(|_| w.set_focus());
}

/// 圖示在螢幕上半就放它下面，在下半就放上面。
fn place(app: &AppHandle, icon: Rect, w: &WebviewWindow) -> tauri::Result<()> {
    let (p, s) = (icon.position.to_physical::<f64>(1.0), icon.size.to_physical::<f64>(1.0));
    let mid = (p.x + s.width / 2.0, p.y + s.height / 2.0);
    let has = |m: &tauri::Monitor| {
        let (q, z) = (m.position(), m.size());
        (q.x as f64..(q.x as f64 + z.width as f64)).contains(&mid.0) && (q.y as f64..(q.y as f64 + z.height as f64)).contains(&mid.1)
    };
    let here = match app.available_monitors()?.into_iter().find(has) {
        Some(m) => Some(m),
        None => app.primary_monitor()?,
    };
    let Some(m) = here else { return Ok(()) };
    let (k, area) = (m.scale_factor(), m.work_area());
    let (gap, size) = (GAP * k, (SIZE.0 * k, SIZE.1 * k));
    let (left, right) = (area.position.x as f64 + gap, (area.position.x as f64 + area.size.width as f64) - size.0 - gap);
    let (top, bottom) = (area.position.y as f64, area.position.y as f64 + area.size.height as f64);
    let x = (mid.0 - size.0 / 2.0).min(right).max(left);
    let y = if mid.1 < m.position().y as f64 + m.size().height as f64 / 2.0 { top.max(p.y + s.height) + gap } else { bottom.min(p.y) - size.1 - gap };
    // mac 的排列用點，換成像素再換回來，在兩種倍率的螢幕之間會算錯
    w.set_position(if cfg!(target_os = "macos") { Position::Logical(LogicalPosition::new(x / k, y / k)) } else { Position::Physical(PhysicalPosition::new(x.round() as i32, y.round() as i32)) })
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
pub fn see(app: AppHandle, image: Option<i64>) {
    emerge(&app);
    if image.is_some() {
        let _ = app.emit_to("main", "see", image);
    }
}

#[tauri::command(async)]
pub fn leave(app: AppHandle) {
    app.exit(0);
}

#[cfg(target_os = "macos")]
mod mac {
    use objc2::{
        class, msg_send,
        runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel},
        sel,
    };
    use std::sync::LazyLock;
    use tauri::WebviewWindow;

    const NONACTIVATING: usize = 1 << 7;
    const EVERY_SPACE: usize = 1 << 0;
    const OUT_OF_CYCLE: usize = 1 << 6;
    const OVER_FULL_SCREEN: usize = 1 << 8;
    const STATUS_LEVEL: isize = 25;

    static PANEL: LazyLock<&'static AnyClass> = LazyLock::new(|| {
        extern "C-unwind" fn yes(_: &AnyObject, _: Sel) -> Bool {
            Bool::YES
        }
        let mut c = ClassBuilder::new(c"SerenPanel", class!(NSPanel)).expect("名字沒人用");
        // 沒有標題列的視窗，預設收不到鍵盤
        unsafe { c.add_method(sel!(canBecomeKeyWindow), yes as extern "C-unwind" fn(_, _) -> _) };
        c.register()
    });

    /// 一般視窗一打開就會啟動整個 app，把主視窗也帶到前面，而且蓋不到別人的全螢幕。
    /// Tauri 建不出 `NSPanel`，所以建好之後再換掉它的類別。
    pub fn float(w: &WebviewWindow) -> tauri::Result<()> {
        w.with_webview(|v| unsafe {
            let win = &*v.ns_window().cast::<AnyObject>();
            if PANEL.instance_size() > win.class().instance_size() {
                return;
            }
            AnyObject::set_class(win, *PANEL);
            let mask: usize = msg_send![win, styleMask];
            let _: () = msg_send![win, setStyleMask: mask | NONACTIVATING];
            // 視窗建好後才改樣式，系統不會跟著記「點了不啟動」，只有這個沒公開的方法補得上
            let can: bool = msg_send![win, respondsToSelector: sel!(_setPreventsActivation:)];
            if can {
                let _: () = msg_send![win, _setPreventsActivation: true];
            }
            let _: () = msg_send![win, setHidesOnDeactivate: false];
            let _: () = msg_send![win, setLevel: STATUS_LEVEL];
            let _: () = msg_send![win, setCollectionBehavior: EVERY_SPACE | OUT_OF_CYCLE | OVER_FULL_SCREEN];
        })
    }

    pub fn show(w: &WebviewWindow) -> tauri::Result<()> {
        w.with_webview(|v| unsafe {
            let win = &*v.ns_window().cast::<AnyObject>();
            let _: () = msg_send![win, orderFrontRegardless];
            let _: () = msg_send![win, makeKeyWindow];
        })
    }
}

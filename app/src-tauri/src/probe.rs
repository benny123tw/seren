use crate::shelf::{Can, Desk};
use objc2::{class, msg_send, runtime::AnyObject};
use objc2_foundation::{NSPoint, NSRect, NSString};
use seren_core::{Error, Result as Core, desktop::Desktop, display::{Display, Rect}, trash::Bin};
use std::{
    collections::HashMap,
    ffi::c_void,
    path::{Path, PathBuf},
    sync::{Mutex, mpsc},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager, WebviewWindow, WebviewWindowBuilder, Wry};

type Reply<T> = Result<T, String>;

struct Fake(Mutex<HashMap<String, PathBuf>>);

pub fn desk() -> Option<Desk> {
    let on = std::env::var("SEREN_FAKE").ok()?;
    let walls = on.split(':').filter(|s| !s.is_empty()).zip(["1", "2", "3"]).map(|(f, d)| (d.into(), f.into())).collect();
    Some(Box::new(Fake(Mutex::new(walls))))
}

struct Crate(PathBuf);

/// 有假桌面，其他會動到系統的地方也一定要用假的，放在圖庫旁邊。
pub fn beside(what: &str) -> Option<PathBuf> {
    std::env::var_os("SEREN_FAKE")?;
    Some(PathBuf::from(std::env::var_os("SEREN_LIBRARY").expect("假桌面要配暫時的圖庫")).with_extension(what))
}

pub fn bin() -> Option<Can> {
    let dir = beside("垃圾桶")?;
    std::fs::create_dir_all(&dir).expect("開不了假垃圾桶");
    Some(Box::new(Crate(dir)))
}

impl Bin for Crate {
    fn put(&self, file: &Path) -> Core<PathBuf> {
        if !file.exists() {
            return Err(Error::Missing(file.into()));
        }
        let to = self.0.join(file.file_name().unwrap_or_default());
        std::fs::rename(file, &to).map_err(|e| Error::Trash(e.to_string()))?;
        Ok(to)
    }
}

impl Desktop for Fake {
    fn displays(&self) -> Core<Vec<Display>> {
        let d = |id: &str, name: &str, x: f64, y: f64, size: (f64, f64), px, mm| Display {
            id: id.into(),
            name: name.into(),
            main: x == 0.0,
            frame: Rect { x, y, w: size.0, h: size.1 },
            px,
            mm,
        };
        Ok(vec![
            d("1", "內建顯示器", 0.0, 0.0, (1440.0, 900.0), (2880, 1800), (302.0, 189.0)),
            d("2", "34 吋超寬螢幕", 1440.0, -300.0, (3440.0, 1440.0), (3440, 1440), (797.0, 334.0)),
            d("3", "24 吋直立螢幕", 4880.0, -500.0, (1200.0, 1920.0), (1200, 1920), (324.0, 518.0)),
        ])
    }
    fn current(&self, display: &str) -> Option<PathBuf> {
        self.0.lock().unwrap().get(display).cloned()
    }
    fn set(&self, display: &str, file: &Path) -> Core<()> {
        if !file.exists() {
            return Err(Error::Missing(file.into()));
        }
        self.0.lock().unwrap().insert(display.into(), file.into());
        Ok(())
    }
}

/// 視窗擺在最上面，被蓋住時 WebKit 會降速，數字就不準。
pub fn script(window: WebviewWindowBuilder<'_, Wry, AppHandle>) -> WebviewWindowBuilder<'_, Wry, AppHandle> {
    let Some(f) = std::env::var_os("SEREN_SCRIPT") else { return window };
    let js = std::fs::read_to_string(f).expect("讀不到腳本");
    window.initialization_script(js).incognito(true).always_on_top(true).focused(false)
}

#[tauri::command]
pub fn say(line: String) {
    println!("{line}");
}

#[tauri::command]
pub fn quit(app: AppHandle, code: i32) {
    app.exit(code)
}

#[tauri::command(async)]
pub fn full(window: WebviewWindow, on: bool) -> Reply<()> {
    window.set_fullscreen(on).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn size(window: WebviewWindow, w: f64, h: f64) -> Reply<()> {
    window.set_size(tauri::LogicalSize::new(w, h)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn terminate() {
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let nil: *mut AnyObject = std::ptr::null_mut();
        let _: () = msg_send![app, terminate: nil];
    }
}

#[tauri::command]
pub fn reopen() {
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let me: *mut AnyObject = msg_send![app, delegate];
        let _: bool = msg_send![me, applicationShouldHandleReopen: app, hasVisibleWindows: false];
    }
}

/// 真的去按選單，不是假裝收到事件。
#[tauri::command]
pub fn press(top: String, item: String) -> bool {
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let bar: *mut AnyObject = msg_send![app, mainMenu];
        let inside = |m: *mut AnyObject, name: &str| -> (*mut AnyObject, isize) {
            let at: isize = msg_send![m, indexOfItemWithTitle: &*NSString::from_str(name)];
            (m, at)
        };
        let (_, at) = inside(bar, &top);
        if at < 0 {
            return false;
        }
        let head: *mut AnyObject = msg_send![bar, itemAtIndex: at];
        let (menu, at) = inside(msg_send![head, submenu], &item);
        if at >= 0 {
            let _: () = msg_send![menu, performActionForItemAtIndex: at];
        }
        at >= 0
    }
}

unsafe fn seek(view: *mut AnyObject, class: &str) -> Option<*mut AnyObject> {
    if view.is_null() {
        return None;
    }
    if unsafe { (*view).class().name().to_bytes() == class.as_bytes() } {
        return Some(view);
    }
    unsafe {
        let subs: *mut AnyObject = msg_send![view, subviews];
        let n: usize = msg_send![subs, count];
        (0..n).find_map(|i| seek(msg_send![subs, objectAtIndex: i], class))
    }
}

/// 按一下選單列的圖示，從收到滑鼠事件那一步開始都是真的。回傳圖示的位置。
#[tauri::command]
pub fn poke() -> Option<[f64; 4]> {
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let all: *mut AnyObject = msg_send![app, windows];
        let n: usize = msg_send![all, count];
        (0..n).find_map(|i| {
            let win: *mut AnyObject = msg_send![all, objectAtIndex: i];
            let view = seek(msg_send![win, contentView], "TaoTrayTarget")?;
            let (id, f): (isize, NSRect) = (msg_send![win, windowNumber], msg_send![win, frame]);
            let event = |kind: usize| -> *mut AnyObject {
                let nil: *mut AnyObject = std::ptr::null_mut();
                msg_send![class!(NSEvent), mouseEventWithType: kind, location: NSPoint::new(9.0, 9.0), modifierFlags: 0usize, timestamp: 0f64,
                    windowNumber: id, context: nil, eventNumber: 0isize, clickCount: 1isize, pressure: 1f32]
            };
            let _: () = msg_send![view, mouseDown: event(1)];
            let _: () = msg_send![view, mouseUp: event(2)];
            let high = CGDisplayBounds(CGMainDisplayID()).size.height;
            Some([f.origin.x, high - f.origin.y - f.size.height, f.size.width, f.size.height])
        })
    }
}

#[derive(serde::Serialize)]
pub struct Stance {
    /// 系統認為我們在不在最前面。`NSApp.isActive` 只要有視窗收得到鍵盤就是真的，不能用。
    active: bool,
    /// 點小視窗會不會啟動整個 app，看系統記的，不看樣式。
    still: bool,
    dock: bool,
    /// 螢幕最上面的選單是不是我們的。
    bar: bool,
    front: i32,
}

#[tauri::command]
pub fn stance() -> Stance {
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let space: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        let pid = |a: *mut AnyObject| -> i32 { if a.is_null() { 0 } else { msg_send![a, processIdentifier] } };
        let policy: isize = msg_send![app, activationPolicy];
        let me: *mut AnyObject = msg_send![class!(NSRunningApplication), currentApplication];
        let all: *mut AnyObject = msg_send![app, windows];
        let n: usize = msg_send![all, count];
        let still = (0..n).any(|i| {
            let win: *mut AnyObject = msg_send![all, objectAtIndex: i];
            let id: isize = msg_send![win, windowNumber];
            let mut tags = 0u64;
            (*win).class().name() == c"SerenPanel" && CGSGetWindowTags(CGSMainConnectionID(), id as i32, &mut tags, 64) == 0 && tags & 1 << 16 != 0
        });
        Stance {
            active: msg_send![me, isActive],
            still,
            dock: policy == 0,
            bar: pid(msg_send![space, menuBarOwningApplication]) == std::process::id() as i32,
            front: pid(msg_send![space, frontmostApplication]),
        }
    }
}

#[tauri::command(async)]
pub fn windows(app: AppHandle) -> Vec<(String, bool)> {
    app.webview_windows().into_iter().map(|(name, w)| (name, w.is_visible().unwrap_or(false))).collect()
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static CGRectNull: NSRect;
    fn CGEventCreateScrollWheelEvent2(src: *const c_void, units: u32, n: u32, a: i32, b: i32, c: i32) -> *mut c_void;
    fn CGEventSetLocation(e: *mut c_void, p: NSPoint);
    fn CGEventSetIntegerValueField(e: *mut c_void, f: u32, v: i64);
    fn CGMainDisplayID() -> u32;
    fn CGSMainConnectionID() -> i32;
    fn CGSGetWindowTags(link: i32, win: i32, tags: *mut u64, bits: i32) -> i32;
    fn CGDisplayBounds(d: u32) -> NSRect;
    fn CGWindowListCreateImage(r: NSRect, opt: u32, id: u32, img: u32) -> *mut c_void;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(p: *const c_void);
}

const IS_CONTINUOUS: u32 = 88;
const SCROLL_PHASE: u32 = 99;
const MOMENTUM_PHASE: u32 = 123;
const BEGAN: i64 = 1;
const CHANGED: i64 = 2;
const ENDED: i64 = 4;

fn on_webview<T: Send + 'static>(w: &WebviewWindow, f: impl FnOnce(*mut AnyObject) -> T + Send + 'static) -> Result<T, String> {
    let (tx, rx) = mpsc::channel();
    w.with_webview(move |v| {
        let _ = tx.send(f(v.inner().cast()));
    })
    .map_err(|e| e.to_string())?;
    rx.recv_timeout(Duration::from_secs(5)).map_err(|e| e.to_string())
}

fn wheel(w: &WebviewWindow, x: f64, y: f64, dy: i32, phase: i64, momentum: i64) -> Result<(), String> {
    w.with_webview(move |v| unsafe {
        let view: *mut AnyObject = v.inner().cast();
        let nil: *mut AnyObject = std::ptr::null_mut();
        let p: NSPoint = msg_send![view, convertPoint: NSPoint::new(x, y), toView: nil];
        // 事件沒綁視窗時，AppKit 拿螢幕座標當 locationInWindow，所以先換算好。
        let screen_h = CGDisplayBounds(CGMainDisplayID()).size.height;
        let e = CGEventCreateScrollWheelEvent2(std::ptr::null(), 0, 1, dy, 0, 0);
        CGEventSetLocation(e, NSPoint::new(p.x, screen_h - p.y));
        CGEventSetIntegerValueField(e, IS_CONTINUOUS, 1);
        CGEventSetIntegerValueField(e, SCROLL_PHASE, phase);
        CGEventSetIntegerValueField(e, MOMENTUM_PHASE, momentum);
        let ns: *mut AnyObject = msg_send![class!(NSEvent), eventWithCGEvent: e];
        let _: () = msg_send![view, scrollWheel: ns];
        CFRelease(e);
    })
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn fling(window: WebviewWindow, x: f64, y: f64, peak: f64, ms: u64) -> Result<(), String> {
    let w = window;
    tauri::async_runtime::spawn_blocking(move || {
        let tick = Duration::from_micros(8333);
        let (t0, mut last) = (Instant::now(), 0.0);
        let (touch, total) = (0.12, ms as f64 / 1000.0);
        let mut rest = 0.0;
        wheel(&w, x, y, 0, BEGAN, 0)?;
        let mut coasting = false;
        for n in 1.. {
            std::thread::sleep((t0 + tick * n).saturating_duration_since(Instant::now()));
            let t = t0.elapsed().as_secs_f64();
            if t >= total {
                break;
            }
            let v = if t < touch { peak * t / touch } else { peak * (-(t - touch) * 2.2 / (total - touch)).exp() };
            rest += v * (t - last);
            last = t;
            let step = rest.trunc();
            rest -= step;
            if t >= touch && !coasting {
                wheel(&w, x, y, 0, ENDED, 0)?;
                wheel(&w, x, y, step as i32, 0, BEGAN)?;
                coasting = true;
            } else if coasting {
                wheel(&w, x, y, step as i32, 0, CHANGED)?;
            } else {
                wheel(&w, x, y, step as i32, CHANGED, 0)?;
            }
        }
        wheel(&w, x, y, 0, 0, ENDED)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn snapshot(window: WebviewWindow, out: PathBuf) -> Reply<()> {
    on_webview(&window, move |view| unsafe {
        let win: *mut AnyObject = msg_send![view, window];
        let id: isize = msg_send![win, windowNumber];
        let cg = CGWindowListCreateImage(CGRectNull, 8, id as u32, 1);
        if cg.is_null() {
            return Err("截不到視窗".to_string());
        }
        let ok = save_png(cg, &out);
        CFRelease(cg);
        if ok { Ok(()) } else { Err(format!("寫不進 {}", out.display())) }
    })?
}

// 網頁裡的 requestAnimationFrame 只反映主執行緒，WebKit 的捲動另外跑，兩者要分開看。
struct Probe { root: usize, link: usize, height: f64, t0: Instant, out: Vec<(f64, f64)> }
static PROBE: Mutex<Option<Probe>> = Mutex::new(None);

#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    fn CVDisplayLinkCreateWithActiveCGDisplays(out: *mut *mut c_void) -> i32;
    fn CVDisplayLinkSetOutputCallback(l: *mut c_void, cb: CvCallback, user: *mut c_void) -> i32;
    fn CVDisplayLinkStart(l: *mut c_void) -> i32;
    fn CVDisplayLinkStop(l: *mut c_void) -> i32;
    fn CVDisplayLinkRelease(l: *mut c_void);
}
type CvCallback = extern "C" fn(*mut c_void, *const c_void, *const c_void, u64, *mut u64, *mut c_void) -> i32;

unsafe fn find(layer: *mut AnyObject, h: f64, depth: u8) -> Option<*mut AnyObject> {
    let b: NSRect = msg_send![layer, bounds];
    if (b.size.height - h).abs() < 2.0 {
        return Some(layer);
    }
    if depth == 0 {
        return None;
    }
    let subs: *mut AnyObject = msg_send![layer, sublayers];
    let n: usize = if subs.is_null() { 0 } else { msg_send![subs, count] };
    (0..n.min(64)).find_map(|i| {
        let s: *mut AnyObject = msg_send![subs, objectAtIndex: i];
        unsafe { find(s, h, depth - 1) }
    })
}

extern "C" fn tick(_l: *mut c_void, _now: *const c_void, _out: *const c_void, _f: u64, _fo: *mut u64, _u: *mut c_void) -> i32 {
    let mut g = PROBE.lock().unwrap();
    let Some(p) = g.as_mut() else { return 0 };
    let t = p.t0.elapsed().as_secs_f64();
    let y = objc2::rc::autoreleasepool(|_| unsafe {
        let root = p.root as *mut AnyObject;
        find(root, p.height, 20).map_or(f64::NAN, |l| {
            let q: NSPoint = msg_send![l, convertPoint: NSPoint::new(0.0, 0.0), toLayer: root];
            q.y
        })
    });
    p.out.push((t, y));
    0
}

fn probe_start(w: &WebviewWindow, height: f64) -> Result<(), String> {
    let root = on_webview(w, |view| unsafe {
        let l: *mut AnyObject = msg_send![view, layer];
        l as usize
    })?;
    unsafe {
        let mut link = std::ptr::null_mut();
        if CVDisplayLinkCreateWithActiveCGDisplays(&mut link) != 0 {
            return Err("建不出 CVDisplayLink".into());
        }
        *PROBE.lock().unwrap() = Some(Probe { root, link: link as usize, height, t0: Instant::now(), out: vec![] });
        CVDisplayLinkSetOutputCallback(link, tick, std::ptr::null_mut());
        CVDisplayLinkStart(link);
    }
    Ok(())
}

fn probe_stop() -> Vec<(f64, f64)> {
    let Some(p) = PROBE.lock().unwrap().take() else { return vec![] };
    unsafe {
        CVDisplayLinkStop(p.link as *mut c_void);
        CVDisplayLinkRelease(p.link as *mut c_void);
    }
    p.out
}

#[tauri::command]
pub async fn track(window: WebviewWindow, height: Option<f64>) -> Reply<Vec<(f64, f64)>> {
    match height {
        Some(h) => probe_start(&window, h).map(|_| vec![]),
        None => Ok(probe_stop()),
    }
}

unsafe fn save_png(cg: *mut c_void, out: &PathBuf) -> bool {
    objc2::rc::autoreleasepool(|_| {
        let rep: *mut AnyObject = msg_send![class!(NSBitmapImageRep), alloc];
        let rep: *mut AnyObject = msg_send![rep, initWithCGImage: cg];
        let props: *mut AnyObject = msg_send![class!(NSDictionary), dictionary];
        let data: *mut AnyObject = msg_send![rep, representationUsingType: 4usize, properties: props];
        let path = NSString::from_str(&out.to_string_lossy());
        let ok: bool = msg_send![data, writeToFile: &*path, atomically: true];
        let _: () = msg_send![rep, release];
        ok
    })
}

//! 自動檢查用，只有開了 `probe` 才編進來（見 `check.sh`）。
//! 假的桌面讓檢查不會動到真的桌布；模擬捲動、截視窗用到幾個私有介面，不能進正式版。
use crate::shelf::Desk;
use objc2::{class, msg_send, runtime::AnyObject};
use objc2_foundation::{NSPoint, NSRect, NSString};
use seren_core::{Error, Result as Core, desktop::Desktop, display::{Display, Rect}};
use std::{
    collections::HashMap,
    ffi::c_void,
    path::{Path, PathBuf},
    sync::{Mutex, mpsc},
    time::{Duration, Instant},
};
use tauri::{AppHandle, WebviewWindow, WebviewWindowBuilder, Wry};

type Reply<T> = Result<T, String>;

/// 三個螢幕，和設計稿一樣。
struct Fake(Mutex<HashMap<String, PathBuf>>);

/// 有設 `SEREN_FAKE` 才用假的桌面，值是一開始掛著的圖，用冒號分開。
pub fn desk() -> Option<Desk> {
    let on = std::env::var("SEREN_FAKE").ok()?;
    let walls = on.split(':').filter(|s| !s.is_empty()).zip(["1", "2", "3"]).map(|(f, d)| (d.into(), f.into())).collect();
    Some(Box::new(Fake(Mutex::new(walls))))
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

/// 把 `SEREN_SCRIPT` 這支腳本放進網頁裡跑。視窗擺在最上面，被蓋住時 WebKit 會降速，數字就不準。
pub fn script(window: WebviewWindowBuilder<'_, Wry, AppHandle>) -> WebviewWindowBuilder<'_, Wry, AppHandle> {
    let Some(f) = std::env::var_os("SEREN_SCRIPT") else { return window };
    let js = std::fs::read_to_string(f).expect("讀不到腳本");
    // 用無痕視窗，檢查時調的大小和排序才不會變成使用者的設定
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

/// 和按 ⌘Q 走同一條路。
#[tauri::command]
pub fn terminate() {
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let nil: *mut AnyObject = std::ptr::null_mut();
        let _: () = msg_send![app, terminate: nil];
    }
}

/// 和點 Dock 圖示走同一條路。
#[tauri::command]
pub fn reopen() {
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let me: *mut AnyObject = msg_send![app, delegate];
        let _: bool = msg_send![me, applicationShouldHandleReopen: app, hasVisibleWindows: false];
    }
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static CGRectNull: NSRect;
    fn CGEventCreateScrollWheelEvent2(src: *const c_void, units: u32, n: u32, a: i32, b: i32, c: i32) -> *mut c_void;
    fn CGEventSetLocation(e: *mut c_void, p: NSPoint);
    fn CGEventSetIntegerValueField(e: *mut c_void, f: u32, v: i64);
    fn CGMainDisplayID() -> u32;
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

/// 模擬一次觸控板快甩：手指加速 120ms，放開後慣性減速。peak 是每秒像素，負的往下捲。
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

/// 只截這個 app 自己的視窗，不用任何權限。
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

// ── 量「螢幕上」的捲動：每次螢幕更新時，讀內容圖層實際的位置 ──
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

/// 在顯示連結自己的執行緒上跑，主執行緒忙的時候也照樣記錄。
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

/// 給高度就開始記，不給就停下來，回傳每次螢幕更新時內容的位置。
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

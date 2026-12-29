//! macOS 專用：在自己的程序裡送捲動事件、讀記憶體、截自己的視窗。都不需要額外權限。
//! 用到幾個私有介面，只適合實驗，不能搬進正式版。
use objc2::{class, msg_send, runtime::AnyObject, sel};
use objc2_foundation::{NSPoint, NSRect, NSString};
use std::{ffi::c_void, path::PathBuf, sync::{mpsc, Mutex}, time::{Duration, Instant}};
use tauri::WebviewWindow;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    static CGRectNull: NSRect;
    fn CGEventCreateScrollWheelEvent2(src: *const c_void, units: u32, n: u32, a: i32, b: i32, c: i32) -> *mut c_void;
    fn CGEventSetLocation(e: *mut c_void, p: NSPoint);
    fn CGEventSetIntegerValueField(e: *mut c_void, f: u32, v: i64);
    fn CGMainDisplayID() -> u32;
    fn CGDisplayBounds(d: u32) -> NSRect;
    fn CGWindowListCreateImage(r: NSRect, opt: u32, id: u32, img: u32) -> *mut c_void;
    fn CGImageGetWidth(i: *mut c_void) -> usize;
    fn CGImageGetHeight(i: *mut c_void) -> usize;
    fn CGImageGetBytesPerRow(i: *mut c_void) -> usize;
    fn CGImageGetDataProvider(i: *mut c_void) -> *mut c_void;
    fn CGDataProviderCopyData(p: *mut c_void) -> *mut c_void;
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(p: *const c_void);
    fn CFDataGetBytePtr(d: *const c_void) -> *const u8;
    fn CFDataGetLength(d: *const c_void) -> isize;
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
pub async fn fling(w: WebviewWindow, x: f64, y: f64, peak: f64, ms: u64) -> Result<(), String> {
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

fn footprint(pid: i32) -> Option<f64> {
    unsafe {
        let mut u: libc::rusage_info_v4 = std::mem::zeroed();
        let r = libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V4, (&mut u as *mut libc::rusage_info_v4).cast());
        (r == 0).then(|| u.ri_phys_footprint as f64 / 1048576.0)
    }
}

pub async fn memory(w: WebviewWindow) -> Result<serde_json::Value, String> {
    let (web, gpu) = on_webview(&w, |view| unsafe {
        let pid = |s: objc2::runtime::Sel, get: &dyn Fn() -> i32| -> i32 {
            let ok: bool = msg_send![view, respondsToSelector: s];
            if ok { get() } else { 0 }
        };
        (
            pid(sel!(_webProcessIdentifier), &|| msg_send![view, _webProcessIdentifier]),
            pid(sel!(_gpuProcessIdentifier), &|| msg_send![view, _gpuProcessIdentifier]),
        )
    })?;
    Ok(serde_json::json!({
        "app": footprint(std::process::id() as i32),
        "web": footprint(web),
        "gpu": footprint(gpu),
        "pids": [web, gpu],
    }))
}

pub async fn snapshot(w: WebviewWindow, out: PathBuf) -> Result<String, String> {
    on_webview(&w, move |view| unsafe {
        let win: *mut AnyObject = msg_send![view, window];
        let id: isize = msg_send![win, windowNumber];
        let cg = CGWindowListCreateImage(CGRectNull, 8, id as u32, 1);
        if cg.is_null() {
            return Err("截不到視窗".to_string());
        }
        let ok = save_png(cg, &out);
        CFRelease(cg);
        if ok { Ok(out.display().to_string()) } else { Err("寫不進檔案".to_string()) }
    })?
}

// ── 量「螢幕上」的捲動：每次螢幕更新時，讀內容圖層實際的位置 ──
// 網頁裡的 requestAnimationFrame 只反映主執行緒，WebKit 的捲動另外跑，兩者要分開看。
struct Probe { root: usize, link: usize, height: f64, t0: Instant, out: Vec<(f64, f64)> }
static PROBE: Mutex<Option<Probe>> = Mutex::new(None);

#[link(name = "CoreVideo", kind = "framework")]
extern "C" {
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
        find(s, h, depth - 1)
    })
}

/// 在顯示連結自己的執行緒上跑，主執行緒忙的時候也照樣記錄。
extern "C" fn tick(_l: *mut c_void, _now: *const c_void, _out: *const c_void, _f: u64, _fo: *mut u64, _u: *mut c_void) -> i32 {
    // 把取樣時間往後挪，用來分辨單格停頓是真的卡，還是取樣剛好撞上位置更新的那一刻
    static LATE: std::sync::LazyLock<f64> = std::sync::LazyLock::new(|| std::env::var("WALL_PHASE").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0));
    if *LATE > 0.0 {
        std::thread::sleep(Duration::from_secs_f64(*LATE / 1000.0));
    }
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

pub fn probe_start(w: &WebviewWindow, height: f64) -> Result<(), String> {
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

pub fn probe_stop() -> Vec<(f64, f64)> {
    let Some(p) = PROBE.lock().unwrap().take() else { return vec![] };
    unsafe {
        CVDisplayLinkStop(p.link as *mut c_void);
        CVDisplayLinkRelease(p.link as *mut c_void);
    }
    p.out
}

/// 捲動途中連續截自己的視窗，算出圖牆區域裡有多少是底色（空白）、有多少是純色塊（圖還沒補上）。
pub async fn watch(w: WebviewWindow, ms: u64, keep: PathBuf) -> Result<Vec<(f64, f64, f64, f64, f64, f64)>, String> {
    let id = on_webview(&w, |view| unsafe {
        let win: *mut AnyObject = msg_send![view, window];
        let n: isize = msg_send![win, windowNumber];
        n as u32
    })?;
    tauri::async_runtime::spawn_blocking(move || {
        let (end, mut out, mut worst) = (Instant::now() + Duration::from_millis(ms), vec![], -1.0);
        while Instant::now() < end {
            let t = Instant::now();
            unsafe {
                let y = || PROBE.lock().unwrap().as_ref().and_then(|p| p.out.last().copied()).unwrap_or((f64::NAN, f64::NAN));
                let y0 = y();
                let cg = CGWindowListCreateImage(CGRectNull, 8, id, 1 | 16);
                let y1 = y();
                if !cg.is_null() {
                    let (iw, ih, stride) = (CGImageGetWidth(cg), CGImageGetHeight(cg), CGImageGetBytesPerRow(cg));
                    let d = CGDataProviderCopyData(CGImageGetDataProvider(cg));
                    let px = std::slice::from_raw_parts(CFDataGetBytePtr(d), CFDataGetLength(d) as usize);
                    let (mut blank, mut plain, mut all) = (0u32, 0u32, 0u32);
                    // 避開上面的標題列和按鈕、下面的控制列
                    for y in (ih * 14 / 100..ih * 80 / 100).step_by(3) {
                        for x in (4..iw - 12).step_by(5) {
                            let p = &px[y * stride + x * 4..][..3];
                            let is_bg = p[0].abs_diff(0xec) < 7 && p[1].abs_diff(0xe9) < 7 && p[2].abs_diff(0xe6) < 7;
                            // 照片有細節，左右 4、8px 顏色都一樣就是純色塊
                            let same = |dx: usize| (0..3).all(|c| px[y * stride + (x + dx) * 4 + c] == p[c]);
                            blank += is_bg as u32;
                            plain += (is_bg || (same(4) && same(8))) as u32;
                            all += 1;
                        }
                    }
                    let pct = |n: u32| (n as f64 * 1000.0 / all as f64).round() / 10.0;
                    if pct(plain) > worst {
                        worst = pct(plain);
                        save_png(cg, &keep);
                    }
                    out.push((pct(blank), pct(plain), y0.1, y1.1, y0.0, y1.0));
                    if pct(blank) > 10.0 && std::env::var_os("WALL_KEEP").is_some() {
                        save_png(cg, &keep.with_extension(format!("{}.png", out.len())));
                    }
                    CFRelease(d);
                    CFRelease(cg);
                }
            }
            std::thread::sleep(Duration::from_millis(33).saturating_sub(t.elapsed()));
        }
        Ok(out)
    })
    .await
    .map_err(|e| e.to_string())?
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

/// 除錯用：印出圖層樹。
pub fn dump(w: &WebviewWindow) -> Result<String, String> {
    unsafe fn go(l: *mut AnyObject, d: usize, out: &mut String) {
        let (b, p): (NSRect, NSPoint) = (msg_send![l, bounds], msg_send![l, position]);
        let name: *mut NSString = msg_send![l, name];
        let del: *mut AnyObject = msg_send![l, delegate];
        let cls = if del.is_null() { "-".into() } else { (*del).class().name().to_string_lossy().into_owned() };
        let has: *mut AnyObject = msg_send![l, contents];
        let subs: *mut AnyObject = msg_send![l, sublayers];
        let n: usize = if subs.is_null() { 0 } else { msg_send![subs, count] };
        out.push_str(&format!("{}{} [{}] {}x{} bo={},{} pos={},{} c={} subs={}\n", "  ".repeat(d), if name.is_null() { String::new() } else { (*name).to_string() }, cls,
            b.size.width, b.size.height, b.origin.x, b.origin.y, p.x, p.y, !has.is_null(), n));
        if d < 22 { for i in 0..n.min(12) { let s: *mut AnyObject = msg_send![subs, objectAtIndex: i]; go(s, d + 1, out); } }
    }
    on_webview(w, |view| unsafe { let l: *mut AnyObject = msg_send![view, layer]; let mut s = String::new(); go(l, 0, &mut s); s })
}

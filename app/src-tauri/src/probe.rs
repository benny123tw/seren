use crate::{House, film::STAGE, shelf::{Can, Desk}, summon};
use objc2::{class, msg_send, runtime::AnyObject};
use objc2_foundation::{NSPoint, NSRect, NSString};
use seren_core::{Error, Result as Core, desktop::Desktop, display::{Display, Rect}, events::Event, resident::Note, trash::Bin};
use std::{
    collections::HashMap,
    ffi::c_void,
    io::Write,
    path::{Path, PathBuf},
    sync::{Mutex, atomic::{AtomicBool, Ordering}, mpsc},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager, State, WebviewWindow, WebviewWindowBuilder, Wry};
use tauri_plugin_global_shortcut::GlobalShortcutExt;

type Reply<T> = Result<T, String>;

struct Fake(Mutex<HashMap<String, PathBuf>>);

pub fn desk() -> Option<Desk> {
    let on = std::env::var("SEREN_FAKE").ok()?;
    let walls = on.split(':').filter(|s| !s.is_empty()).zip(["1", "2", "3"]).map(|(f, d)| (d.into(), f.into())).collect();
    Some(Box::new(Fake(Mutex::new(walls))))
}

pub fn faked() -> bool {
    std::env::var_os("SEREN_FAKE").is_some()
}

/// Opened by the system, as after an update, the app gets none of our variables and would use the real desktop.
/// A bundle takes them from the file next to it, and does not start without.
pub fn dress() {
    let exe = std::env::current_exe().expect("the app has a path");
    let Some(bundle) = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")) else { return };
    let file = bundle.with_extension("env");
    for line in std::fs::read_to_string(&file).unwrap_or_default().lines() {
        if let Some((k, v)) = line.split_once('=') {
            // Nothing else runs yet
            unsafe { std::env::set_var(k, v) };
        }
    }
    if !faked() || std::env::var_os("SEREN_LIBRARY").is_none() {
        eprintln!("a bundle for checks needs a fake desktop and library, in {}", file.display());
        std::process::exit(1);
    }
}

/// Where the checks keep their releases, and the key these are signed with.
pub fn feed() -> Option<(tauri::Url, String)> {
    Some((std::env::var("SEREN_FEED").ok()?.parse().expect("SEREN_FEED is not a URL"), std::env::var("SEREN_FEED_KEY").ok()?))
}

struct Crate(PathBuf);

/// With a fake desktop, everything else that touches the system must be fake too, placed next to the library.
pub fn beside(what: &str) -> Option<PathBuf> {
    std::env::var_os("SEREN_FAKE")?;
    Some(PathBuf::from(std::env::var_os("SEREN_LIBRARY").expect("a fake desktop needs a temporary library")).with_extension(what))
}

pub fn bin() -> Option<Can> {
    let dir = beside("trash")?;
    std::fs::create_dir_all(&dir).expect("cannot create the fake trash");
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
            d("1", "Built-in Display", 0.0, 0.0, (1440.0, 900.0), (2880, 1800), (302.0, 189.0)),
            d("2", "34-inch Ultrawide", 1440.0, -300.0, (3440.0, 1440.0), (3440, 1440), (797.0, 334.0)),
            d("3", "24-inch Portrait", 4880.0, -500.0, (1200.0, 1920.0), (1200, 1920), (324.0, 518.0)),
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
        note(&format!("     display {display} shows {}", file.display()));
        Ok(())
    }
}

/// The window stays on top: WebKit slows down when covered, which skews the numbers.
pub fn script(window: WebviewWindowBuilder<'_, Wry, AppHandle>) -> WebviewWindowBuilder<'_, Wry, AppHandle> {
    let Some(f) = std::env::var_os("SEREN_SCRIPT") else { return window };
    let js = std::fs::read_to_string(f).expect("cannot read the script");
    window.initialization_script(js).incognito(true).always_on_top(true).focused(false)
}

#[tauri::command]
pub fn say(line: String) {
    println!("{line}");
    note(&line);
}

/// Opened by the system, there is nobody to read what the app prints.
fn note(line: &str) {
    if let Some(f) = std::env::var_os("SEREN_LOG") {
        let mut f = std::fs::File::options().create(true).append(true).open(f).expect("cannot open the log");
        writeln!(f, "{line}").expect("cannot write the log");
    }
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

/// Really performs the menu item instead of faking the event.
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

/// Presses a key with ⌘ held, the way AppKit hands it out: the page gets it first, then the menu bar.
#[tauri::command]
pub fn chord(window: WebviewWindow, key: String, code: u16) -> Reply<bool> {
    let win = window.ns_window().map_err(|e| e.to_string())? as *mut AnyObject;
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let bar: *mut AnyObject = msg_send![app, mainMenu];
        let (nil, id): (*mut AnyObject, isize) = (std::ptr::null_mut(), msg_send![win, windowNumber]);
        let key = NSString::from_str(&key);
        let e: *mut AnyObject = msg_send![class!(NSEvent), keyEventWithType: 10usize, location: NSPoint::new(0.0, 0.0), modifierFlags: 1usize << 20, timestamp: 0f64,
            windowNumber: id, context: nil, characters: &*key, charactersIgnoringModifiers: &*key, isARepeat: false, keyCode: code];
        let taken: bool = msg_send![win, performKeyEquivalent: e];
        Ok(taken || msg_send![bar, performKeyEquivalent: e])
    }
}

#[tauri::command]
pub fn arm(app: AppHandle, on: bool) -> Reply<()> {
    if on { summon::listen(&app) } else { app.global_shortcut().unregister(summon::keys()) }.map_err(|e| e.to_string())
}

#[repr(C)]
struct HotKey {
    signature: u32,
    id: u32,
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn CreateEvent(a: *const c_void, class: u32, kind: u32, when: f64, flags: u32, out: *mut *mut c_void) -> i32;
    fn SetEventParameter(e: *mut c_void, name: u32, kind: u32, size: usize, data: *const c_void) -> i32;
    fn SendEventToEventTarget(e: *mut c_void, to: *mut c_void) -> i32;
    fn GetApplicationEventTarget() -> *mut c_void;
    fn ReleaseEvent(e: *mut c_void);
}

/// Sends the event the system sends when the global shortcut is pressed. Real from there on.
#[tauri::command]
pub fn strike() -> i32 {
    let code = |s: &[u8; 4]| u32::from_be_bytes(*s);
    let key = HotKey { signature: code(b"htrs"), id: summon::keys().id() };
    unsafe {
        let mut e = std::ptr::null_mut();
        CreateEvent(std::ptr::null(), code(b"keyb"), 5, 0.0, 0, &mut e);
        SetEventParameter(e, code(b"----"), code(b"hkid"), size_of::<HotKey>(), (&raw const key).cast());
        let went = SendEventToEventTarget(e, GetApplicationEventTarget());
        ReleaseEvent(e);
        went
    }
}

/// Clicks the menu bar icon; real from the mouse event on. Returns the position of the icon.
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

/// What the system would say, for the videos on a fake desktop: nothing covers windows outside every screen, and the user's own settings stay as they are.
pub static COVERED: AtomicBool = AtomicBool::new(false);
pub static CALM: AtomicBool = AtomicBool::new(false);

#[tauri::command]
pub fn cover(on: bool) {
    COVERED.store(on, Ordering::Relaxed);
}

#[tauri::command]
pub fn calm(on: bool) {
    CALM.store(on, Ordering::Relaxed);
}

#[tauri::command]
pub fn power(h: State<House>, battery: bool) {
    if let Ok(h) = h.as_ref() {
        h.notes.send(Note::System(Event::Battery(battery)));
    }
}

/// Another app changes the wallpaper; nobody is told.
#[tauri::command(async)]
pub fn outside(h: State<House>, display: String, file: PathBuf) -> Reply<()> {
    h.as_ref().map_err(|f| f.message.clone())?.shelf.desk.set(&display, &file).map_err(|e| e.to_string())
}

#[derive(serde::Serialize)]
pub struct Running {
    display: String,
    file: PathBuf,
    window: [f64; 4],
    /// Where the whole video is inside its window.
    film: [f64; 4],
    /// The part that has to be covered for it to pause.
    eye: [f64; 4],
    level: i64,
    shown: bool,
    clicks: bool,
    focus: bool,
    rate: f32,
    time: f64,
    rounds: isize,
}

fn flat(r: NSRect) -> [f64; 4] {
    [r.origin.x, r.origin.y, r.size.width, r.size.height]
}

#[tauri::command]
pub fn reels() -> Vec<Running> {
    STAGE.with_borrow(|s| {
        s.reels
            .iter()
            .map(|r| unsafe {
                Running {
                    display: r.show.display.clone(),
                    file: r.show.file.clone(),
                    window: flat(r.window.frame()),
                    film: flat(r.layer.frame()),
                    eye: flat(r.eye.frame()),
                    level: r.window.level() as i64,
                    shown: r.window.isVisible(),
                    clicks: !r.window.ignoresMouseEvents(),
                    focus: r.window.canBecomeKeyWindow() || r.window.isKeyWindow(),
                    rate: r.player.rate(),
                    time: r.player.currentTime().seconds(),
                    rounds: r.round.loopCount(),
                }
            })
            .collect()
    })
}

#[tauri::command]
pub fn reel_shot(display: String, out: PathBuf) -> bool {
    STAGE.with_borrow(|s| {
        let Some(r) = s.reels.iter().rfind(|r| r.show.display == display) else { return false };
        unsafe {
            let cg = CGWindowListCreateImage(CGRectNull, 8, r.window.windowNumber() as u32, 1);
            if cg.is_null() {
                return false;
            }
            let ok = save_png(cg, &out);
            CFRelease(cg);
            ok
        }
    })
}

#[derive(serde::Serialize)]
pub struct Stance {
    /// Whether the system considers us frontmost. `NSApp.isActive` is true once any window takes the keyboard, so it is no use.
    active: bool,
    /// Whether clicking the popover would activate the whole app, by the system's record rather than the style.
    still: bool,
    dock: bool,
    /// Whether the menu at the top of the screen is ours.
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
        // For an event with no window, AppKit takes screen coordinates as locationInWindow, so convert first.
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
            return Err("cannot capture the window".to_string());
        }
        let ok = save_png(cg, &out);
        CFRelease(cg);
        if ok { Ok(()) } else { Err(format!("cannot write {}", out.display())) }
    })?
}

// requestAnimationFrame in the page only reflects the main thread; WebKit scrolls separately, so measure both.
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
            return Err("cannot create a CVDisplayLink".into());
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

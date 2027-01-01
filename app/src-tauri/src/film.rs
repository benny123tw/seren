//! Plays videos behind the desktop icons, macOS only. The desktop already holds a video's first frame, so whatever goes wrong here leaves that picture.

use crate::shelf::{Shelf, hold};
use block2::RcBlock;
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSScreen, NSWindow, NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowDidChangeOcclusionStateNotification,
    NSWindowOcclusionState, NSWindowStyleMask, NSWorkspace,
};
use objc2_av_foundation::{
    AVLayerVideoGravityResize, AVMediaTypeVideo, AVMutableComposition, AVPlayerItem, AVPlayerLayer, AVPlayerLooper, AVPlayerLooperStatus, AVQueuePlayer, AVURLAsset,
};
use objc2_core_media::{CMTimeRange, kCMTimeZero};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSPoint, NSRect, NSSize, NSString, NSURL};
use objc2_quartz_core::CATransaction;
use seren_core::{
    display::{Rect, fit},
    engine::Up,
    events::{Event, on_battery},
    resident::Note,
};
use std::{
    cell::RefCell,
    path::PathBuf,
    ptr::NonNull,
    sync::mpsc::{Receiver, RecvTimeoutError, channel},
    time::{Duration, Instant},
};
#[cfg(feature = "probe")]
use std::sync::atomic::Ordering;
use tauri::AppHandle;

/// One video on one screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Show {
    pub display: String,
    /// The screen in the system's arrangement, y pointing down.
    frame: Rect,
    pub file: PathBuf,
    size: (u32, u32),
    crop: Rect,
}

#[derive(Debug, PartialEq)]
enum Step {
    Open(Show),
    Crop(Show),
    Close(String),
}

/// A picture across all screens stays on its first frame: several players would drift apart.
fn shows(up: Vec<Up>) -> Vec<Show> {
    up.into_iter()
        .filter(|u| u.image.seconds.is_some() && !u.span)
        .map(|u| {
            let size = (u.image.width, u.image.height);
            Show { crop: fit(size, &u.display, u.image.focus).crop, display: u.display.id, frame: u.display.frame, file: u.image.path, size }
        })
        .collect()
}

fn steps(on: &[Show], want: &[Show]) -> Vec<Step> {
    let gone = on.iter().filter(|o| want.iter().all(|w| w.display != o.display)).map(|o| Step::Close(o.display.clone()));
    let new = want.iter().filter(|w| !on.contains(w)).map(|w| {
        let same = on.iter().any(|o| Show { crop: w.crop, ..o.clone() } == *w);
        if same { Step::Crop(w.clone()) } else { Step::Open(w.clone()) }
    });
    gone.chain(new).collect()
}

/// Where the whole video goes so that exactly its crop fills the window. y points up, as in any layer.
fn place(size: (u32, u32), crop: Rect, window: (f64, f64)) -> Rect {
    let (x, y) = (window.0 / crop.w, window.1 / crop.h);
    let (w, h) = (size.0 as f64 * x, size.1 as f64 * y);
    Rect { x: -crop.x * x, y: window.1 + crop.y * y - h, w, h }
}

/// How often to check that the wallpaper is still ours; the system says nothing when another app changes it.
const CHECK: Duration = Duration::from_secs(2);
/// A new Space gets its wallpaper half a second after switching to it, and looking sooner would close the video for nothing.
const SETTLE: Duration = Duration::from_secs(1);
const READY: Duration = Duration::from_millis(30);
const LATE: Duration = Duration::from_secs(10);

/// Runs on its own thread: working out what is up waits for the engine, and the engine may be waiting for the main thread.
pub fn run(app: &AppHandle, shelf: &Shelf, notes: Receiver<Note>) {
    let (mut on, mut battery) = (vec![], on_battery());
    // When to look next, and whether something happened that explains a change. If not, it has to be there twice: in the middle of switching Spaces the system may name another wallpaper.
    let (mut look, mut told) = (Some(Instant::now()), true);
    loop {
        let (all, pause) = {
            let e = hold(&shelf.engine);
            let due = look.is_some_and(|t| t <= Instant::now());
            (due.then(|| shows(e.up(&*shelf.desk).unwrap_or_default())), battery && e.settings.battery_pause)
        };
        let mut todo = vec![];
        if let Some(mut want) = all {
            let any = !want.is_empty();
            want.retain(|w| w.file.exists());
            if calm() {
                want.clear();
            }
            let next = steps(&on, &want);
            if told || next.is_empty() {
                todo = next.into_iter().map(|s| (tape(&s), s)).collect();
                on = want;
                look = any.then(|| Instant::now() + CHECK);
                told = false;
            } else {
                look = Some(Instant::now() + SETTLE);
                told = true;
            }
        }
        let waiting = !(on.is_empty() && todo.is_empty()) && stage(app, todo, pause);
        let wait = look.map_or(Duration::MAX, |t| t.saturating_duration_since(Instant::now()));
        match notes.recv_timeout(if waiting { READY.min(wait) } else { wait }) {
            Ok(Note::System(Event::Battery(b))) => battery = b,
            Ok(n) => {
                let space = n == Note::System(Event::Space);
                (look, told) = (Some(Instant::now() + if space { SETTLE } else { Duration::ZERO }), true);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Whether the user asked the system for less motion.
fn calm() -> bool {
    #[cfg(feature = "probe")]
    if aside() != 0.0 {
        return crate::probe::CALM.load(Ordering::Relaxed);
    }
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

/// Returns whether a video is still getting ready.
fn stage(app: &AppHandle, todo: Vec<(Option<Tape>, Step)>, pause: bool) -> bool {
    let (tx, rx) = channel();
    let job = move || {
        let main = MainThreadMarker::new().expect("handed to the main thread");
        let waiting = STAGE.with_borrow_mut(|s| {
            s.pause = pause;
            todo.into_iter().for_each(|(tape, step)| s.take(main, tape, step));
            s.tend(main)
        });
        let _ = tx.send(waiting);
    };
    app.run_on_main_thread(job).is_ok() && rx.recv().unwrap_or(false)
}

/// Nobody else holds it, so it may move to the main thread.
struct Tape(Retained<AVMutableComposition>);
unsafe impl Send for Tape {}

/// Only the picture, from where there is one: some videos begin with a moment of nothing, which would be seen on every round. Opening a file may take a while, so not on the main thread.
#[expect(deprecated, reason = "the replacement only answers through a callback, and here the caller waits anyway")]
fn tape(step: &Step) -> Option<Tape> {
    let Step::Open(show) = step else { return None };
    objc2::rc::autoreleasepool(|_| unsafe {
        let (kind, url) = (AVMediaTypeVideo?, NSURL::fileURLWithPath(&NSString::from_str(show.file.to_str()?)));
        let from = AVURLAsset::URLAssetWithURL_options(&url, None).tracksWithMediaType(kind).firstObject()?;
        let start = from.segments().iter().find(|s| !s.isEmpty())?.timeMapping().target.start;
        let end = from.timeRange().end();
        let tape = AVMutableComposition::composition();
        let to = tape.addMutableTrackWithMediaType_preferredTrackID(kind, 0)?;
        to.insertTimeRange_ofTrack_atTime_error(CMTimeRange::from_time_to_time(start, end), &from, kCMTimeZero).ok()?;
        to.setPreferredTransform(from.preferredTransform());
        Some(Tape(tape))
    })
}

thread_local! {
    /// Only touched on the main thread.
    pub static STAGE: RefCell<Stage> = const { RefCell::new(Stage { reels: vec![], pause: false, told: false }) };
}

pub struct Stage {
    pub reels: Vec<Reel>,
    pause: bool,
    /// Whether the system already tells us when a window gets covered.
    told: bool,
}

pub struct Reel {
    pub show: Show,
    pub window: Retained<NSWindow>,
    /// A clear window over the part of the screen that other windows can cover. The video reaches under the menu bar, which lets it through, so by itself it never counts as covered.
    pub eye: Retained<NSWindow>,
    pub player: Retained<AVQueuePlayer>,
    pub layer: Retained<AVPlayerLayer>,
    pub round: Retained<AVPlayerLooper>,
    born: Instant,
}

impl Stage {
    fn take(&mut self, main: MainThreadMarker, tape: Option<Tape>, step: Step) {
        match step {
            Step::Close(display) => self.reels.retain(|r| r.show.display != display),
            Step::Crop(show) => {
                if let Some(r) = self.reels.iter_mut().rfind(|r| r.show.display == show.display) {
                    r.show = show;
                    r.fit();
                }
            }
            Step::Open(show) => match tape {
                Some(t) => self.reels.push(Reel::new(main, show, &t)),
                None => self.reels.retain(|r| r.show.display != show.display),
            },
        }
        if !self.told && !self.reels.is_empty() {
            self.told = true;
            let tend = RcBlock::new(|_: NonNull<NSNotification>| {
                let main = MainThreadMarker::new().expect("window notifications come on the main thread");
                STAGE.with(|s| _ = s.try_borrow_mut().map(|mut s| s.tend(main)));
            });
            let center = NSNotificationCenter::defaultCenter();
            std::mem::forget(unsafe { center.addObserverForName_object_queue_usingBlock(Some(NSWindowDidChangeOcclusionStateNotification), None, None, &tend) });
        }
    }

    fn tend(&mut self, main: MainThreadMarker) -> bool {
        self.reels.iter().for_each(|r| r.tend(main, self.pause));
        // The one before stays up until the next can take its place, or the old first frame would show in between
        while let Some(at) = (1..self.reels.len()).find_map(|n| {
            let r = &self.reels[n];
            self.reels[..n].iter().position(|old| old.show.display == r.show.display && !r.waiting())
        }) {
            self.reels.remove(at);
        }
        self.reels.iter().any(Reel::waiting)
    }
}

fn bare(main: MainThreadMarker, frame: NSRect, color: &NSColor, above: isize) -> Retained<NSWindow> {
    let w = unsafe {
        let w = NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(main), frame, NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered, false);
        w.setReleasedWhenClosed(false);
        w
    };
    w.setBackgroundColor(Some(color));
    w.setHasShadow(false);
    w.setIgnoresMouseEvents(true);
    w.setCanHide(false);
    w.setExcludedFromWindowsMenu(true);
    w.setAnimationBehavior(NSWindowAnimationBehavior::None);
    w.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary | NSWindowCollectionBehavior::IgnoresCycle);
    w.setLevel(DESKTOP + above);
    w
}

/// `kCGDesktopWindowLevel`: above the wallpaper. The icons are 20 higher.
const DESKTOP: isize = i32::MIN as isize + 25;

/// How much to leave out on every side, as the desktop shows at the round corners of a maximized window. On macOS 26 the system did not count it as covered with 24 points left out, but with 32 it did; a tiled window can have a gap of 8 around it.
const EDGE: f64 = 40.0;

/// The screen in AppKit's coordinates, y pointing up from the bottom of the main screen, and the part of it that has to be covered for the desktop to count as covered.
fn screen(main: MainThreadMarker, frame: Rect) -> (NSRect, NSRect) {
    let all = NSScreen::screens(main);
    let high = all.firstObject().map_or(0.0, |s| s.frame().size.height);
    let whole = NSRect::new(NSPoint::new(frame.x + aside(), high - frame.y - frame.h), NSSize::new(frame.w, frame.h));
    let work = all.iter().find(|s| s.frame() == whole).map_or(whole, |s| s.visibleFrame());
    let inner = NSRect::new(NSPoint::new(work.origin.x + EDGE, work.origin.y + EDGE), NSSize::new(work.size.width - 2.0 * EDGE, work.size.height - 2.0 * EDGE));
    (whole, inner)
}

/// With a fake desktop the videos play far outside every real screen.
fn aside() -> f64 {
    #[cfg(feature = "probe")]
    if crate::probe::beside("films").is_some() {
        return -100_000.0;
    }
    0.0
}

impl Reel {
    fn new(main: MainThreadMarker, show: Show, tape: &Tape) -> Self {
        let (whole, work) = screen(main, show.frame);
        let window = bare(main, whole, &NSColor::blackColor(), 0);
        let eye = bare(main, work, &NSColor::clearColor(), 1);
        eye.setOpaque(false);
        let (player, layer, round) = unsafe {
            let player = AVQueuePlayer::new(main);
            player.setMuted(true);
            player.setPreventsDisplaySleepDuringVideoPlayback(false);
            let round = AVPlayerLooper::playerLooperWithPlayer_templateItem(&player, &AVPlayerItem::playerItemWithAsset(&tape.0, main));
            let layer = AVPlayerLayer::playerLayerWithPlayer(Some(&player));
            if let Some(whole) = AVLayerVideoGravityResize {
                layer.setVideoGravity(whole);
            }
            (player, layer, round)
        };
        if let Some(v) = window.contentView() {
            v.setWantsLayer(true);
            if let Some(l) = v.layer() {
                l.addSublayer(&layer);
            }
        }
        eye.orderFrontRegardless();
        let me = Reel { show, window, eye, player, layer, round, born: Instant::now() };
        me.fit();
        me
    }

    fn fit(&self) {
        let p = place(self.show.size, self.show.crop, (self.show.frame.w, self.show.frame.h));
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.layer.setFrame(NSRect::new(NSPoint::new(p.x, p.y), NSSize::new(p.w, p.h)));
        CATransaction::commit();
    }

    fn broken(&self) -> bool {
        unsafe { self.round.status() == AVPlayerLooperStatus::Failed }
    }

    fn waiting(&self) -> bool {
        !self.window.isVisible() && !self.broken() && self.born.elapsed() < LATE
    }

    fn seen(&self) -> bool {
        #[cfg(feature = "probe")]
        if aside() != 0.0 {
            return !crate::probe::COVERED.load(Ordering::Relaxed);
        }
        self.eye.occlusionState().contains(NSWindowOcclusionState::Visible)
    }

    fn tend(&self, main: MainThreadMarker, pause: bool) {
        let (whole, work) = screen(main, self.show.frame);
        for (w, at) in [(&self.window, whole), (&self.eye, work)] {
            if w.frame() != at {
                w.setFrame_display(at, true);
            }
        }
        if self.broken() {
            self.window.orderOut(None);
        } else if !self.window.isVisible() && unsafe { self.layer.isReadyForDisplay() } {
            self.window.orderFrontRegardless();
        }
        let play = self.window.isVisible() && !pause && self.seen();
        unsafe {
            if play != (self.player.rate() > 0.0) {
                if play { self.player.play() } else { self.player.pause() }
            }
        }
    }
}

impl Drop for Reel {
    fn drop(&mut self) {
        unsafe {
            self.round.disableLooping();
            self.player.pause();
            self.player.removeAllItems();
        }
        self.window.close();
        self.eye.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seren_core::display::{Display, Focus};
    use std::path::Path;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }
    fn show(display: &str, file: &str, x: f64) -> Show {
        Show { display: display.into(), frame: rect(0.0, 0.0, 1440.0, 900.0), file: Path::new(file).into(), size: (3840, 2160), crop: rect(x, 0.0, 3456.0, 2160.0) }
    }

    #[test]
    fn the_same_list_twice_does_nothing() {
        let on = [show("1", "a.mp4", 0.0), show("2", "b.mp4", 0.0)];
        assert_eq!(steps(&[], &on), on.clone().map(Step::Open));
        assert_eq!(steps(&on, &on), []);
        assert_eq!(steps(&on, &[on[1].clone(), on[0].clone()]), [], "in any order");
        assert_eq!(steps(&[], &[]), []);
    }

    #[test]
    fn only_what_differs_changes() {
        let on = [show("1", "a.mp4", 0.0), show("2", "b.mp4", 0.0)];
        let (moved, other) = (show("1", "a.mp4", 96.0), show("2", "c.mp4", 0.0));
        assert_eq!(steps(&on, &[moved.clone(), on[1].clone()]), [Step::Crop(moved)], "a moved crop does not start the video over");
        assert_eq!(steps(&on, &[on[0].clone(), other.clone()]), [Step::Open(other)]);
        assert_eq!(steps(&on, &on[1..]), [Step::Close("1".into())]);
        let wider = Show { frame: rect(0.0, 0.0, 1728.0, 1080.0), ..on[0].clone() };
        assert_eq!(steps(&on[..1], std::slice::from_ref(&wider)), [Step::Open(wider)]);
    }

    /// Where a point of the video ends up in the window, both with y pointing down.
    fn lands(size: (u32, u32), crop: Rect, window: (f64, f64), p: (f64, f64)) -> (f64, f64) {
        let r = place(size, crop, window);
        (r.x + p.0 / size.0 as f64 * r.w, window.1 - r.y - r.h + p.1 / size.1 as f64 * r.h)
    }

    #[test]
    fn the_crop_fills_the_window() {
        for (size, px, points) in [((3840, 2160), (2880, 1800), (1440.0, 900.0)), ((1080, 1920), (3440, 1440), (3440.0, 1440.0)), ((3840, 2160), (1200, 1920), (1200.0, 1920.0))] {
            for focus in [Focus::default(), Focus { x: 0.0, y: 0.0 }, Focus { x: 1.0, y: 1.0 }] {
                let d = Display { id: "1".into(), name: "".into(), main: true, frame: rect(0.0, 0.0, points.0, points.1), px, mm: (1.0, 1.0) };
                let c = fit(size, &d, focus).crop;
                let near = |a: (f64, f64), b: (f64, f64)| assert!((a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6, "{a:?} {b:?} for {size:?} on {px:?}");
                near(lands(size, c, points, (c.x, c.y)), (0.0, 0.0));
                near(lands(size, c, points, (c.x + c.w, c.y + c.h)), points);
            }
        }
    }
}

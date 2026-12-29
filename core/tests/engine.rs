use image::{Rgb, RgbImage};
use jiff::{Timestamp, ToSpan, ZonedDateTime};
use seren_core::{
    Error, Result,
    desktop::{Desktop, Style},
    display::{Display, Focus, Rect},
    engine::{Engine, Signal},
    events::Event,
    import::{self, Control, Options},
    resident::{self, Note, Pace},
    rotate::{Every, Schedule},
    store::{Settings, Store, Target},
    trash::Bin,
};
use std::{cell::RefCell, collections::HashMap, fs, path::{Path, PathBuf}, sync::{Mutex, mpsc}, time::{Duration, Instant}};

#[derive(Default)]
struct Fake {
    screens: RefCell<Vec<Display>>,
    on: RefCell<HashMap<String, PathBuf>>,
    sets: RefCell<usize>,
    broken: RefCell<Option<String>>,
    slow: RefCell<bool>,
    was: RefCell<HashMap<String, PathBuf>>,
    late: RefCell<Option<(Instant, Display)>>,
    asked: RefCell<usize>,
    picky: RefCell<bool>,
    locked: RefCell<Vec<PathBuf>>,
    drift: RefCell<Option<(Instant, PathBuf)>>,
    styles: RefCell<HashMap<String, Style>>,
    shared: RefCell<bool>,
    hated: RefCell<Option<PathBuf>>,
}

impl Desktop for Fake {
    fn spaces(&self) -> bool {
        true
    }
    fn one_style(&self) -> bool {
        *self.shared.borrow()
    }
    fn style(&self, d: &str) -> Option<Style> {
        self.styles.borrow().get(d).cloned()
    }
    fn set_styled(&self, d: &str, f: &Path, s: &Style) -> Result<()> {
        self.set(d, f)?;
        self.styles.borrow_mut().insert(d.into(), s.clone());
        Ok(())
    }
    fn shows(&self, f: &Path) -> bool {
        !*self.picky.borrow() || f.extension().unwrap() == "jpg"
    }
    fn lock(&self, f: &Path) -> Result<()> {
        if self.broken.borrow().as_deref() == Some("鎖定畫面") {
            return Err(Error::Desktop("鎖定畫面不給換".into()));
        }
        self.locked.borrow_mut().push(f.into());
        Ok(())
    }
    fn displays(&self) -> Result<Vec<Display>> {
        *self.asked.borrow_mut() += 1;
        let late = self.late.borrow().iter().filter(|l| l.0 <= Instant::now()).map(|l| l.1.clone()).collect::<Vec<_>>();
        Ok([self.screens.borrow().clone(), late].concat())
    }
    fn current(&self, d: &str) -> Option<PathBuf> {
        if let Some((_, other)) = self.drift.borrow_mut().take_if(|x| x.0 <= Instant::now()) {
            self.on.borrow_mut().insert("A".into(), other);
        }
        if *self.slow.borrow() && let Some(f) = self.was.borrow().get(d) {
            return Some(f.clone());
        }
        self.on.borrow().get(d).cloned()
    }
    fn set(&self, d: &str, f: &Path) -> Result<()> {
        if self.broken.borrow().as_deref() == Some(d) || self.hated.borrow().as_deref() == Some(f) {
            return Err(Error::Desktop("壞了".into()));
        }
        if !f.exists() {
            return Err(Error::Missing(f.into()));
        }
        *self.sets.borrow_mut() += 1;
        self.styles.borrow_mut().remove(d);
        if let Some(old) = self.on.borrow_mut().insert(d.into(), f.into()) {
            self.was.borrow_mut().insert(d.into(), old);
        }
        Ok(())
    }
}

impl Fake {
    fn unplug(&self) -> Display {
        self.screens.borrow_mut().pop().unwrap()
    }
    fn plug(&self, d: Display) {
        self.screens.borrow_mut().push(d)
    }
    fn picture(&self, name: &str) -> PathBuf {
        let p = self.on.borrow().values().next().unwrap().with_file_name(format!("{name}.png"));
        RgbImage::from_pixel(60, 30, Rgb([9, 9, 9])).save(&p).unwrap();
        p
    }
}

fn screen(id: &str, x: f64, px: (u32, u32), mm: (f64, f64)) -> Display {
    Display { id: id.into(), name: id.into(), main: x == 0.0, frame: Rect { x, y: 0.0, w: px.0 as f64, h: px.1 as f64 }, px, mm }
}
fn at(s: &str) -> ZonedDateTime {
    format!("{s}[Asia/Taipei]").parse().unwrap()
}

struct Bench {
    _tmp: tempfile::TempDir,
    store: Store,
    desk: Fake,
    ids: Vec<i64>,
}

fn bench(lights: &[u8]) -> Bench {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let store = Store::open(&root.join("lib")).unwrap();
    let files: Vec<PathBuf> = lights
        .iter()
        .enumerate()
        .map(|(n, l)| {
            let p = root.join(format!("{n}.png"));
            RgbImage::from_fn(600, 300, |x, _| Rgb([*l, (*l).saturating_add((x / 100) as u8), n as u8])).save(&p).unwrap();
            p
        })
        .collect();
    import::run(&store, &files, &Options { threads: 1 }, &Control::default(), &|_| {}).unwrap();
    let ids = store.images().unwrap().iter().map(|i| i.id).collect();
    let desk = Fake::default();
    desk.screens.replace(vec![screen("A", 0.0, (200, 100), (200.0, 100.0)), screen("B", 200.0, (100, 100), (100.0, 100.0))]);
    Bench { _tmp: tmp, store, desk, ids }
}

impl Bench {
    /// 使用者自己掛的，和 Seren 無關。
    fn own(&self, d: &str) -> PathBuf {
        let p = self.store.dir().with_file_name(format!("我的{d}.png"));
        RgbImage::from_pixel(60, 30, Rgb([9, 9, 9])).save(&p).unwrap();
        self.desk.set(d, &p).unwrap();
        p
    }
    fn showing(&self, d: &str) -> i64 {
        self.store.wall(d).unwrap().unwrap().image
    }
    fn album(&self, s: Schedule) -> i64 {
        let a = self.store.create_album("合輯", &self.ids).unwrap();
        self.store.set_schedule(a, s).unwrap();
        a
    }
}
const PLAIN: Schedule = Schedule { every: Every::Hour, shuffle: false, night_dark: false, paused: false };

#[test]
fn one_display_changes_and_the_other_does_not() {
    let b = bench(&[50, 100]);
    let (e, now) = (Engine::new(&b.store), at("2026-12-29T12:00").timestamp());
    let original = b.store.image(b.ids[0]).unwrap().path;
    let before = e.hang(&b.desk, "A", b.ids[0], now).unwrap();
    assert_eq!(b.desk.current("A"), Some(original.clone()), "系統從中間裁就對時，用原圖");
    assert_eq!(b.desk.current("B"), None);
    assert_eq!(b.store.image(b.ids[0]).unwrap().used, 1);
    assert_eq!(before.wall, None);

    let before = e.hang(&b.desk, "A", b.ids[1], now).unwrap();
    e.undo(&b.desk, &before).unwrap();
    assert_eq!((b.desk.current("A"), b.showing("A")), (Some(original), b.ids[0]));
}

#[test]
fn the_current_wallpaper_is_right_even_before_the_system_catches_up() {
    let b = bench(&[40, 200]);
    let (e, now) = (Engine::new(&b.store), at("2026-03-01T10:00").timestamp());
    e.hang(&b.desk, "A", b.ids[0], now).unwrap();
    b.desk.slow.replace(true);
    e.hang(&b.desk, "A", b.ids[1], now).unwrap();
    let new = b.desk.on.borrow().get("A").cloned();
    assert_ne!(b.desk.current("A"), new);
    assert_eq!(e.current(&b.desk, "A"), new);
    assert_eq!(e.current(&b.desk, "B"), None);
}

#[test]
fn a_moved_focus_is_cropped_to_the_exact_screen() {
    let b = bench(&[50]);
    let e = Engine::new(&b.store);
    b.store.set_focus(b.ids[0], Focus { x: 1.0, y: 0.5 }).unwrap();
    e.hang(&b.desk, "B", b.ids[0], at("2026-12-29T12:00").timestamp()).unwrap();
    let f = b.desk.current("B").unwrap();
    assert!(f.starts_with(b.store.dir()));
    assert_eq!(image::image_dimensions(f).unwrap(), (100, 100));
}

#[test]
fn a_failed_change_is_not_counted_and_a_half_done_span_is_put_back() {
    let b = bench(&[50, 100]);
    let (e, now) = (Engine::new(&b.store), at("2026-12-29T12:00").timestamp());
    e.hang(&b.desk, "A", b.ids[0], now).unwrap();
    let was = b.desk.current("A");
    b.desk.broken.replace(Some("B".into()));
    assert!(e.hang(&b.desk, "B", b.ids[1], now).is_err());
    assert!(e.hang_span(&b.desk, b.ids[1], now).is_err());
    assert_eq!((b.desk.current("A"), b.showing("A")), (was, b.ids[0]));
    assert_eq!((b.store.image(b.ids[1]).unwrap().used, b.store.wall("B").unwrap()), (0, None));
}

#[test]
fn a_span_is_recut_when_a_display_goes_away() {
    let b = bench(&[50]);
    let mut e = Engine::new(&b.store);
    let now = at("2026-12-29T12:00");
    e.hang_span(&b.desk, b.ids[0], now.timestamp()).unwrap();
    let (a, bb) = (b.desk.current("A").unwrap(), b.desk.current("B").unwrap());
    assert_eq!((image::image_dimensions(&a).unwrap(), image::image_dimensions(&bb).unwrap()), ((200, 100), (100, 100)));
    assert!(matches!(b.store.wall("B").unwrap().unwrap().target, Target::Span(_)));

    let all = b.desk.screens.borrow().clone();
    b.desk.screens.replace(all[..1].to_vec());
    e.signal(&b.desk, Signal::Displays, false, &now).unwrap();
    assert_ne!(b.desk.current("A").unwrap(), a, "剩一個螢幕，要重新裁");
    b.desk.screens.replace(all);
    e.signal(&b.desk, Signal::Displays, false, &now).unwrap();
    assert_eq!((b.desk.current("A").unwrap(), b.desk.current("B").unwrap()), (a, bb), "插回來就恢復");
}

#[test]
fn an_album_turns_on_time_on_every_display() {
    let b = bench(&[50, 60, 70, 80, 90]);
    let mut e = Engine::new(&b.store);
    let a = b.album(PLAIN);
    e.hang_album(&b.desk, "A", a, &at("2026-12-29T12:00")).unwrap();
    e.hang_album(&b.desk, "B", a, &at("2026-12-29T12:30")).unwrap();
    assert_eq!((b.showing("A"), b.showing("B")), (b.ids[0], b.ids[1]));
    let one = at("2026-12-29T13:00");
    assert_eq!(e.next(&b.desk, &at("2026-12-29T12:30")).unwrap(), Some(one.timestamp()), "後來掛的跟著先掛的時間");
    assert!(e.signal(&b.desk, Signal::Tick, false, &at("2026-12-29T12:59")).unwrap().is_empty());
    assert!(e.signal(&b.desk, Signal::Tick, true, &one).unwrap().is_empty(), "用電池時先不換");
    assert_eq!(e.signal(&b.desk, Signal::Tick, false, &one).unwrap().len(), 2);
    assert_eq!((b.showing("A"), b.showing("B")), (b.ids[2], b.ids[3]));
    e.skip(&b.desk, a, &at("2026-12-29T13:05")).unwrap();
    assert_eq!(b.showing("A"), b.ids[4]);
    e.hang(&b.desk, "B", b.ids[0], one.timestamp()).unwrap();
    assert_eq!(e.signal(&b.desk, Signal::Tick, false, &at("2026-12-29T15:00")).unwrap().len(), 1);
    assert_eq!(b.showing("B"), b.ids[0]);
}

#[test]
fn nights_are_dark_and_do_not_reset_the_days() {
    let b = bench(&[20, 25, 200, 210, 220]);
    let mut e = Engine::new(&b.store);
    let a = b.album(Schedule { night_dark: true, ..PLAIN });
    e.hang_album(&b.desk, "A", a, &at("2026-12-29T20:00")).unwrap();
    let mut seen = vec![b.showing("A")];
    for t in ["2026-12-29T21:00", "2026-12-29T22:00", "2026-12-29T23:00"] {
        e.signal(&b.desk, Signal::Tick, false, &at(t)).unwrap();
        seen.push(b.showing("A"));
    }
    assert!(seen.iter().all(|i| b.ids[..2].contains(i)), "{seen:?}");
    let day = |e: &mut Engine, t: &str| {
        e.signal(&b.desk, Signal::Tick, false, &at(t)).unwrap();
        b.showing("A")
    };
    let first = day(&mut e, "2026-12-30T12:00");
    let second = day(&mut e, "2026-12-30T13:00");
    day(&mut e, "2026-12-30T22:00");
    let (third, fourth) = (day(&mut e, "2026-12-31T12:00"), day(&mut e, "2026-12-31T13:00"));
    assert_eq!([first, second], b.ids[2..4]);
    assert_eq!([third, fourth], [b.ids[1], b.ids[4]], "白天暗的也能出，但看過的亮圖不能提早回來");
}

#[test]
fn asking_for_the_next_one_at_night_never_gives_the_same_picture() {
    let b = bench(&[20, 200, 210]);
    let mut e = Engine::new(&b.store);
    let a = b.album(Schedule { night_dark: true, ..PLAIN });
    e.hang_album(&b.desk, "A", a, &at("2026-12-29T20:00")).unwrap();
    assert_eq!(b.showing("A"), b.ids[0]);
    e.signal(&b.desk, Signal::Tick, false, &at("2026-12-29T21:00")).unwrap();
    assert_eq!(b.showing("A"), b.ids[0], "時間到了還是只挑暗的");
    e.hang_album(&b.desk, "A", a, &at("2026-12-29T21:10")).unwrap();
    assert_ne!(b.showing("A"), b.ids[0]);
    e.signal(&b.desk, Signal::Tick, false, &at("2026-12-29T23:00")).unwrap();
    assert_eq!(b.showing("A"), b.ids[0], "下一次照樣回到暗的");
}

#[test]
fn asking_at_night_goes_to_a_bright_one_when_the_other_dark_file_is_gone() {
    let b = bench(&[20, 30, 200]);
    let mut e = Engine::new(&b.store);
    let (a, now) = (b.album(Schedule { night_dark: true, ..PLAIN }), at("2026-12-29T22:00"));
    e.hang_album(&b.desk, "A", a, &now).unwrap();
    assert_eq!(b.showing("A"), b.ids[0]);
    fs::remove_file(b.store.image(b.ids[1]).unwrap().path).unwrap();
    e.hang_album(&b.desk, "A", a, &now).unwrap();
    assert_eq!(b.showing("A"), b.ids[2]);
}

#[test]
fn asking_for_the_next_one_skips_what_was_put_up_outside() {
    let b = bench(&[50, 100]);
    let (a, now) = (b.album(PLAIN), at("2026-12-29T12:00"));
    Engine::new(&b.store).hang_album(&b.desk, "A", a, &now).unwrap();
    assert_eq!(b.showing("A"), b.ids[0]);
    b.desk.set("A", &b.store.image(b.ids[1]).unwrap().path).unwrap();
    Engine::new(&b.store).hang_album(&b.desk, "A", a, &now).unwrap();
    assert_eq!(b.showing("A"), b.ids[0]);
}

#[test]
fn asking_at_night_goes_back_to_the_only_dark_one_after_a_change_outside() {
    let b = bench(&[20, 200]);
    let (a, now) = (b.album(Schedule { night_dark: true, ..PLAIN }), at("2026-12-29T22:00"));
    Engine::new(&b.store).hang_album(&b.desk, "A", a, &now).unwrap();
    b.own("A");
    Engine::new(&b.store).hang_album(&b.desk, "A", a, &now).unwrap();
    assert_eq!(b.showing("A"), b.ids[0]);
}

#[test]
fn nothing_else_changes_a_screen_during_a_try_on() {
    let b = bench(&[50, 100, 150]);
    let (mut e, a, now) = (Engine::new(&b.store), b.album(PLAIN), at("2026-12-29T12:00"));
    let before = e.hang_album(&b.desk, "A", a, &now).unwrap();
    e.try_on(&b.desk, "A", b.ids[2]).unwrap();
    let tried = b.desk.current("A");
    assert!(matches!(e.hang_album(&b.desk, "A", a, &now), Err(Error::Trying)));
    assert!(matches!(e.undo(&b.desk, &before), Err(Error::Trying)));
    assert!(matches!(e.hang(&b.desk, "A", b.ids[1], now.timestamp()), Err(Error::Trying)));
    let other = b.desk.current("B");
    assert!(matches!(e.hang_all(&b.desk, b.ids[1], now.timestamp()), Err(Error::Trying)));
    assert_eq!((b.desk.current("A"), b.desk.current("B")), (tried, other));
    e.hang_album(&b.desk, "B", a, &now).unwrap();
    e.try_back(&b.desk).unwrap();
    assert_eq!(b.showing("A"), b.ids[0]);
}

#[test]
fn starting_an_album_at_night_keeps_the_dark_picture_that_is_already_up() {
    let b = bench(&[20, 200, 210]);
    let mut e = Engine::new(&b.store);
    let (a, now) = (b.album(Schedule { night_dark: true, ..PLAIN }), at("2026-12-29T22:00"));
    e.hang(&b.desk, "A", b.ids[0], now.timestamp()).unwrap();
    e.hang_album(&b.desk, "A", a, &now).unwrap();
    assert_eq!(b.showing("A"), b.ids[0]);
}

#[test]
fn trying_leaves_no_trace_unless_kept() {
    let b = bench(&[50, 60, 70, 80]);
    let mut e = Engine::new(&b.store);
    let a = b.album(PLAIN);
    b.own("B");
    e.hang_album(&b.desk, "A", a, &at("2026-12-29T12:00")).unwrap();
    let was = b.desk.current("A");
    for n in [2, 3] {
        e.try_on(&b.desk, "A", b.ids[n]).unwrap();
        assert_ne!(b.desk.current("A"), was);
    }
    let one = at("2026-12-29T13:00");
    assert!(e.signal(&b.desk, Signal::Tick, false, &one).unwrap().is_empty(), "試看時不輪播");
    assert!(e.signal(&b.desk, Signal::Space, false, &one).unwrap().is_empty());
    assert_eq!(e.next(&b.desk, &one).unwrap(), None, "計時器不能空轉");
    e.try_back(&b.desk).unwrap();
    assert_eq!((b.desk.current("A"), b.showing("A")), (was.clone(), b.ids[0]));
    assert_eq!(b.store.image(b.ids[3]).unwrap().used, 0);
    assert_eq!(e.signal(&b.desk, Signal::Tick, false, &one).unwrap().len(), 1, "試看完照常輪播");

    let was = b.desk.current("A");
    e.try_on(&b.desk, "A", b.ids[2]).unwrap();
    e.try_on(&b.desk, "B", b.ids[3]).unwrap();
    assert_eq!(b.desk.current("A"), was);
    e.try_on(&b.desk, "A", b.ids[3]).unwrap();
    let before = e.try_keep(&b.desk, b.ids[3], one.timestamp()).unwrap();
    assert_eq!((b.showing("A"), b.store.image(b.ids[3]).unwrap().used), (b.ids[3], 1));
    e.undo(&b.desk, &before).unwrap();
    assert_eq!(b.desk.current("A"), was);
    assert!(matches!(b.store.wall("A").unwrap().unwrap().target, Target::Album(_)), "復原後繼續跟著合輯");
}

#[test]
fn trying_again_right_away_still_goes_back_to_the_original() {
    let b = bench(&[50, 60]);
    let mut e = Engine::new(&b.store);
    let mine = b.store.dir().join("我的.jpg");
    fs::write(&mine, "x").unwrap();
    b.desk.on.borrow_mut().insert("A".into(), mine.clone());
    b.desk.slow.replace(true);
    for n in [0, 1] {
        e.try_on(&b.desk, "A", b.ids[n]).unwrap();
        e.try_back(&b.desk).unwrap();
        assert_eq!(b.desk.on.borrow()["A"], mine, "第 {} 次", n + 1);
    }
    let before = e.hang(&b.desk, "A", b.ids[0], at("2026-12-29T12:00").timestamp()).unwrap();
    assert_eq!(before.file, Some(mine));
}

#[test]
fn going_back_respects_a_wallpaper_the_user_set_elsewhere() {
    let b = bench(&[50, 60, 70]);
    let mut e = Engine::new(&b.store);
    let noon = at("2026-12-29T12:00").timestamp();
    e.hang(&b.desk, "A", b.ids[0], noon).unwrap();
    let ours = b.desk.current("A").unwrap();
    let theirs = b.store.dir().join("我的.jpg");
    fs::write(&theirs, "x").unwrap();
    let change = || Engine::new(&b.store);
    b.desk.on.borrow_mut().insert("A".into(), theirs.clone());
    e = change();
    e.try_on(&b.desk, "A", b.ids[1]).unwrap();
    e.try_back(&b.desk).unwrap();
    assert_eq!(b.desk.current("A"), Some(theirs.clone()));
    let before = e.hang(&b.desk, "A", b.ids[2], noon).unwrap();
    e.undo(&b.desk, &before).unwrap();
    assert_eq!(b.desk.current("A"), Some(theirs.clone()));

    e = change();
    e.try_on(&b.desk, "A", b.ids[1]).unwrap();
    fs::remove_file(&theirs).unwrap();
    e.try_back(&b.desk).unwrap();
    assert_eq!(b.desk.current("A"), Some(ours));
}

#[test]
fn a_crash_while_trying_is_put_right_next_time() {
    let b = bench(&[50, 60, 70]);
    let mine = b.store.dir().join("我的.jpg");
    fs::write(&mine, "x").unwrap();
    let put = |f: &Path| _ = b.desk.on.borrow_mut().insert("A".into(), f.into());
    let crash = || {
        let mut e = Engine::new(&b.store);
        e.try_on(&b.desk, "A", b.ids[0]).unwrap();
        e.try_on(&b.desk, "A", b.ids[1]).unwrap();
        b.desk.current("A").unwrap()
    };
    let recover = || Engine::new(&b.store).try_recover(&b.desk).unwrap();
    put(&mine);
    let tried = crash();
    recover();
    assert_eq!(b.desk.current("A"), Some(mine.clone()));
    put(&tried);
    recover();
    assert_eq!(b.desk.current("A"), Some(tried));

    put(&mine);
    crash();
    let other = b.store.dir().join("別的.jpg");
    fs::write(&other, "x").unwrap();
    put(&other);
    recover();
    assert_eq!(b.desk.current("A"), Some(other));

    for keep in [true, false] {
        let mut e = Engine::new(&b.store);
        e.try_on(&b.desk, "A", b.ids[2]).unwrap();
        if keep { drop(e.try_keep(&b.desk, b.ids[2], at("2026-12-29T12:00").timestamp()).unwrap()) } else { e.try_back(&b.desk).unwrap() }
        assert!(!b.store.dir().join("trying.json").exists());
    }
}

#[test]
fn bad_pictures_are_passed_over() {
    let b = bench(&[50, 60, 70]);
    let mut e = Engine::new(&b.store);
    let a = b.album(PLAIN);
    fs::remove_file(b.store.image(b.ids[0]).unwrap().path).unwrap();
    b.store.set_hidden(b.ids[1], true).unwrap();
    e.hang_album(&b.desk, "A", a, &at("2026-12-29T12:00")).unwrap();
    assert_eq!(b.showing("A"), b.ids[2]);
    assert!(!b.store.image(b.ids[0]).unwrap().missing, "可能只是硬碟沒接上，由掃描判斷");

    b.store.set_hidden(b.ids[2], true).unwrap();
    assert!(e.signal(&b.desk, Signal::Tick, false, &at("2026-12-29T14:00")).unwrap().is_empty());
    assert_eq!(b.showing("A"), b.ids[2]);
    assert!(matches!(e.hang_album(&b.desk, "B", a, &at("2026-12-29T14:00")), Err(Error::Empty)));
}

#[test]
fn other_spaces_catch_up_but_waking_leaves_the_desktop_alone() {
    let b = bench(&[50]);
    let mut e = Engine::new(&b.store);
    let now = at("2026-12-29T12:00");
    e.hang(&b.desk, "A", b.ids[0], now.timestamp()).unwrap();
    let (mine, other) = (b.desk.current("A").unwrap(), PathBuf::from("/別的/桌布.jpg"));
    let sets = *b.desk.sets.borrow();
    e.signal(&b.desk, Signal::Space, false, &now).unwrap();
    assert_eq!(*b.desk.sets.borrow(), sets, "已經是對的就不重設");
    b.desk.on.borrow_mut().insert("A".into(), other.clone());
    e.signal(&b.desk, Signal::Woke(now.timestamp()), false, &now).unwrap();
    assert_eq!(b.desk.current("A"), Some(other));
    e.signal(&b.desk, Signal::Space, false, &now).unwrap();
    assert_eq!(b.desk.current("A"), Some(mine));
}

struct Can(PathBuf, RefCell<bool>);
impl Bin for Can {
    fn put(&self, f: &Path) -> Result<PathBuf> {
        if *self.1.borrow() {
            return Err(Error::Trash("這顆硬碟沒有垃圾桶".into()));
        }
        let to = self.0.join(f.file_name().unwrap());
        fs::rename(f, &to).unwrap();
        Ok(to)
    }
}
fn can(b: &Bench) -> Can {
    let dir = b._tmp.path().canonicalize().unwrap().join("can");
    fs::create_dir_all(&dir).unwrap();
    Can(dir, RefCell::new(false))
}

#[test]
fn trash_can_be_undone_completely() {
    let b = bench(&[50, 60, 70, 80]);
    let (bin, e) = (can(&b), Engine::new(&b.store));
    let album = b.album(Schedule::default());
    let now = at("2026-12-29T12:00").timestamp();
    b.store.mark_used(b.ids[1], now).unwrap();
    b.store.set_focus(b.ids[1], Focus { x: 0.2, y: 0.5 }).unwrap();
    let (was, order) = (b.store.images().unwrap(), b.store.album_images(album).unwrap());

    let (gone, failed) = e.trash(&b.desk, &bin, &b.ids[1..]);
    assert_eq!((gone.len(), failed.len(), b.store.images().unwrap().len()), (3, 0, 1));
    assert!(!was[1].path.exists() && gone[0].inside.exists());
    assert_eq!(b.store.album_images(album).unwrap(), b.ids[..1]);

    assert!(e.untrash(&bin, &gone).is_empty());
    assert_eq!(b.store.images().unwrap(), was, "編號、使用次數、焦點都要一樣");
    assert_eq!(b.store.album_images(album).unwrap(), order, "合輯裡的順序也是");
    assert!(was[1].path.exists());
}

#[test]
fn trash_problems_leave_everything_in_place() {
    let b = bench(&[50, 60]);
    let (bin, e) = (can(&b), Engine::new(&b.store));
    let was = b.store.images().unwrap();
    bin.1.replace(true);
    let (gone, failed) = e.trash(&b.desk, &bin, &b.ids);
    assert!(gone.is_empty() && failed.iter().all(|f| f.1.code() == "trash"));
    assert_eq!(b.store.images().unwrap(), was);

    bin.1.replace(false);
    let (gone, failed) = e.trash(&b.desk, &bin, &[b.ids[0], 999, b.ids[1]]);
    assert_eq!((gone.len(), failed[0].0, failed[0].1.code()), (2, 999, "not-found"));
    assert!(e.untrash(&bin, &gone).is_empty());
    assert_eq!(b.store.images().unwrap(), was);

    let (gone, _) = e.trash(&b.desk, &bin, &b.ids[..1]);
    fs::write(&was[0].path, "別人的檔案").unwrap();
    assert_eq!(e.untrash(&bin, &gone)[0].1.code(), "taken");
    assert_eq!(fs::read_to_string(&was[0].path).unwrap(), "別人的檔案");
    assert!(gone[0].inside.exists() && b.store.images().unwrap().len() == 1);

    fs::remove_file(&was[0].path).unwrap();
    fs::remove_file(&gone[0].inside).unwrap();
    assert_eq!(e.untrash(&bin, &gone)[0].1.code(), "missing");
}

#[test]
fn trashing_what_is_on_the_desktop_does_not_blank_it() {
    let b = bench(&[50, 60]);
    let (bin, e) = (can(&b), Engine::new(&b.store));
    let now = at("2026-12-29T12:00").timestamp();
    e.hang(&b.desk, "A", b.ids[0], now).unwrap();
    let path = b.store.image(b.ids[0]).unwrap().path;
    b.desk.set("B", &path).unwrap();
    e.trash(&b.desk, &bin, &b.ids[..1]);
    for d in ["A", "B"] {
        let f = b.desk.current(d).unwrap();
        assert!(f.exists() && f != path, "{d}：{f:?}");
    }
    assert_eq!(b.store.wall("A").unwrap().unwrap().file, b.desk.current("A").unwrap());
    assert!(b.store.wall("B").unwrap().is_none(), "不是 Seren 掛的就不記");
}

#[test]
fn formats_the_system_cannot_show_are_converted_first() {
    let b = bench(&[50]);
    b.desk.picky.replace(true);
    let e = Engine::new(&b.store);
    e.hang(&b.desk, "A", b.ids[0], Timestamp::now()).unwrap();
    let f = b.desk.current("A").unwrap();
    assert!(f.extension().unwrap() == "jpg" && f.starts_with(b.store.dir()), "{f:?}");
    assert_eq!(image::image_dimensions(&f).unwrap(), (200, 100), "剛好是螢幕的大小");
}

#[test]
fn the_lock_screen_follows_the_main_display() {
    let b = bench(&[50, 60, 70]);
    let mut e = Engine::new(&b.store);
    let now = Timestamp::now();
    b.own("A");
    let first = e.hang(&b.desk, "A", b.ids[0], now).unwrap();
    let a = b.desk.current("A").unwrap();
    assert_eq!(b.desk.locked.borrow().as_slice(), std::slice::from_ref(&a));
    e.hang(&b.desk, "B", b.ids[1], now).unwrap();
    e.try_on(&b.desk, "A", b.ids[2]).unwrap();
    assert_eq!(b.desk.locked.borrow().len(), 1);
    e.try_back(&b.desk).unwrap();
    let second = e.hang(&b.desk, "A", b.ids[1], now).unwrap();
    e.undo(&b.desk, &second).unwrap();
    assert_eq!(b.desk.locked.borrow().last(), Some(&a), "復原時一起回來");
    let n = b.desk.locked.borrow().len();
    e.undo(&b.desk, &first).unwrap();
    assert_eq!(b.desk.locked.borrow().len(), n);

    b.desk.broken.replace(Some("鎖定畫面".into()));
    e.hang(&b.desk, "A", b.ids[2], now).unwrap();
    assert_eq!(b.showing("A"), b.ids[2]);
    assert_eq!(e.lock_error().unwrap().code(), "desktop");
    e.configure(Settings { lock_screen: false, ..e.settings }).unwrap();
    e.hang(&b.desk, "A", b.ids[1], now).unwrap();
    assert!(e.lock_error().is_none());
}

fn every(e: Every) -> Schedule {
    Schedule { every: e, night_dark: false, ..Default::default() }
}

impl Bench {
    fn rotating(&self, e: &mut Engine, d: &str, s: Schedule, ago: i64) -> i64 {
        let a = self.album(s);
        e.hang_album(&self.desk, d, a, &ZonedDateTime::now()).unwrap();
        self.store.turned(a, &self.store.round(a).unwrap(), Timestamp::now() - ago.milliseconds()).unwrap();
        a
    }

    fn play(&self, e: Engine, battery: bool, script: &[(u64, Note)], ms: u64) -> Vec<(u64, String)> {
        let pace = Pace { space: Duration::from_millis(100), displays: Duration::from_millis(150), woke: Duration::from_millis(200), late: Duration::from_secs(2), retry: Duration::from_millis(500) };
        let (tx, rx) = mpsc::channel();
        let (out, start, e) = (RefCell::new(vec![]), Instant::now(), Mutex::new(e));
        std::thread::scope(|s| {
            s.spawn(move || {
                for (at, n) in script.iter().copied().chain([(ms, Note::Stop)]) {
                    std::thread::sleep(Duration::from_millis(at).saturating_sub(start.elapsed()));
                    tx.send(n).unwrap();
                }
            });
            resident::run(&e, &self.desk, battery, rx, &pace, &|r| {
                assert!(e.try_lock().is_ok(), "通知介面時不能還鎖著");
                out.borrow_mut().extend(r.unwrap().into_iter().map(|c| (start.elapsed().as_millis() as u64, c.display)));
            });
        });
        out.into_inner()
    }
}
fn woke() -> Note {
    Note::System(Event::Woke)
}

#[test]
fn resident_turns_on_time_and_only_once() {
    let b = bench(&[50, 60, 70]);
    let mut e = Engine::new(&b.store);
    b.rotating(&mut e, "A", every(Every::Hour), 3_600_000 - 400);
    let log = b.play(e, false, &[], 1500);
    assert!(matches!(&log[..], [(400..=700, d)] if d == "A"), "{log:?}");
}

#[test]
fn one_wake_is_one_picture_even_when_a_screen_shows_up_late() {
    let b = bench(&[50, 60, 70]);
    let mut e = Engine::new(&b.store);
    b.rotating(&mut e, "A", every(Every::Wake), 1000);
    b.rotating(&mut e, "B", every(Every::Wake), 1000);
    let late = b.desk.screens.borrow_mut().pop().unwrap();
    b.desk.late.replace(Some((Instant::now() + Duration::from_millis(700), late)));
    let shown = Note::System(Event::Displays);
    let log = b.play(e, false, &[(50, woke()), (60, woke()), (120, shown), (720, shown), (730, shown)], 1500);
    assert!(matches!(&log[..], [(150..=600, a), (850..=1200, b)] if a == "A" && b == "B"), "{log:?}");
}

#[test]
fn battery_holds_rotation_and_power_makes_up_for_it() {
    let (on, off) = (Note::System(Event::Battery(true)), Note::System(Event::Battery(false)));
    for plan in [every(Every::Hour), every(Every::Wake)] {
        let b = bench(&[50, 60, 70]);
        let mut e = Engine::new(&b.store);
        b.rotating(&mut e, "A", plan, 3_600_000 - 200);
        let log = b.play(e, true, &[(100, woke()), (600, on), (800, off), (900, on), (1000, off)], 1500);
        assert!(matches!(&log[..], [(800..=1000, _)]), "{plan:?} {log:?}");

        let mut e = Engine::new(&b.store);
        e.configure(Settings { battery_pause: false, ..e.settings }).unwrap();
        b.rotating(&mut e, "A", plan, 3_600_000 - 200);
        assert_eq!(b.play(e, true, &[(100, woke())], 800).len(), 1, "{plan:?}");
    }
}

#[test]
fn switching_spaces_quickly_catches_up_once() {
    let b = bench(&[50]);
    let space = Note::System(Event::Space);
    let other = PathBuf::from("/別的/桌布.jpg");
    for follow in [true, false] {
        let mut e = Engine::new(&b.store);
        e.configure(Settings { follow_spaces: follow, ..e.settings }).unwrap();
        e.hang(&b.desk, "A", b.ids[0], Timestamp::now()).unwrap();
        let mine = b.desk.current("A").unwrap();
        b.desk.drift.replace(Some((Instant::now() + Duration::from_millis(100), other.clone())));
        let log = b.play(e, false, &[(120, space), (160, space), (200, space)], 600);
        if follow {
            assert!(matches!(&log[..], [(250..=500, d)] if d == "A"), "{log:?}");
        } else {
            assert!(log.is_empty(), "{log:?}");
        }
        assert_eq!(b.desk.current("A").unwrap(), if follow { mine } else { other.clone() });
        assert_eq!(b.store.settings().unwrap().follow_spaces, follow, "設定要存得起來");
    }
}

#[test]
fn starting_up_catches_up_but_does_not_put_back_what_the_user_changed() {
    let b = bench(&[50, 60, 70]);
    let mut e = Engine::new(&b.store);
    b.rotating(&mut e, "A", every(Every::Hour), 9_000_000);
    e.hang(&b.desk, "B", b.ids[0], Timestamp::now()).unwrap();
    let mine = b.desk.picture("我換的");
    b.desk.set("B", &mine).unwrap();
    let log = b.play(Engine::new(&b.store), false, &[(50, Note::System(Event::Space))], 400);
    assert!(matches!(&log[..], [(_, d)] if d == "A"), "{log:?}");
    assert_eq!(b.desk.current("B").unwrap(), mine, "切換空間也不會補回去");
    e.hang(&b.desk, "B", b.ids[1], Timestamp::now()).unwrap();
    let ours = b.desk.current("B").unwrap();
    Engine::new(&b.store).yield_changed(&b.desk).unwrap();
    b.desk.set("B", &mine).unwrap();
    let back = Engine::new(&b.store).signal(&b.desk, Signal::Space, true, &ZonedDateTime::now()).unwrap();
    assert_eq!(back.iter().map(|c| c.display.as_str()).collect::<Vec<_>>(), ["B"]);
    assert_eq!(b.desk.current("B").unwrap(), ours);
}

#[test]
fn a_screen_can_leave_an_album_and_keep_its_picture() {
    let b = bench(&[50, 60, 70]);
    let mut e = Engine::new(&b.store);
    let now = at("2026-12-28T10:00");
    let a = b.album(PLAIN);
    assert!(e.release(&b.desk, "A").unwrap().is_none());
    for d in ["A", "B"] {
        e.hang_album(&b.desk, d, a, &now).unwrap();
    }
    let (left, sets) = (b.desk.current("A").unwrap(), *b.desk.sets.borrow());
    let before = e.release(&b.desk, "A").unwrap().unwrap();
    assert_eq!((b.desk.current("A").unwrap(), *b.desk.sets.borrow()), (left.clone(), sets), "桌布不用動");
    assert_eq!(b.store.wall("A").unwrap().unwrap().target, Target::Image(b.ids[0]));
    let turned = e.signal(&b.desk, Signal::Tick, false, &at("2026-12-28T11:00")).unwrap();
    assert_eq!(turned.iter().map(|c| c.display.as_str()).collect::<Vec<_>>(), ["B"]);
    e.undo(&b.desk, &before).unwrap();
    assert_eq!((b.store.wall("A").unwrap().unwrap().target, b.desk.current("A").unwrap()), (Target::Album(a), left));

    let mine = b.desk.picture("我換的");
    b.desk.set("A", &mine).unwrap();
    let mut e = Engine::new(&b.store);
    let before = e.release(&b.desk, "A").unwrap().unwrap();
    assert!(b.store.wall("A").unwrap().is_none());
    e.signal(&b.desk, Signal::Space, false, &at("2026-12-28T11:01")).unwrap();
    assert_eq!(b.desk.current("A").unwrap(), mine);
    let gone = b.desk.screens.borrow_mut().remove(0);
    e.undo(&b.desk, &before).unwrap();
    assert_eq!(b.store.wall("A").unwrap().unwrap().target, Target::Album(a));
    b.desk.screens.borrow_mut().insert(0, gone);
}

#[test]
fn an_empty_album_does_not_keep_the_computer_busy() {
    let b = bench(&[50]);
    let mut e = Engine::new(&b.store);
    b.rotating(&mut e, "A", every(Every::Hour), 9_000_000);
    b.store.set_hidden(b.ids[0], true).unwrap();
    let before = *b.desk.asked.borrow();
    assert!(b.play(e, false, &[], 1300).is_empty());
    let n = *b.desk.asked.borrow() - before;
    assert!(n < 30, "1.3 秒問了螢幕 {n} 次");
}

#[test]
fn a_try_that_cannot_start_leaves_nothing_behind() {
    let b = bench(&[50, 60, 70]);
    let mut e = Engine::new(&b.store);
    b.own("A");
    let now = at("2026-12-29T12:00");
    b.desk.broken.replace(Some("A".into()));
    assert!(e.try_on(&b.desk, "A", b.ids[0]).is_err());
    assert!(!b.store.dir().join("trying.json").exists());
    b.desk.broken.replace(None);

    e.hang(&b.desk, "A", b.ids[1], now.timestamp()).unwrap();
    let hung = b.desk.current("A");
    b.own("A");
    assert_eq!(e.signal(&b.desk, Signal::Space, false, &now).unwrap().len(), 1, "沒有卡在試看");
    e.try_on(&b.desk, "A", b.ids[2]).unwrap();
    e.try_back(&b.desk).unwrap();
    assert_eq!(b.desk.current("A"), hung);
}

#[test]
fn a_failed_way_back_is_tried_again() {
    let b = bench(&[50, 60]);
    let mut e = Engine::new(&b.store);
    let (mine, now) = (b.own("A"), at("2026-12-29T12:00"));
    e.try_on(&b.desk, "A", b.ids[0]).unwrap();
    b.desk.broken.replace(Some("A".into()));
    assert!(e.try_back(&b.desk).is_err());
    b.desk.broken.replace(None);
    e.try_on(&b.desk, "A", b.ids[1]).unwrap();
    e.try_back(&b.desk).unwrap();
    assert_eq!(b.desk.current("A"), Some(mine.clone()), "再試一張，還是回到最早的");

    e.try_on(&b.desk, "A", b.ids[0]).unwrap();
    b.desk.broken.replace(Some("A".into()));
    assert!(e.try_back(&b.desk).is_err());
    b.desk.broken.replace(None);
    e = Engine::new(&b.store);
    e.signal(&b.desk, Signal::Woke(now.timestamp()), true, &now).unwrap();
    assert_eq!(b.desk.current("A"), Some(mine), "重開之後也會補");

    e.try_on(&b.desk, "A", b.ids[0]).unwrap();
    b.desk.broken.replace(Some("A".into()));
    assert!(e.try_back(&b.desk).is_err());
    b.desk.broken.replace(None);
    e.hang(&b.desk, "A", b.ids[0], now.timestamp()).unwrap();
    let hung = b.desk.current("A");
    Engine::new(&b.store).signal(&b.desk, Signal::Space, true, &now).unwrap();
    assert_eq!(b.desk.current("A"), hung, "後來正式掛了，就不再換回去");
}

#[test]
fn a_screen_unplugged_during_a_try_is_put_right_when_it_returns() {
    let b = bench(&[50, 60]);
    let now = at("2026-12-29T12:00");
    let mine = b.own("B");
    let shown = |e: &mut Engine, d: Display| {
        b.desk.plug(d);
        e.signal(&b.desk, Signal::Displays, true, &now).unwrap();
        b.desk.current("B").unwrap()
    };
    let mut e = Engine::new(&b.store);
    e.try_on(&b.desk, "B", b.ids[0]).unwrap();
    let d = b.desk.unplug();
    e.try_back(&b.desk).unwrap();
    assert_eq!(shown(&mut e, d), mine);

    e.try_on(&b.desk, "B", b.ids[0]).unwrap();
    let d = b.desk.unplug();
    e = Engine::new(&b.store);
    e.try_recover(&b.desk).unwrap();
    assert_eq!(shown(&mut e, d), mine, "試看到一半當掉，打開時螢幕不在");

    let before = e.hang(&b.desk, "B", b.ids[1], now.timestamp()).unwrap();
    let d = b.desk.unplug();
    e.undo(&b.desk, &before).unwrap();
    assert_eq!(shown(&mut e, d), mine, "復原時螢幕不在也一樣");
}

#[test]
fn going_back_to_nothing_is_reported() {
    let b = bench(&[50]);
    let mut e = Engine::new(&b.store);
    e.try_on(&b.desk, "A", b.ids[0]).unwrap();
    assert_eq!(e.try_back(&b.desk).unwrap_err().code(), "original");
    b.own("A");
    e.try_on(&b.desk, "A", b.ids[0]).unwrap();
    e.try_back(&b.desk).unwrap();
}

#[test]
fn the_users_own_layout_comes_back_too() {
    let b = bench(&[50, 60]);
    let mut e = Engine::new(&b.store);
    let centered = Style { scale: 2, clip: false, color: Some([0.1, 0.2, 0.3, 1.0]) };
    let mine = b.own("A");
    b.desk.styles.borrow_mut().insert("A".into(), centered.clone());
    e.try_on(&b.desk, "A", b.ids[0]).unwrap();
    assert_eq!(b.desk.style("A"), None);
    e.try_back(&b.desk).unwrap();
    assert_eq!((b.desk.current("A"), b.desk.style("A")), (Some(mine), Some(centered.clone())));

    b.desk.shared.replace(true);
    let now = Timestamp::now();
    let before = e.hang(&b.desk, "A", b.ids[0], now).unwrap();
    assert_eq!(before.style, Some(centered));
    e.hang(&b.desk, "B", b.ids[1], now).unwrap();
    e.undo(&b.desk, &before).unwrap();
    assert_eq!(b.desk.style("A"), None, "另一個螢幕還掛著 Seren 的，不能一起改掉");
}

#[test]
fn a_renamed_wallpaper_still_follows() {
    let b = bench(&[50, 60]);
    let mut e = Engine::new(&b.store);
    let now = at("2026-12-29T12:00");
    e.hang(&b.desk, "A", b.ids[0], now.timestamp()).unwrap();
    let before = e.hang(&b.desk, "A", b.ids[1], now.timestamp()).unwrap();
    for (n, id) in [(0, b.ids[0]), (1, b.ids[1])] {
        let old = b.store.image(id).unwrap().path;
        let new = old.with_file_name(format!("改名{n}.png"));
        fs::rename(&old, &new).unwrap();
        import::run(&b.store, &[new], &Options { threads: 1 }, &Control::default(), &|_| {}).unwrap();
    }
    b.own("A");
    let c = e.signal(&b.desk, Signal::Space, false, &now).unwrap();
    assert!(c[0].result.is_ok(), "{c:?}");
    assert_eq!(b.desk.current("A"), Some(b.store.image(b.ids[1]).unwrap().path));
    e.undo(&b.desk, &before).unwrap();
    assert_eq!(b.desk.current("A"), Some(b.store.image(b.ids[0]).unwrap().path));
}

#[test]
fn another_space_showing_the_old_picture_is_not_a_change() {
    let b = bench(&[50]);
    let old = b.own("A");
    let now = at("2026-12-29T12:00");
    Engine::new(&b.store).hang(&b.desk, "A", b.ids[0], now.timestamp()).unwrap();
    let hung = b.desk.current("A");
    b.desk.set("A", &old).unwrap();
    let mut e = Engine::new(&b.store);
    e.yield_changed(&b.desk).unwrap();
    e.signal(&b.desk, Signal::Space, true, &now).unwrap();
    assert_eq!(b.desk.current("A"), hung);
}

#[test]
fn a_night_without_a_usable_dark_picture_goes_on_with_the_rest() {
    let b = bench(&[20, 210, 220]);
    let mut e = Engine::new(&b.store);
    let a = b.album(Schedule { night_dark: true, ..PLAIN });
    fs::remove_file(b.store.image(b.ids[0]).unwrap().path).unwrap();
    e.hang_album(&b.desk, "A", a, &at("2026-12-29T20:00")).unwrap();
    assert_eq!(b.showing("A"), b.ids[1]);
    e.signal(&b.desk, Signal::Tick, false, &at("2026-12-29T21:00")).unwrap();
    assert_eq!(b.showing("A"), b.ids[2]);
}

#[test]
fn ending_a_try_on_another_space_leaves_that_space_alone() {
    let b = bench(&[50, 60]);
    let now = at("2026-12-29T12:00");
    let space = |f: &Path| _ = b.desk.on.borrow_mut().insert("A".into(), f.into());
    let (mine, other) = (b.own("A"), b.desk.picture("另一個空間"));
    let mut e = Engine::new(&b.store);
    e.try_on(&b.desk, "A", b.ids[0]).unwrap();
    let tried = b.desk.current("A").unwrap();
    std::thread::sleep(Duration::from_millis(2100)); // 引擎這段時間內只信自己記的
    space(&other);
    e.try_back(&b.desk).unwrap();
    assert_eq!(b.desk.current("A"), Some(other.clone()));
    space(&tried);
    e.signal(&b.desk, Signal::Space, true, &now).unwrap();
    assert_eq!(b.desk.current("A"), Some(mine.clone()), "回到試看的空間才換回去");

    Engine::new(&b.store).try_on(&b.desk, "A", b.ids[0]).unwrap();
    space(&other);
    e = Engine::new(&b.store);
    e.try_recover(&b.desk).unwrap();
    assert_eq!(b.desk.current("A"), Some(other));
    space(&tried);
    e.signal(&b.desk, Signal::Space, true, &now).unwrap();
    assert_eq!(b.desk.current("A"), Some(mine), "當掉後在別的空間打開也一樣");
}

#[test]
fn what_is_owed_is_put_right_at_start_without_any_signal() {
    let b = bench(&[50, 60]);
    let mine = b.own("B");
    let now = at("2026-12-29T12:00").timestamp();
    for hung in [false, true] {
        let mut e = Engine::new(&b.store);
        if hung {
            e.hang(&b.desk, "B", b.ids[1], now).unwrap();
        }
        let was = b.desk.current("B");
        e.try_on(&b.desk, "B", b.ids[0]).unwrap();
        let d = b.desk.unplug();
        e.try_back(&b.desk).unwrap();
        b.desk.plug(d);
        assert_ne!(b.desk.current("B"), was);
        b.play(Engine::new(&b.store), false, &[], 100);
        assert_eq!(b.desk.current("B"), was);
        assert_eq!(b.store.wall("B").unwrap().is_some(), hung, "本來是 Seren 掛的就還是");
    }
    assert!(mine.exists());
}

#[test]
fn an_original_on_an_ejected_drive_comes_back_with_the_drive() {
    let b = bench(&[50]);
    let now = at("2026-12-29T12:00");
    let (drive, away) = (b.store.dir().with_file_name("硬碟"), b.store.dir().with_file_name("拔掉了"));
    let mine = b.own("A");
    fs::create_dir(&drive).unwrap();
    let far = drive.join("我的.png");
    fs::copy(&mine, &far).unwrap();
    b.desk.set("A", &far).unwrap();
    let mut e = Engine::new(&b.store);
    e.try_on(&b.desk, "A", b.ids[0]).unwrap();
    fs::rename(&drive, &away).unwrap();
    assert_eq!(e.try_back(&b.desk).unwrap_err().code(), "missing");
    fs::rename(&away, &drive).unwrap();
    e.signal(&b.desk, Signal::Space, true, &now).unwrap();
    assert_eq!(b.desk.current("A"), Some(far));
}

#[test]
fn keeping_a_try_remembers_what_other_spaces_still_show() {
    let b = bench(&[50]);
    let mine = b.own("A");
    let now = at("2026-12-29T12:00");
    let mut e = Engine::new(&b.store);
    e.try_on(&b.desk, "A", b.ids[0]).unwrap();
    e.try_keep(&b.desk, b.ids[0], now.timestamp()).unwrap();
    let kept = b.desk.current("A");
    b.desk.set("A", &mine).unwrap();
    e = Engine::new(&b.store);
    e.yield_changed(&b.desk).unwrap();
    e.signal(&b.desk, Signal::Space, true, &now).unwrap();
    assert_eq!(b.desk.current("A"), kept);
}

#[test]
fn two_pictures_on_two_displays_trade_places() {
    let b = bench(&[50, 60]);
    let mut e = Engine::new(&b.store);
    let a = b.album(PLAIN);
    for d in ["A", "B"] {
        e.hang_album(&b.desk, d, a, &at("2026-12-29T12:00")).unwrap();
    }
    for t in ["2026-12-29T13:00", "2026-12-29T14:00", "2026-12-29T15:00"] {
        let was = (b.showing("A"), b.showing("B"));
        e.signal(&b.desk, Signal::Tick, false, &at(t)).unwrap();
        assert_eq!((b.showing("B"), b.showing("A")), was, "{t}");
    }
}

#[test]
fn a_picture_the_system_refuses_does_not_stop_the_album() {
    let b = bench(&[50, 60, 70]);
    let mut e = Engine::new(&b.store);
    let a = b.album(PLAIN);
    b.desk.hated.replace(Some(b.store.image(b.ids[1]).unwrap().path));
    e.hang_album(&b.desk, "A", a, &at("2026-12-29T12:00")).unwrap();
    let turned = e.signal(&b.desk, Signal::Tick, false, &at("2026-12-29T13:00")).unwrap();
    assert!(turned[0].result.is_ok(), "{turned:?}");
    assert_eq!(b.showing("A"), b.ids[2]);
}

#[test]
fn two_spans_do_not_mix_when_a_display_returns() {
    let b = bench(&[50, 60]);
    let mut e = Engine::new(&b.store);
    let now = at("2026-12-29T12:00");
    let all = b.desk.screens.borrow().clone();
    let both = |e: &Engine, n: usize| {
        e.hang_span(&b.desk, b.ids[n], now.timestamp()).unwrap();
        [b.desk.current("A").unwrap(), b.desk.current("B").unwrap()]
    };
    let second = both(&e, 1);
    let first = both(&e, 0);
    b.desk.screens.replace(all[..1].to_vec());
    e.hang_span(&b.desk, b.ids[1], now.timestamp()).unwrap();
    b.desk.screens.replace(all);
    e.signal(&b.desk, Signal::Displays, false, &now).unwrap();
    assert_eq!([b.desk.current("A").unwrap(), b.desk.current("B").unwrap()], [second[0].clone(), first[1].clone()]);
}

#[test]
fn a_failed_untrash_leaves_the_newcomer_alone() {
    let b = bench(&[50, 60]);
    let (bin, e) = (can(&b), Engine::new(&b.store));
    let path = b.store.image(b.ids[0]).unwrap().path;
    let (gone, _) = e.trash(&b.desk, &bin, &b.ids[..1]);
    fs::copy(b.store.image(b.ids[1]).unwrap().path, &path).unwrap();
    import::run(&b.store, std::slice::from_ref(&path), &Options { threads: 1 }, &Control::default(), &|_| {}).unwrap();
    let album = b.store.create_album("新的", &b.store.images().unwrap().iter().map(|i| i.id).collect::<Vec<_>>()).unwrap();
    let was = (b.store.images().unwrap(), b.store.album_images(album).unwrap());
    assert_eq!(e.untrash(&bin, &gone)[0].1.code(), "taken");
    assert_eq!((b.store.images().unwrap(), b.store.album_images(album).unwrap()), was);
}

#[test]
fn one_picture_goes_on_every_display_or_none() {
    let b = bench(&[50, 100]);
    let (e, now) = (Engine::new(&b.store), at("2026-12-29T12:00").timestamp());
    e.hang(&b.desk, "A", b.ids[0], now).unwrap();
    let was = b.desk.current("A");
    b.desk.broken.replace(Some("B".into()));
    assert!(e.hang_all(&b.desk, b.ids[1], now).is_err());
    assert_eq!((b.desk.current("A"), b.store.image(b.ids[1]).unwrap().used), (was.clone(), 0));
    b.desk.broken.replace(None);
    let back = e.hang_all(&b.desk, b.ids[1], now).unwrap();
    assert_eq!((b.showing("A"), b.showing("B")), (b.ids[1], b.ids[1]));
    assert_eq!(b.store.image(b.ids[1]).unwrap().used, 1);
    e.undo(&b.desk, &back[0]).unwrap();
    assert_eq!(b.desk.current("A"), was);
}

#[test]
fn moving_the_crop_updates_what_is_on_the_desktop() {
    let b = bench(&[50, 60]);
    let mut e = Engine::new(&b.store);
    let now = at("2026-12-29T12:00");
    let a = b.store.create_album("一張", &b.ids[..1]).unwrap();
    e.hang_album(&b.desk, "B", a, &now).unwrap();
    e.hang(&b.desk, "A", b.ids[0], now.timestamp()).unwrap();
    let theirs = b.desk.picture("使用者換的");
    std::thread::sleep(Duration::from_millis(2100)); // 引擎這段時間內只信自己記的
    b.desk.set("A", &theirs).unwrap();
    let was = b.desk.current("B").unwrap();

    b.store.set_focus(b.ids[0], Focus { x: 0.0, y: 0.0 }).unwrap();
    e.refit(&b.desk, b.ids[0], now.timestamp()).unwrap();
    assert_ne!(b.desk.current("B").unwrap(), was);
    assert_eq!(b.store.wall("B").unwrap().unwrap().target, Target::Album(a), "照樣輪播");
    assert_eq!(b.desk.current("A"), Some(theirs));
    let sets = *b.desk.sets.borrow();
    e.refit(&b.desk, b.ids[0], now.timestamp()).unwrap();
    assert_eq!(*b.desk.sets.borrow(), sets, "沒變就不動桌面");
}

#[test]
fn a_new_gap_recuts_the_span() {
    let b = bench(&[50]);
    let mut e = Engine::new(&b.store);
    let now = at("2026-12-29T12:00").timestamp();
    e.hang_span(&b.desk, b.ids[0], now).unwrap();
    let on = || [b.desk.current("A").unwrap(), b.desk.current("B").unwrap()];
    let was = on();
    e.configure(Settings { gap: 60.0, ..e.settings }).unwrap();
    e.refit(&b.desk, b.ids[0], now).unwrap();
    assert!(on() != was && matches!(b.store.wall("B").unwrap().unwrap().target, Target::Span(_)));
}

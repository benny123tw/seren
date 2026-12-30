use image::{Rgb, RgbImage};
use seren_core::{import::{self, Control, Options, Summary}, store::Store, watch::Watch};
use std::{fs, path::{Path, PathBuf}, sync::{Arc, Mutex}, time::{Duration, Instant}};

struct Yard {
    _tmp: tempfile::TempDir,
    pics: PathBuf,
    store: Arc<Store>,
    runs: Arc<Mutex<Vec<Summary>>>,
}

fn png(p: &Path, n: u8) {
    RgbImage::from_fn(300, 200, |x, y| Rgb([n, (x / 2) as u8, y as u8])).save(p).unwrap();
}

fn yard() -> Yard {
    let tmp = tempfile::tempdir().unwrap();
    let pics = tmp.path().join("圖 片"); // Chinese folder name on purpose (non-English path); the /var symlink is deliberately left unresolved
    fs::create_dir_all(&pics).unwrap();
    let store = Arc::new(Store::open(&tmp.path().join("lib")).unwrap());
    store.add_folder(&pics, 0).unwrap();
    Yard { pics, store, runs: Default::default(), _tmp: tmp }
}

impl Yard {
    fn watch(&self) -> Watch {
        let (store, runs) = (self.store.clone(), self.runs.clone());
        let w = Watch::start(self.store.dir(), vec![self.pics.clone()], move || {
            let s = import::run(&store, &[], &Options { threads: 2 }, &Control::default(), &|_| {}).unwrap();
            runs.lock().unwrap().push(s);
        });
        std::thread::sleep(Duration::from_millis(700)); // Wait for the watch to attach; a freshly created folder has stale activity
        w
    }
    fn wait(&self, n: usize) -> Duration {
        let start = Instant::now();
        while self.runs.lock().unwrap().len() < n {
            assert!(start.elapsed() < Duration::from_secs(12), "timed out waiting for run {n}: {:?}", self.runs.lock().unwrap());
            std::thread::sleep(Duration::from_millis(20));
        }
        start.elapsed()
    }
    fn count(&self) -> usize {
        self.runs.lock().unwrap().len()
    }
    fn total(&self, f: fn(&Summary) -> usize) -> usize {
        self.runs.lock().unwrap().iter().map(f).sum()
    }
}

#[test]
fn new_changed_and_deleted_pictures_are_noticed() {
    let y = yard();
    let _w = y.watch();
    let before = y.count();

    for n in 0..30 {
        png(&y.pics.join(format!("{n}.png")), n);
        std::thread::sleep(Duration::from_millis(15));
    }
    println!("notified {:?} after writing 30 pictures", y.wait(before + 1));
    assert_eq!((y.count(), y.total(|s| s.added)), (before + 1, 30));

    fs::create_dir(y.pics.join("deep")).unwrap();
    fs::rename(y.pics.join("0.png"), y.pics.join("deep/new-name.png")).unwrap();
    fs::remove_file(y.pics.join("1.png")).unwrap();
    y.wait(before + 2);
    assert_eq!((y.total(|s| s.moved), y.total(|s| s.missing)), (1, 1));

    let n = y.count();
    fs::write(y.pics.join(".DS_Store"), "x").unwrap();
    fs::write(y.pics.join("notes.txt"), "x").unwrap();
    fs::write(y.pics.join("downloading.png.crdownload"), "x").unwrap();
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(y.count(), n);
}

#[test]
fn a_slow_copy_ends_up_as_one_good_picture() {
    let y = yard();
    let _w = y.watch();
    let (full, to) = (y._tmp.path().join("full.png"), y.pics.join("slow.png"));
    png(&full, 7);
    let b = fs::read(&full).unwrap();
    fs::write(&to, &b[..b.len() / 2]).unwrap();
    std::thread::sleep(Duration::from_secs(4));
    assert_eq!((y.total(|s| s.failed), y.total(|s| s.added)), (1, 0));
    fs::write(&to, &b).unwrap();
    let n = y.count();
    y.wait(n + 1);
    assert_eq!((y.total(|s| s.added), y.store.images().unwrap().len()), (1, 1), "must be read again once written, not stay broken");
}

#[test]
fn a_folder_that_leaves_and_returns_is_watched_again() {
    let y = yard();
    png(&y.pics.join("a.png"), 1);
    let _w = y.watch();
    import::run(&y.store, &[], &Options { threads: 1 }, &Control::default(), &|_| {}).unwrap();

    let away = y._tmp.path().join("other-name");
    let n = y.count();
    fs::rename(&y.pics, &away).unwrap();
    y.wait(n + 1);
    std::thread::sleep(Duration::from_secs(1));
    assert!(!y.store.folders().unwrap()[0].online);
    assert!(y.store.images().unwrap()[0].missing, "the parent is still there: the folder was renamed, not the drive unplugged");

    let n = y.count();
    fs::rename(&away, &y.pics).unwrap();
    y.wait(n + 1);
    std::thread::sleep(Duration::from_secs(6));
    assert!(y.store.folders().unwrap()[0].online && !y.store.images().unwrap()[0].missing);

    let n = y.count();
    png(&y.pics.join("b.png"), 2);
    y.wait(n + 1);
    assert_eq!(y.store.images().unwrap().len(), 2, "watching must continue after it returns");
}

#[test]
fn folders_can_be_added_and_dropped_while_running() {
    let y = yard();
    let w = y.watch();
    let more = y._tmp.path().join("another");
    fs::create_dir(&more).unwrap();
    y.store.add_folder(&more, 0).unwrap();
    w.set(vec![more.clone()]);
    std::thread::sleep(Duration::from_millis(2500));
    let n = y.count();
    png(&more.join("a.png"), 1);
    y.wait(n + 1);

    let n = y.count();
    png(&y.pics.join("b.png"), 2);
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(y.count(), n, "a dropped folder is no longer watched");
    drop(w);
    png(&more.join("c.png"), 3);
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(y.count(), n, "no more notifications after stopping");
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "mounts a temporary disk image"]
fn a_drive_can_be_ejected_and_plugged_back_in() {
    use std::process::Command;
    let run = |a: &[&str]| assert!(Command::new("hdiutil").args(a).output().unwrap().status.success(), "{a:?}");
    let y = yard();
    let name = format!("SerenTest{}", std::process::id());
    let (dmg, vol) = (y._tmp.path().join("d.dmg").to_str().unwrap().to_string(), format!("/Volumes/{name}"));
    run(&["create", "-size", "20m", "-fs", "APFS", "-volname", &name, &dmg]);
    let plug = || run(&["attach", "-nobrowse", &dmg]);
    let eject = || run(&["detach", &vol]);
    plug();
    let pics = PathBuf::from(&vol).join("wallpapers");
    fs::create_dir(&pics).unwrap();
    png(&pics.join("a.png"), 1);
    y.store.add_folder(&pics, 0).unwrap();
    let w = y.watch();
    w.set(vec![pics.clone()]);
    import::run(&y.store, &[], &Options { threads: 1 }, &Control::default(), &|_| {}).unwrap();
    std::thread::sleep(Duration::from_secs(3));

    let n = y.count();
    eject();
    println!("noticed {:?} after ejecting", y.wait(n + 1));
    std::thread::sleep(Duration::from_secs(1));
    let i = &y.store.images().unwrap()[0];
    assert!(!y.store.folders().unwrap()[1].online && !i.missing, "an unplugged drive does not make pictures missing");

    let n = y.count();
    plug();
    println!("noticed {:?} after plugging back in", y.wait(n + 1));
    std::thread::sleep(Duration::from_secs(6));
    let n = y.count();
    png(&pics.join("b.png"), 2);
    println!("new picture noticed after {:?}", y.wait(n + 1));
    eject();
    assert_eq!(y.store.images().unwrap().len(), 2);
}

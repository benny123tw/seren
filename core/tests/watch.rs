//! 用真的檔案系統試監看。每個測試都要等系統通知，會花幾秒。
use image::{Rgb, RgbImage};
use seren_core::{import::{self, Control, Options, Summary}, store::Store, watch::Watch};
use std::{fs, path::{Path, PathBuf}, sync::{Arc, Mutex}, time::{Duration, Instant}};

struct Yard {
    _tmp: tempfile::TempDir,
    pics: PathBuf,
    store: Arc<Store>,
    /// 每次通知後掃描的結果。
    runs: Arc<Mutex<Vec<Summary>>>,
}

fn png(p: &Path, n: u8) {
    RgbImage::from_fn(300, 200, |x, y| Rgb([n, (x / 2) as u8, y as u8])).save(p).unwrap();
}

fn yard() -> Yard {
    let tmp = tempfile::tempdir().unwrap();
    let pics = tmp.path().join("圖 片"); // 故意不解開 /var 這個捷徑
    fs::create_dir_all(&pics).unwrap();
    let store = Arc::new(Store::open(&tmp.path().join("lib")).unwrap());
    store.add_folder(&pics, 0).unwrap();
    Yard { pics, store, runs: Default::default(), _tmp: tmp }
}

impl Yard {
    fn watch(&self) -> Watch {
        let (store, runs) = (self.store.clone(), self.runs.clone());
        let w = Watch::start(vec![self.pics.clone()], move || {
            let s = import::run(&store, &[], &Options { threads: 2 }, &Control::default(), &|_| {}).unwrap();
            runs.lock().unwrap().push(s);
        });
        std::thread::sleep(Duration::from_millis(700)); // 等監看接好，剛建好的資料夾會有舊的動靜
        w
    }
    /// 等到掃過 `n` 次，回傳花了多久。
    fn wait(&self, n: usize) -> Duration {
        let start = Instant::now();
        while self.runs.lock().unwrap().len() < n {
            assert!(start.elapsed() < Duration::from_secs(12), "等不到第 {n} 次：{:?}", self.runs.lock().unwrap());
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

    // 一口氣來很多張，只掃一次
    for n in 0..30 {
        png(&y.pics.join(format!("{n}.png")), n);
        std::thread::sleep(Duration::from_millis(15));
    }
    println!("30 張寫完後 {:?} 收到通知", y.wait(before + 1));
    assert_eq!((y.count(), y.total(|s| s.added)), (before + 1, 30));

    fs::create_dir(y.pics.join("深")).unwrap();
    fs::rename(y.pics.join("0.png"), y.pics.join("深/新名字.png")).unwrap();
    fs::remove_file(y.pics.join("1.png")).unwrap();
    y.wait(before + 2);
    assert_eq!((y.total(|s| s.moved), y.total(|s| s.missing)), (1, 1));

    // 和圖無關的動靜不理
    let n = y.count();
    fs::write(y.pics.join(".DS_Store"), "x").unwrap();
    fs::write(y.pics.join("筆記.txt"), "x").unwrap();
    fs::write(y.pics.join("下載中.png.crdownload"), "x").unwrap();
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(y.count(), n);
}

#[test]
fn a_slow_copy_ends_up_as_one_good_picture() {
    let y = yard();
    let _w = y.watch();
    let (full, to) = (y._tmp.path().join("full.png"), y.pics.join("慢慢來.png"));
    png(&full, 7);
    let b = fs::read(&full).unwrap();
    // 停得夠久，中途一定會被掃到一次半截的
    fs::write(&to, &b[..b.len() / 2]).unwrap();
    std::thread::sleep(Duration::from_secs(4));
    assert_eq!((y.total(|s| s.failed), y.total(|s| s.added)), (1, 0));
    fs::write(&to, &b).unwrap();
    let n = y.count();
    y.wait(n + 1);
    assert_eq!((y.total(|s| s.added), y.store.images().unwrap().len()), (1, 1), "寫完後要重讀，不能一直當成壞的");
}

#[test]
fn a_folder_that_leaves_and_returns_is_watched_again() {
    let y = yard();
    png(&y.pics.join("a.png"), 1);
    let _w = y.watch();
    import::run(&y.store, &[], &Options { threads: 1 }, &Control::default(), &|_| {}).unwrap();

    let away = y._tmp.path().join("別的名字");
    let n = y.count();
    fs::rename(&y.pics, &away).unwrap();
    y.wait(n + 1);
    std::thread::sleep(Duration::from_secs(1));
    assert!(!y.store.folders().unwrap()[0].online);
    assert!(y.store.images().unwrap()[0].missing, "上一層還在，是資料夾被改名，不是硬碟沒接上");

    let n = y.count();
    fs::rename(&away, &y.pics).unwrap();
    y.wait(n + 1);
    std::thread::sleep(Duration::from_secs(6));
    assert!(y.store.folders().unwrap()[0].online && !y.store.images().unwrap()[0].missing);

    let n = y.count();
    png(&y.pics.join("b.png"), 2);
    y.wait(n + 1);
    assert_eq!(y.store.images().unwrap().len(), 2, "回來之後要繼續監看");
}

#[test]
fn folders_can_be_added_and_dropped_while_running() {
    let y = yard();
    let w = y.watch();
    let more = y._tmp.path().join("另一個");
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
    assert_eq!(y.count(), n, "拿掉的資料夾不再監看");
    drop(w);
    png(&more.join("c.png"), 3);
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(y.count(), n, "停掉之後不再通知");
}

/// 掛上真的磁碟映像再退出，當作插拔外接硬碟：`cargo test --test watch -- --ignored`
#[cfg(target_os = "macos")]
#[test]
#[ignore = "會掛載一個暫時的磁碟映像"]
fn a_drive_can_be_ejected_and_plugged_back_in() {
    use std::process::Command;
    let run = |a: &[&str]| assert!(Command::new("hdiutil").args(a).output().unwrap().status.success(), "{a:?}");
    let y = yard();
    let name = format!("SerenTest{}", std::process::id());
    let (dmg, vol) = (y._tmp.path().join("d.dmg").to_str().unwrap().to_string(), format!("/Volumes/{name}"));
    run(&["create", "-size", "20m", "-fs", "APFS", "-volname", &name, &dmg]);
    let plug = || run(&["attach", "-nobrowse", &dmg]);
    let eject = || run(&["detach", &vol]); // 被監看卡住的話，這裡會失敗
    plug();
    let pics = PathBuf::from(&vol).join("桌布");
    fs::create_dir(&pics).unwrap();
    png(&pics.join("a.png"), 1);
    y.store.add_folder(&pics, 0).unwrap();
    let w = y.watch();
    w.set(vec![pics.clone()]);
    import::run(&y.store, &[], &Options { threads: 1 }, &Control::default(), &|_| {}).unwrap();
    std::thread::sleep(Duration::from_secs(3));

    let n = y.count();
    eject();
    println!("退出後 {:?} 發現", y.wait(n + 1));
    std::thread::sleep(Duration::from_secs(1));
    let i = &y.store.images().unwrap()[0];
    assert!(!y.store.folders().unwrap()[1].online && !i.missing, "硬碟沒接上，圖不算不見");

    let n = y.count();
    plug();
    println!("插回後 {:?} 發現", y.wait(n + 1));
    std::thread::sleep(Duration::from_secs(6));
    let n = y.count();
    png(&pics.join("b.png"), 2);
    println!("新圖 {:?} 後發現", y.wait(n + 1));
    eject();
    assert_eq!(y.store.images().unwrap().len(), 2);
}

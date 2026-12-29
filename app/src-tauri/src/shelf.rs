//! 圖庫、螢幕和掃描，介面要的都從這裡拿。不碰 Tauri，所以能單獨測。
use crate::albums::{Filled, Goal, Into};
use jiff::Timestamp;
use seren_core::{
    Error, Result,
    analyze::TIERS,
    color::Swatch,
    decode::EXTENSIONS,
    desktop::Desktop,
    display::{self, Display, Focus, Rect},
    engine::{Before, Engine},
    import::{self, Control, Event, Summary},
    render,
    search::{self, Filter, Sort},
    store::{Folder, Gone, Image, Store, Target},
};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{
        Mutex, MutexGuard, RwLock,
        mpsc::{Receiver, RecvTimeoutError, channel},
    },
    time::{Duration, SystemTime},
};

/// 讀圖時多久告訴介面一次。
const BEAT: Duration = Duration::from_millis(120);
/// 猜資料夾時最多看幾個檔案，免得使用者的下載資料夾有幾十萬個。
const MOST: usize = 50_000;
/// 畫小螢幕時，螢幕之間空幾公釐。照真的邊框畫會擠在一起。
const AIR: f64 = 33.0;
/// 看大圖時可以要的高度。視窗再大也用不到更高的。
pub const LARGE: [u32; 3] = [1080, 1600, 2400];

#[derive(Clone, Debug, Serialize)]
pub struct Fail {
    pub code: &'static str,
    pub message: String,
}
impl From<Error> for Fail {
    fn from(e: Error) -> Self {
        Fail { code: e.code(), message: e.to_string() }
    }
}

/// 圖牆上的一張圖。
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Tile {
    pub id: i64,
    pub name: String,
    pub hash: String,
    pub w: u32,
    pub h: u32,
    pub color: String,
    /// 12 段色相，沒有就是灰階。
    pub hue: Option<u8>,
}
impl From<&Image> for Tile {
    fn from(i: &Image) -> Self {
        Tile { id: i.id, name: i.name(), hash: i.hash.clone(), w: i.width, h: i.height, color: i.average.hex(), hue: i.average.hue_bucket() }
    }
}

#[derive(Debug, Serialize)]
pub struct Screen {
    pub id: String,
    pub name: String,
    pub main: bool,
    pub px: (u32, u32),
    /// 畫小螢幕用的位置，照真實的大小，公釐。
    pub place: Rect,
    /// 現在掛的是圖庫裡的哪一張。使用者在別處換的就沒有。
    pub image: Option<i64>,
    /// 正在輪播哪個合輯。
    pub album: Option<i64>,
    /// 這張圖裁切時留住哪裡。
    pub focus: Focus,
    /// 現在的桌布的縮圖和主色。動態桌布之類讀不了的沒有。
    pub hash: Option<String>,
    pub palette: Vec<Swatch>,
}

#[derive(Debug, Serialize)]
pub struct Found {
    /// 整個圖庫，照排序。色帶用。
    pub all: Vec<i64>,
    /// 符合條件的，照排序。沒有設條件時是 None。
    pub hit: Option<Vec<i64>>,
}

#[derive(Debug, Serialize)]
pub struct Fit {
    pub display: String,
    pub cut: f64,
    pub sides: bool,
    pub scale: f64,
    pub soft: bool,
}

#[derive(Debug, Serialize)]
pub struct Paint {
    pub color: String,
    pub hue: Option<u8>,
}

/// 看大圖時旁邊寫的事。
#[derive(Debug, Serialize)]
pub struct Detail {
    pub folder: String,
    pub kind: String,
    pub bytes: u64,
    /// 毫秒。
    pub added: i64,
    pub used: u32,
    pub focus: Focus,
    pub palette: Vec<Paint>,
    /// 顏色相近的圖。
    pub near: Vec<i64>,
}

#[derive(Debug, Serialize)]
pub struct Guess {
    pub path: PathBuf,
    pub count: usize,
}

/// 要掃描了。`asked` 是使用者自己加的，介面會把進度擺在最前面。
#[derive(Default)]
pub struct Job {
    pub files: Vec<PathBuf>,
    pub asked: bool,
    /// 掃完要放進合輯的。
    pub into: Vec<Into>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Scan {
    pub asked: bool,
    pub found: usize,
    pub done: usize,
    /// 上次通知之後讀好的。
    pub fresh: Vec<Tile>,
    pub end: Option<End>,
    /// 掃完之後放進了哪個合輯。
    pub filled: Option<Filled>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum End {
    Done(Summary),
    Failed(Fail),
}

/// 做過的事，復原時從最後一步倒著來。
#[derive(Debug)]
pub enum Step {
    Wall(Before),
    /// 合輯裡原本有哪些圖。
    List(i64, Vec<i64>),
    /// 開了一個新合輯。
    New(i64),
    /// 刪了一個合輯。
    Gone(Gone),
}

pub type Desk = Box<dyn Desktop + Send + Sync>;
type Look = (String, Vec<Swatch>, Focus);

pub struct Shelf {
    pub store: &'static Store,
    pub(crate) desk: Desk,
    /// 不要在主執行緒上鎖它：mac 換桌布要等主執行緒，會互相等。
    pub(crate) engine: Mutex<Engine<'static>>,
    /// 檔案還在的圖。篩選和排序都在記憶體裡做。
    pub(crate) images: RwLock<Vec<Image>>,
    /// 最近做的一件事，只能復原這件。
    pub(crate) undo: Mutex<Vec<Step>>,
    /// 不在圖庫裡的桌布。檔案沒變就不用重讀。
    strangers: Mutex<HashMap<PathBuf, (Option<SystemTime>, Option<Look>)>>,
    ctl: Mutex<Control>,
}

pub(crate) fn hold<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn is_image(p: &Path) -> bool {
    p.extension().is_some_and(|e| EXTENSIONS.contains(&e.to_string_lossy().to_lowercase().as_str()))
}

impl Shelf {
    /// 圖庫會一直開到 app 結束，所以不收回來。
    pub fn open(dir: &Path, desk: Desk) -> Result<Self> {
        let store: &'static Store = Box::leak(Box::new(Store::open(dir)?));
        let me = Shelf {
            store,
            desk,
            engine: Mutex::new(Engine::new(store)),
            images: Default::default(),
            undo: Default::default(),
            strangers: Default::default(),
            ctl: Default::default(),
        };
        me.reload()?;
        Ok(me)
    }

    fn reload(&self) -> Result<()> {
        let all = self.store.images()?.into_iter().filter(|i| !i.missing).collect();
        *self.images.write().unwrap() = all;
        Ok(())
    }

    pub fn tiles(&self) -> Vec<Tile> {
        self.images.read().unwrap().iter().map(Tile::from).collect()
    }

    pub fn folders(&self) -> Result<Vec<Folder>> {
        self.store.folders()
    }

    pub fn find(&self, filter: &Filter, sort: Sort) -> Found {
        let (images, now) = (self.images.read().unwrap(), Timestamp::now());
        let ids = |f: &Filter| search::search(&images, f, sort, now).into_iter().map(|i| i.id).collect();
        let any = Filter { text: filter.text.trim().into(), ..filter.clone() } == Filter::default();
        Found { all: ids(&Filter::default()), hit: (!any).then(|| ids(filter)) }
    }

    // ── 螢幕 ──

    pub fn screens(&self) -> Result<Vec<Screen>> {
        let (all, walls) = (self.desk.displays()?, self.store.walls()?);
        let places = display::layout(&all, AIR);
        let files: Vec<_> = {
            let e = hold(&self.engine);
            all.iter().map(|d| e.current(&*self.desk, &d.id)).collect()
        };
        Ok(all
            .into_iter()
            .zip(places)
            .zip(files)
            .map(|((d, place), file)| {
                let hung = walls.iter().find(|w| w.display == d.id && Some(&w.file) == file.as_ref()).map(|w| w.image);
                let album = walls.iter().find(|w| w.display == d.id).and_then(|w| if let Target::Album(a) = w.target { Some(a) } else { None });
                let mine = file.as_ref().and_then(|f| self.shown(f, hung));
                let (image, look) = match mine {
                    Some((id, look)) => (Some(id), Some(look)),
                    None => (None, file.and_then(|f| self.stranger(&f))),
                };
                let (hash, palette, focus) = look.map_or((None, vec![], Focus::default()), |(h, p, f)| (Some(h), p, f));
                let Display { id, name, main, px, .. } = d;
                Screen { id, name, main, px, place, image, album, focus, hash, palette }
            })
            .collect())
    }

    /// 這個檔案是圖庫裡的哪一張。`hung` 是 Seren 自己掛的，裁過的檔案只有靠它才認得。
    fn shown(&self, file: &Path, hung: Option<i64>) -> Option<(i64, Look)> {
        let real = file.canonicalize().ok();
        let images = self.images.read().unwrap();
        let i = images.iter().find(|i| match hung {
            Some(id) => i.id == id,
            None => i.path == file || Some(&i.path) == real.as_ref(),
        })?;
        Some((i.id, (i.hash.clone(), i.palette.clone(), i.focus)))
    }

    fn stranger(&self, file: &Path) -> Option<Look> {
        if !is_image(file) {
            return None;
        }
        let stamp = fs::metadata(file).and_then(|m| m.modified()).ok();
        if let Some((_, look)) = hold(&self.strangers).get(file).filter(|s| s.0 == stamp) {
            return look.clone();
        }
        let look = import::look(self.store, file).ok().map(|(hash, a)| (hash, a.palette, Focus::default()));
        hold(&self.strangers).insert(file.into(), (stamp, look.clone()));
        look
    }

    pub fn fits(&self, image: i64) -> Result<Vec<Fit>> {
        let i = self.store.image(image)?;
        let of = |d: Display| {
            let f = display::fit((i.width, i.height), &d, i.focus);
            Fit { display: d.id, cut: f.cut, sides: f.sides, scale: f.scale, soft: f.soft() }
        };
        Ok(self.desk.displays()?.into_iter().map(of).collect())
    }

    pub fn hang(&self, display: &str, image: i64) -> Result<()> {
        let before = hold(&self.engine).hang(&*self.desk, display, image, Timestamp::now())?;
        self.did(vec![Step::Wall(before)]);
        self.take_in(&[image])?; // 用過的次數變了
        Ok(())
    }

    pub(crate) fn did(&self, steps: Vec<Step>) {
        *hold(&self.undo) = steps;
    }

    /// 回傳 false 表示沒有東西可以復原。中途失敗的話，還沒復原的留著，可以再試。
    pub fn undo(&self) -> Result<bool> {
        let mut last = hold(&self.undo);
        let any = !last.is_empty();
        while let Some(s) = last.last() {
            match s {
                Step::Wall(b) => hold(&self.engine).undo(&*self.desk, b)?,
                Step::List(a, images) => self.store.set_album_images(*a, images)?,
                Step::New(a) => _ = self.store.delete_album(*a)?,
                Step::Gone(g) => self.store.put_album(g)?,
            }
            last.pop();
        }
        Ok(any)
    }

    // ── 看大圖 ──

    /// 記憶體裡的這張圖。
    fn with<T>(&self, id: i64, f: impl FnOnce(&Image) -> T) -> Result<T> {
        let all = self.images.read().unwrap();
        all.iter().find(|i| i.id == id).map(f).ok_or_else(|| Error::NotFound(format!("圖 {id}")))
    }

    pub fn detail(&self, image: i64) -> Result<Detail> {
        let near = search::near(&self.images.read().unwrap(), image, 4);
        self.with(image, |i| Detail {
            folder: short(i.path.parent().unwrap_or(Path::new(""))),
            kind: i.path.extension().unwrap_or_default().to_string_lossy().to_uppercase(),
            bytes: i.bytes,
            added: i.added.as_millisecond(),
            used: i.used,
            focus: i.focus,
            palette: i.palette.iter().map(|s| Paint { color: s.color.hex(), hue: s.color.hue_bucket() }).collect(),
            near,
        })
    }

    /// 裁切時留住哪裡。下次掛的時候才用得到，桌面上的不會跟著動。
    pub fn focus(&self, image: i64, at: Focus) -> Result<()> {
        self.store.set_focus(image, at)?;
        self.take_in(&[image])?;
        Ok(())
    }

    pub fn path(&self, image: i64) -> Result<PathBuf> {
        let p = self.with(image, |i| i.path.clone())?;
        if p.exists() { Ok(p) } else { Err(Error::Missing(p)) }
    }

    // ── 試看 ──

    pub fn display(&self, id: &str) -> Result<Display> {
        self.desk.displays()?.into_iter().find(|d| d.id == id).ok_or_else(|| Error::NotFound(format!("螢幕 {id}")))
    }

    pub fn palette(&self, image: i64) -> Result<Vec<Swatch>> {
        self.with(image, |i| i.palette.clone())
    }

    /// 這幾張圖，照給的順序。已經不在的跳過。
    pub fn some(&self, ids: &[i64]) -> Vec<Tile> {
        let images = self.images.read().unwrap();
        let by: HashMap<i64, &Image> = images.iter().map(|i| (i.id, i)).collect();
        ids.iter().filter_map(|id| by.get(id).map(|i| Tile::from(*i))).collect()
    }

    pub fn try_on(&self, display: &str, image: i64) -> Result<()> {
        hold(&self.engine).try_on(&*self.desk, display, image)
    }

    pub fn try_back(&self) -> Result<()> {
        hold(&self.engine).try_back(&*self.desk)
    }

    pub fn try_keep(&self, image: i64) -> Result<()> {
        let before = hold(&self.engine).try_keep(&*self.desk, image, Timestamp::now())?;
        self.did(vec![Step::Wall(before)]);
        self.take_in(&[image])?;
        Ok(())
    }

    /// app 要關了，在主執行緒叫。引擎正忙就算了：它在等主執行緒，再等下去會卡死，下次打開會補。
    pub fn leave(&self) {
        if let Ok(mut e) = self.engine.try_lock() {
            let _ = e.try_back(&*self.desk);
        }
    }

    /// 上次試看到一半就當掉的話，先換回來。
    pub fn recover(&self) -> Result<()> {
        hold(&self.engine).try_recover(&*self.desk)
    }

    // ── 加圖 ──

    fn wallpapers(&self) -> Vec<PathBuf> {
        let on = |d: Display| self.desk.current(&d.id);
        let mut all: Vec<_> = self.desk.displays().unwrap_or_default().into_iter().filter_map(on).collect();
        all.retain(|f| is_image(f) && !f.starts_with(self.store.dir()));
        all.sort();
        all.dedup();
        all
    }

    /// 剛開 app 要掃什麼。第一次用時，先把桌面上現在的圖收進來。
    pub fn first(&self) -> Result<Job> {
        let new = self.store.folders()?.is_empty() && self.store.images()?.is_empty();
        Ok(Job { files: if new { self.wallpapers() } else { vec![] }, ..Default::default() })
    }

    /// 現在的桌布放在哪裡，那裡多半就是使用者放桌布的地方。
    pub fn guess(&self) -> Result<Vec<Guess>> {
        let have: Vec<_> = self.store.folders()?.into_iter().map(|f| f.path).collect();
        let home = std::env::home_dir().unwrap_or_default();
        let mut dirs: Vec<PathBuf> = self.wallpapers().iter().filter_map(|f| f.parent()).map(Path::to_path_buf).collect();
        dirs.dedup();
        dirs.retain(|d| {
            let system = ["/System", "/Library", "C:\\Windows"].iter().any(|s| d.starts_with(s)) || d.starts_with(home.join("Library"));
            !system && *d != home && d.parent().is_some() && !have.iter().any(|h| d.starts_with(h))
        });
        Ok(dirs.into_iter().map(|path| Guess { count: import::count(&path, MOST), path }).filter(|g| g.count > 1).collect())
    }

    /// 記下使用者選的資料夾和圖。`goal` 是掃完要放進哪個合輯。
    /// 回傳要掃的工作，什麼都不能用就是 None。
    pub fn add(&self, paths: &[PathBuf], goal: Option<Goal>) -> Result<Option<Job>> {
        let (mut files, mut all) = (vec![], vec![]);
        for p in paths.iter().map(|p| p.canonicalize().map(plain).unwrap_or_else(|_| p.clone())) {
            if p.is_dir() {
                self.store.add_folder(&p, 0)?;
                all.push(p);
            } else if is_image(&p) {
                files.push(p.clone());
                all.push(p);
            }
        }
        if all.is_empty() {
            return Ok(None);
        }
        Ok(Some(Job { files, asked: true, into: goal.map(|goal| Into { goal, paths: all }).into_iter().collect() }))
    }

    pub fn pause(&self, on: bool) {
        let ctl = hold(&self.ctl);
        if on { ctl.pause() } else { ctl.resume() }
    }

    /// 一次只掃一輪。掃的時候又有新的，掃完再一起處理。
    pub fn work(&self, jobs: Receiver<Job>, on: &(dyn Fn(Scan) + Sync)) {
        while let Ok(mut job) = jobs.recv() {
            for more in jobs.try_iter() {
                job.files.extend(more.files);
                job.asked |= more.asked;
                job.into.extend(more.into);
            }
            self.scan(job, on);
        }
    }

    pub fn scan(&self, Job { files, asked, into }: Job, on: &(dyn Fn(Scan) + Sync)) {
        let ctl = Control::default();
        *hold(&self.ctl) = ctl.clone();
        #[derive(Default)]
        struct Now {
            found: usize,
            done: usize,
            fresh: Vec<i64>,
            told: Option<(usize, usize)>,
        }
        let now = Mutex::new(Now::default());
        let tell = |end: Option<End>, filled: Option<Filled>| {
            let (found, done, ids) = {
                let mut n = hold(&now);
                if end.is_none() && n.told == Some((n.found, n.done)) {
                    return;
                }
                n.told = Some((n.found, n.done));
                (n.found, n.done, std::mem::take(&mut n.fresh))
            };
            on(Scan { asked, found, done, fresh: self.take_in(&ids).unwrap_or_default(), end, filled });
        };
        let result = std::thread::scope(|s| {
            let (stop, stopped) = channel::<()>();
            let beat = &tell;
            s.spawn(move || {
                while stopped.recv_timeout(BEAT) == Err(RecvTimeoutError::Timeout) {
                    beat(None, None);
                }
            });
            let r = import::run(self.store, &files, &Default::default(), &ctl, &|e| {
                let mut n = hold(&now);
                match e {
                    Event::Found(k) => return n.found = k,
                    Event::Added(id) | Event::Updated(id) | Event::Moved(id) => n.fresh.push(id),
                    Event::Skipped { .. } | Event::Failed { .. } => {}
                }
                n.done += 1;
            });
            drop(stop);
            r
        });
        let result = result.and_then(|s| self.reload().map(|_| s)).and_then(|s| Ok((s, self.fill(&into)?)));
        match result {
            Ok((s, filled)) => tell(Some(End::Done(s)), filled),
            Err(e) => tell(Some(End::Failed(e.into())), None),
        }
    }

    /// 從資料庫拿最新的樣子，放進記憶體。
    pub(crate) fn take_in(&self, ids: &[i64]) -> Result<Vec<Tile>> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let new: Vec<Image> = ids.iter().map(|&id| self.store.image(id)).collect::<Result<_>>()?;
        let (tiles, set) = (new.iter().map(Tile::from).collect(), ids.iter().copied().collect::<HashSet<_>>());
        let mut all = self.images.write().unwrap();
        all.retain(|i| !set.contains(&i.id));
        all.extend(new);
        Ok(tiles)
    }

    /// 縮圖檔。網址是 `/<指紋>/<高度>`，不合規矩的一律不給。比縮圖高的從原圖現做。
    pub fn thumb(&self, url: &str) -> Option<Vec<u8>> {
        let (hash, tier) = url.trim_start_matches('/').split_once('/')?;
        let tier = tier.parse().ok()?;
        if hash.len() != 32 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        if LARGE.contains(&tier) {
            let path = self.images.read().unwrap().iter().find(|i| i.hash == hash)?.path.clone();
            return render::large(&path, tier).ok();
        }
        fs::read(TIERS.contains(&tier).then(|| self.store.thumb(hash, tier))?).ok()
    }
}

/// 家目錄寫成 `~`，比較好讀。
fn short(p: &Path) -> String {
    match std::env::home_dir().and_then(|h| p.strip_prefix(h).ok().map(Path::to_path_buf)) {
        Some(rest) if cfg!(not(windows)) => Path::new("~").join(rest).display().to_string(),
        _ => p.display().to_string(),
    }
}

/// Windows 解開捷徑後會多出 `\\?\`，存起來會和別處的路徑對不上。
fn plain(p: PathBuf) -> PathBuf {
    match p.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(s) if !s.starts_with("UNC") => s.into(),
        _ => p,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use image::{Rgb, RgbImage};
    use seren_core::{color::Tone, search::Hue};
    use std::sync::Arc;

    /// 兩個螢幕的假桌面。
    #[derive(Default, Clone)]
    pub(crate) struct Fake(pub Arc<Mutex<HashMap<String, PathBuf>>>);
    impl Desktop for Fake {
        fn displays(&self) -> Result<Vec<Display>> {
            let d = |id: &str, x: f64| Display {
                id: id.into(),
                name: id.into(),
                main: x == 0.0,
                frame: Rect { x, y: 0.0, w: 1920.0, h: 1080.0 },
                px: (1920, 1080),
                mm: (600.0, 340.0),
            };
            Ok(vec![d("左", 0.0), d("右", 1920.0)])
        }
        fn current(&self, d: &str) -> Option<PathBuf> {
            self.0.lock().unwrap().get(d).cloned()
        }
        fn set(&self, d: &str, f: &Path) -> Result<()> {
            self.0.lock().unwrap().insert(d.into(), f.into());
            Ok(())
        }
    }

    pub(crate) struct Bench {
        _tmp: tempfile::TempDir,
        pub root: PathBuf,
        pub desk: Fake,
        pub shelf: Shelf,
    }
    pub(crate) fn bench() -> Bench {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        fs::create_dir_all(root.join("圖")).unwrap();
        let desk = Fake::default();
        let shelf = Shelf::open(&root.join("庫"), Box::new(desk.clone())).unwrap();
        Bench { _tmp: tmp, root, desk, shelf }
    }
    impl Bench {
        pub fn save(&self, name: &str, c: [u8; 3]) -> PathBuf {
            let p = self.root.join(name);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            RgbImage::from_fn(192, 108, |x, _| Rgb(c.map(|v| v.saturating_add((x % 8) as u8)))).save(&p).unwrap();
            p
        }
        pub fn scan(&self, job: Job) -> Vec<Scan> {
            let all = Mutex::new(vec![]);
            self.shelf.scan(job, &|s| all.lock().unwrap().push(s));
            all.into_inner().unwrap()
        }
        pub fn id(&self, name: &str) -> i64 {
            self.shelf.tiles().iter().find(|t| t.name == name).unwrap_or_else(|| panic!("沒有 {name}")).id
        }
    }

    #[test]
    fn adding_a_folder_reports_every_picture_exactly_once() {
        let b = bench();
        for n in 0..40 {
            b.save(&format!("圖/{n}.jpg"), [n as u8 * 6, 80, 120]);
        }
        fs::write(b.root.join("圖/壞.jpg"), "不是圖").unwrap();
        let job = b.shelf.add(&[b.root.join("圖")], None).unwrap().unwrap();
        assert!(job.asked && job.files.is_empty());
        let told = b.scan(job);
        let mut fresh: Vec<i64> = told.iter().flat_map(|s| s.fresh.iter().map(|t| t.id)).collect();
        fresh.sort();
        let mut have: Vec<i64> = b.shelf.tiles().iter().map(|t| t.id).collect();
        have.sort();
        assert_eq!((fresh.len(), &fresh), (40, &have));
        let last = told.last().unwrap();
        assert_eq!((last.found, last.done), (41, 41));
        assert!(matches!(&last.end, Some(End::Done(s)) if s.added == 40 && s.failed == 1));
        assert!(told[..told.len() - 1].iter().all(|s| s.end.is_none()));
    }

    #[test]
    fn deleted_files_leave_the_wall() {
        let b = bench();
        let (a, _) = (b.save("圖/a.jpg", [200, 30, 30]), b.save("圖/b.jpg", [30, 30, 200]));
        let job = b.shelf.add(&[b.root.join("圖")], None).unwrap().unwrap();
        b.scan(job);
        fs::remove_file(a).unwrap();
        b.scan(Job::default());
        assert_eq!(b.shelf.tiles().iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["b.jpg"]);
        assert_eq!(b.shelf.find(&Filter::default(), Sort::Light).all.len(), 1);
    }

    #[test]
    fn finding_keeps_the_whole_library_for_the_strip() {
        let b = bench();
        for (n, c) in [("暗.jpg", [10, 10, 12]), ("藍.jpg", [30, 60, 200]), ("亮.jpg", [240, 240, 235])] {
            b.save(&format!("圖/{n}"), c);
        }
        let job = b.shelf.add(&[b.root.join("圖")], None).unwrap().unwrap();
        b.scan(job);
        let all = [b.id("暗.jpg"), b.id("藍.jpg"), b.id("亮.jpg")];
        let find = |f: Filter| b.shelf.find(&f, Sort::Light);
        assert_eq!((find(Filter::default()).all, find(Filter::default()).hit), (all.to_vec(), None));
        // 只打了空白不算條件
        assert_eq!(find(Filter { text: "  ".into(), ..Default::default() }).hit, None);
        let gray = find(Filter { hue: Some(Hue::Gray), ..Default::default() });
        assert_eq!((gray.all, gray.hit), (all.to_vec(), Some(vec![all[0], all[2]])));
        assert_eq!(find(Filter { hue: Some(Hue::Gray), tone: Some(Tone::Mid), ..Default::default() }).hit, Some(vec![]));
        // 介面送來的樣子
        let f: Filter = serde_json::from_str(r#"{"hue":{"step":9},"tone":null,"suits":[192,108],"unused":true,"fresh":true,"text":"藍"}"#).unwrap();
        assert_eq!(find(f).hit, Some(vec![all[1]]));
    }

    #[test]
    fn hanging_shows_on_the_screen_and_can_be_undone() {
        let b = bench();
        let was = b.save("別處/原本.jpg", [90, 90, 30]);
        b.desk.set("左", &was).unwrap();
        b.save("圖/a.jpg", [200, 30, 30]);
        let job = b.shelf.add(&[b.root.join("圖")], None).unwrap().unwrap();
        b.scan(job);
        // 不在圖庫裡的桌布也要畫得出來，但不能算圖庫裡的圖
        let s = b.shelf.screens().unwrap();
        assert_eq!((s[0].image, s[0].hash.is_some(), s[0].palette.is_empty()), (None, true, false));
        assert!(b.shelf.thumb(&format!("/{}/128", s[0].hash.as_ref().unwrap())).is_some());
        assert_eq!((s[1].image, s[1].hash.is_none()), (None, true));
        assert_eq!(b.shelf.tiles().len(), 1);

        let a = b.id("a.jpg");
        assert!(!b.shelf.undo().unwrap());
        b.shelf.hang("左", a).unwrap();
        assert_eq!(b.shelf.screens().unwrap()[0].image, Some(a));
        assert_eq!(b.shelf.find(&Filter { unused: true, ..Default::default() }, Sort::Light).hit, Some(vec![]));
        assert!(b.shelf.undo().unwrap());
        assert_eq!(b.desk.current("左"), Some(was));
        assert!(!b.shelf.undo().unwrap());
        // 檔案不見了要說，而且不能把上一次的復原弄丟
        b.shelf.hang("左", a).unwrap();
        fs::remove_file(b.root.join("圖/a.jpg")).unwrap();
        assert_eq!(b.shelf.hang("右", a).unwrap_err().code(), "missing");
        assert!(b.shelf.undo().unwrap());
    }

    #[test]
    fn the_first_run_takes_in_the_desktop_and_guesses_the_folder() {
        let b = bench();
        let now = b.save("桌布們/現在.jpg", [30, 120, 90]);
        b.save("桌布們/夏天/海.jpg", [30, 60, 200]);
        b.desk.set("左", &now).unwrap();
        b.desk.set("右", &now).unwrap();
        let job = b.shelf.first().unwrap();
        assert_eq!((&job.files, job.asked), (&vec![now.clone()], false));
        b.scan(job);
        assert_eq!(b.shelf.screens().unwrap()[1].image, Some(b.id("現在.jpg")));
        let g = b.shelf.guess().unwrap();
        assert_eq!((g.len(), g[0].count, g[0].path.as_path()), (1, 2, now.parent().unwrap()));
        // 之後再開就不再自己收
        assert!(b.shelf.first().unwrap().files.is_empty());
        b.shelf.add(&[g[0].path.clone()], None).unwrap().unwrap();
        assert!(b.shelf.guess().unwrap().is_empty());
    }

    #[test]
    fn only_pictures_and_folders_can_be_added() {
        let b = bench();
        let txt = b.root.join("筆記.txt");
        fs::write(&txt, "x").unwrap();
        assert!(b.shelf.add(&[txt.clone(), b.root.join("沒有這個")], None).unwrap().is_none());
        let pic = b.save("單張.jpg", [1, 2, 3]);
        assert_eq!(b.shelf.add(&[txt, pic.clone()], None).unwrap().unwrap().files, [pic]);
        assert!(b.shelf.folders().unwrap().is_empty());
    }

    #[test]
    fn thumbnail_urls_cannot_reach_other_files() {
        let b = bench();
        b.save("圖/a.jpg", [200, 30, 30]);
        let job = b.shelf.add(&[b.root.join("圖")], None).unwrap().unwrap();
        b.scan(job);
        let hash = b.shelf.tiles()[0].hash.clone();
        assert!(b.shelf.thumb(&format!("/{hash}/320")).is_some());
        for bad in ["", "/", "/../library.sqlite", &format!("/{hash}/999"), &format!("/{hash}/320/../../x"), "/..%2f..%2flibrary.sqlite/128", &format!("/{}/128", "é".repeat(16))] {
            assert!(b.shelf.thumb(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn the_big_picture_knows_its_facts_and_remembers_the_crop() {
        let b = bench();
        let p = b.save("圖/夏天/紅.jpg", [200, 40, 40]);
        for (n, c) in [("粉.jpg", [210, 60, 60]), ("藍.jpg", [30, 60, 200])] {
            b.save(&format!("圖/{n}"), c);
        }
        let job = b.shelf.add(&[b.root.join("圖")], None).unwrap().unwrap();
        b.scan(job);
        let id = b.id("紅.jpg");
        let d = b.shelf.detail(id).unwrap();
        assert_eq!((d.kind.as_str(), d.bytes, d.used), ("JPG", fs::metadata(&p).unwrap().len(), 0));
        assert!(d.folder.ends_with("夏天") && !d.palette.is_empty());
        assert_eq!(d.near, [b.id("粉.jpg"), b.id("藍.jpg")]);
        assert_eq!(b.shelf.path(id).unwrap(), p);

        // 直的螢幕才看得出左右焦點；記住之後，掛上去的檔案不再是原圖
        let left = Focus { x: 0.1, y: 0.5 };
        b.shelf.focus(id, left).unwrap();
        assert_eq!(b.shelf.detail(id).unwrap().focus, left);
        b.shelf.hang("左", id).unwrap();
        assert_eq!(b.shelf.screens().unwrap()[0].focus, left);
        assert_eq!(b.shelf.detail(id).unwrap().used, 1);

        // 大張的從原圖做，原圖不見了就沒有
        let url = format!("/{}/1080", b.shelf.some(&[id])[0].hash);
        assert!(b.shelf.thumb(&url).is_some());
        fs::remove_file(&p).unwrap();
        assert!(b.shelf.thumb(&url).is_none());
        assert_eq!(b.shelf.path(id).unwrap_err().code(), "missing");
        assert!(b.shelf.detail(-1).is_err());
    }

    #[test]
    fn trying_goes_back_unless_kept() {
        let b = bench();
        let was = b.save("別處/原本.jpg", [90, 90, 30]);
        b.desk.set("左", &was).unwrap();
        for (n, c) in [("a.jpg", [200, 30, 30]), ("b.jpg", [30, 30, 200])] {
            b.save(&format!("圖/{n}"), c);
        }
        let job = b.shelf.add(&[b.root.join("圖")], None).unwrap().unwrap();
        b.scan(job);
        let [x, y] = ["a.jpg", "b.jpg"].map(|n| b.id(n));
        assert_eq!(b.shelf.some(&[y, -1, x]).iter().map(|t| t.id).collect::<Vec<_>>(), [y, x]);
        let now = || b.desk.current("左").unwrap();
        for end in [|s: &Shelf| s.try_back().unwrap(), |s: &Shelf| s.leave()] {
            b.shelf.try_on("左", x).unwrap();
            b.shelf.try_on("左", y).unwrap();
            assert_ne!(now(), was);
            end(&b.shelf);
            assert_eq!(now(), was);
        }
        assert!(!b.shelf.undo().unwrap(), "試看不算換過");
        b.shelf.try_on("左", x).unwrap();
        b.shelf.try_on("左", y).unwrap();
        b.shelf.try_keep(y).unwrap();
        assert_eq!(b.shelf.screens().unwrap()[0].image, Some(y));
        b.shelf.leave();
        assert_eq!(b.shelf.screens().unwrap()[0].image, Some(y), "留下的不會在關掉時被換回去");
        assert!(b.shelf.undo().unwrap());
        assert_eq!(now(), was, "復原一次就回到試看之前");
    }
}

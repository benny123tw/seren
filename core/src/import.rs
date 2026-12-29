//! 把圖片讀進圖庫。在背景跑，可以暫停、繼續、停止；已經讀好的馬上能用。
use crate::{
    Error, Result, analyze,
    decode::EXTENSIONS,
    error::At,
    store::{Skip, Stamp, Store},
};
use jiff::Timestamp;
use serde::Serialize;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, atomic::{AtomicUsize, Ordering}},
    time::UNIX_EPOCH,
};
use walkdir::WalkDir;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Run,
    Pause,
    Stop,
}

/// 匯入的遙控器，複製出去給介面用。
#[derive(Clone)]
pub struct Control(Arc<(Mutex<State>, Condvar)>);

impl Default for Control {
    fn default() -> Self {
        Control(Arc::new((Mutex::new(State::Run), Condvar::new())))
    }
}

impl Control {
    fn set(&self, to: State) {
        let mut s = self.0.0.lock().unwrap();
        if *s != State::Stop {
            *s = to;
        }
        self.0.1.notify_all();
    }
    pub fn pause(&self) {
        self.set(State::Pause)
    }
    pub fn resume(&self) {
        self.set(State::Run)
    }
    pub fn stop(&self) {
        self.set(State::Stop)
    }
    /// 暫停時等在這裡。回傳 false 表示該收工了。
    fn go(&self) -> bool {
        let s = self.0.1.wait_while(self.0.0.lock().unwrap(), |s| *s == State::Pause).unwrap();
        *s != State::Stop
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Event {
    /// 這次總共要讀幾張。已經讀過、沒變過的不算。
    Found(usize),
    Added(i64),
    Updated(i64),
    /// 認出是搬過家的舊圖，合輯和使用紀錄都還在。
    Moved(i64),
    Skipped { path: PathBuf, why: Skip },
    Failed { path: PathBuf, code: &'static str, message: String },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Summary {
    pub added: usize,
    pub updated: usize,
    pub moved: usize,
    pub narrow: usize,
    pub failed: usize,
    /// 檔案還在 iCloud 或 OneDrive，沒有下載，這次先不讀。
    pub in_cloud: usize,
    /// 這次發現不見了的圖。
    pub missing: usize,
    /// 現在找不到的資料夾。硬碟沒接上的，裡面的圖不會被當成不見。
    pub offline: Vec<PathBuf>,
    /// 沒有權限或讀不了的地方。裡面的圖維持原狀。
    pub unreadable: Vec<PathBuf>,
    pub stopped: bool,
}

pub struct Options {
    /// 幾張一起讀。預設用一半的核心，留一半給使用者。
    pub threads: usize,
}

impl Default for Options {
    fn default() -> Self {
        Options { threads: std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).max(1)) }
    }
}

struct Job {
    path: PathBuf,
    folder: Option<i64>,
    min_width: u32,
    stamp: Stamp,
}

/// 重新掃過所有資料夾，加上 `files` 這些單獨指定的圖。會擋住呼叫的執行緒，請在背景執行緒叫它。
pub fn run(store: &Store, files: &[PathBuf], opts: &Options, ctl: &Control, on: &(dyn Fn(Event) + Sync)) -> Result<Summary> {
    let mut sum = Summary::default();
    let (jobs, gone) = scan(store, files, &mut sum)?;
    on(Event::Found(jobs.len()));
    let (next, tally) = (AtomicUsize::new(0), Mutex::new(sum));
    let fatal: Mutex<Option<Error>> = Mutex::new(None);
    std::thread::scope(|s| {
        for _ in 0..opts.threads.clamp(1, jobs.len().max(1)) {
            s.spawn(|| {
                background();
                while ctl.go() {
                    let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) else { return };
                    match read(store, job) {
                        Ok(e) => {
                            let mut t = tally.lock().unwrap();
                            match &e {
                                Event::Added(_) => t.added += 1,
                                Event::Updated(_) => t.updated += 1,
                                Event::Moved(id) => {
                                    t.moved += 1;
                                    // 剛剛以為不見的，其實是搬家
                                    t.missing -= gone.contains(id) as usize;
                                }
                                Event::Skipped { .. } => t.narrow += 1,
                                Event::Failed { .. } => t.failed += 1,
                                Event::Found(_) => {}
                            }
                            drop(t);
                            on(e);
                        }
                        // 資料庫壞了或磁碟滿了，後面的也一定會失敗，不要硬跑
                        Err(e) => {
                            fatal.lock().unwrap().get_or_insert(e);
                            ctl.stop();
                        }
                    }
                }
            });
        }
    });
    if let Some(e) = fatal.into_inner().unwrap() {
        return Err(e);
    }
    let mut sum = tally.into_inner().unwrap();
    sum.stopped = next.load(Ordering::Relaxed) < jobs.len();
    Ok(sum)
}

/// 找出要讀的檔案，順便標記不見的和回來的。回傳要讀的，和這次才不見的。
fn scan(store: &Store, files: &[PathBuf], sum: &mut Summary) -> Result<(Vec<Job>, Vec<i64>)> {
    let known = store.images()?;
    let by_path: HashMap<&Path, _> = known.iter().map(|i| (i.path.as_path(), i)).collect();
    let skipped: HashMap<PathBuf, (Stamp, bool)> = store.skipped()?.into_iter().map(|(p, s, r)| (p, (s, r))).collect();
    let (mut jobs, mut back, mut gone): (Vec<Job>, Vec<i64>, Vec<i64>) = Default::default();
    let mut queued = std::collections::HashSet::new();

    let mut consider = |path: PathBuf, folder: Option<i64>, min_width: u32, asked: bool, sum: &mut Summary| {
        let Ok(meta) = fs::metadata(&path) else { return };
        let stamp = Stamp { bytes: meta.len(), modified: meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64) };
        if let Some(i) = by_path.get(path.as_path()) {
            if i.missing {
                back.push(i.id);
            }
            if i.bytes == stamp.bytes && i.modified == stamp.modified {
                return;
            }
        } else if let Some((s, removed)) = skipped.get(&path) {
            // 使用者親手加的，就算以前移除過或嫌太窄也要收
            if !asked && (*removed || *s == stamp) {
                return;
            }
        }
        if in_cloud(&meta) {
            sum.in_cloud += 1;
        } else if queued.insert(path.clone()) {
            jobs.push(Job { path, folder, min_width, stamp });
        }
    };

    for f in store.folders()? {
        if let Err(e) = fs::read_dir(&f.path) {
            let away = e.kind() == std::io::ErrorKind::NotFound;
            if away { &mut sum.offline } else { &mut sum.unreadable }.push(f.path.clone());
            if away == f.online {
                store.set_online(f.id, !away)?;
            }
            // 硬碟沒接上，裡面的圖不能當成不見；資料夾被刪或改名就是真的不見了
            if away && !unplugged(&f.path) {
                gone.extend(known.iter().filter(|i| i.folder == Some(f.id) && !i.missing).map(|i| i.id));
            }
            continue;
        }
        if !f.online {
            store.set_online(f.id, true)?;
        }
        let mut blind: Vec<PathBuf> = vec![];
        for e in WalkDir::new(&f.path).into_iter().filter_entry(|e| e.depth() == 0 || wanted(e.path())) {
            match e {
                Ok(e) if e.file_type().is_file() && is_image(e.path()) => consider(e.into_path(), Some(f.id), f.min_width, false, sum),
                Ok(_) => {}
                Err(e) => blind.extend(e.path().map(Path::to_path_buf)),
            }
        }
        gone.extend(
            known
                .iter()
                .filter(|i| i.folder == Some(f.id) && !i.missing && !blind.iter().any(|b| i.path.starts_with(b)))
                .filter(|i| lost(&i.path))
                .map(|i| i.id),
        );
        sum.unreadable.extend(blind);
    }
    for p in files {
        consider(p.clone(), None, 0, true, sum);
    }
    // 單獨加進來的圖沒有資料夾可以判斷：連上一層都不在，就當作硬碟沒接上
    gone.extend(known.iter().filter(|i| i.folder.is_none() && !i.missing && lost(&i.path) && i.path.parent().is_some_and(Path::exists)).map(|i| i.id));
    store.set_missing(&back, false)?;
    store.set_missing(&gone, true)?;
    sum.missing = gone.len();
    Ok((jobs, gone))
}

/// 不見的資料夾是因為整顆硬碟都不在。上一層還在的話，就是資料夾自己被刪或改名了。
fn unplugged(folder: &Path) -> bool {
    match folder.parent() {
        None => true, // Windows 的 `E:\`
        // mac 把每顆外接硬碟掛在這裡，硬碟拔掉後這一層還在
        Some(p) if cfg!(target_os = "macos") && p == Path::new("/Volumes") => true,
        Some(p) => !p.is_dir(),
    }
}

/// 確定不在，而不是沒有權限看。
fn lost(p: &Path) -> bool {
    matches!(p.try_exists(), Ok(false))
}

/// 隱藏檔，還有相簿、app 這類看起來像檔案的資料夾，都不進去。
pub(crate) fn wanted(p: &Path) -> bool {
    let name = p.file_name().unwrap_or_default().to_string_lossy();
    let pack = [".photoslibrary", ".app", ".bundle", ".madesktop", ".lrdata", ".lrlibrary"];
    !name.starts_with('.') && !pack.iter().any(|x| name.to_lowercase().ends_with(x))
}

pub(crate) fn is_image(p: &Path) -> bool {
    p.extension().is_some_and(|e| EXTENSIONS.contains(&e.to_string_lossy().to_lowercase().as_str()))
}

/// 還沒下載的 iCloud 或 OneDrive 檔案一讀就會觸發下載，可能是好幾 GB。
fn in_cloud(_meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        const OFFLINE: u32 = 0x1000;
        const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
        std::os::windows::fs::MetadataExt::file_attributes(_meta) & (OFFLINE | RECALL_ON_DATA_ACCESS) != 0
    }
    #[cfg(target_os = "macos")]
    {
        const SF_DATALESS: u32 = 0x4000_0000;
        std::os::macos::fs::MetadataExt::st_flags(_meta) & SF_DATALESS != 0
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    false
}

/// 告訴系統這是背景工作，使用者在忙的時候會讓路。
fn background() {
    #[cfg(target_os = "macos")]
    unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_UTILITY, 0);
    }
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}

/// 內容的指紋，縮圖用它命名。
fn hash(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex()[..32].to_string()
}

/// 讀一張不在圖庫裡的圖，備好縮圖但不收進來。介面要畫使用者在系統設定裡換的桌布時用。
pub fn look(store: &Store, path: &Path) -> Result<(String, analyze::Analysis)> {
    let bytes = fs::read(path).at(path)?;
    let (hash, a) = (hash(&bytes), analyze::analyze(&bytes)?);
    store.write_thumbs(&hash, &a)?;
    Ok((hash, a))
}

/// 資料夾裡有幾張圖，連子資料夾一起算。只看檔名，最多看 `most` 個檔案。
pub fn count(folder: &Path, most: usize) -> usize {
    let files = WalkDir::new(folder).into_iter().filter_entry(|e| e.depth() == 0 || wanted(e.path())).flatten();
    files.take(most).filter(|e| e.file_type().is_file() && is_image(e.path())).count()
}

/// 讀一張。單張圖的問題回報成事件；只有會影響全部的錯誤才往上丟。
fn read(store: &Store, job: &Job) -> Result<Event> {
    let Job { path, folder, min_width, stamp } = job;
    let failed = |e: Error| Event::Failed { path: path.clone(), code: e.code(), message: e.to_string() };
    let bytes = match fs::read(path).at(path) {
        Ok(b) => b,
        Err(e) => return Ok(failed(e)), // 沒權限或剛好被刪：不記，下次再試
    };
    let hash = hash(&bytes);
    let twins = store.find_by_hash(&hash)?;
    if !twins.iter().any(|t| t.path == *path) {
        // 內容一樣、原本的檔案又確定不在了，就是搬家或改名。硬碟沒接上的不算
        let folders = store.folders()?;
        let here = |t: &crate::store::Image| match t.folder {
            Some(f) => folders.iter().any(|x| x.id == f && x.online && x.path.exists()),
            None => t.path.parent().is_some_and(Path::exists),
        };
        for t in twins.iter().filter(|t| (t.missing || here(t)) && lost(&t.path)) {
            if store.move_image(t, path, *folder, *stamp)? {
                store.unskip(path)?;
                return Ok(Event::Moved(t.id));
            }
        }
    }
    let a = match analyze::analyze(&bytes) {
        Ok(a) => a,
        Err(e) => {
            store.skip(path, *stamp, if matches!(e, Error::Codec) { Skip::Codec } else { Skip::Broken })?;
            return Ok(failed(e));
        }
    };
    if a.size.0 < *min_width {
        store.skip(path, *stamp, Skip::Narrow)?;
        return Ok(Event::Skipped { path: path.clone(), why: Skip::Narrow });
    }
    store.write_thumbs(&hash, &a)?;
    let (id, new) = store.put_image(path, *folder, &hash, *stamp, &a, Timestamp::now())?;
    Ok(if new { Event::Added(id) } else { Event::Updated(id) })
}

use crate::{
    Error, Result,
    analyze::{Analysis, analyze},
    decode::{is_film, is_image},
    error::At,
    film,
    store::{Image, Skip, Stamp, Store},
};
use jiff::Timestamp;
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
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
    fn go(&self) -> bool {
        let s = self.0.1.wait_while(self.0.0.lock().unwrap(), |s| *s == State::Pause).unwrap();
        *s != State::Stop
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Event {
    Found(usize),
    Added(i64),
    Updated(i64),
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
    pub in_cloud: usize,
    pub missing: usize,
    pub offline: Vec<PathBuf>,
    pub unreadable: Vec<PathBuf>,
    pub stopped: bool,
}

pub struct Options {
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
    new: bool,
    stamp: Stamp,
}

impl Stamp {
    fn of(meta: &fs::Metadata) -> Self {
        let modified = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64);
        Stamp { bytes: meta.len(), modified }
    }
}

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
                    let left = || job.folder.is_some_and(|f| store.folders().is_ok_and(|all| all.iter().all(|x| x.id != f)));
                    match read(store, job) {
                        Ok(e) => {
                            let mut t = tally.lock().unwrap();
                            match &e {
                                Event::Added(_) => t.added += 1,
                                Event::Updated(_) => t.updated += 1,
                                Event::Moved(id) => {
                                    t.moved += 1;
                                    t.missing -= gone.contains(id) as usize;
                                }
                                Event::Skipped { .. } => t.narrow += 1,
                                Event::Failed { .. } => t.failed += 1,
                                Event::Found(_) => {}
                            }
                            drop(t);
                            on(e);
                        }
                        // The folder was removed while being read
                        Err(_) if left() => on(Event::Skipped { path: job.path.clone(), why: Skip::Removed }),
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

fn scan(store: &Store, files: &[PathBuf], sum: &mut Summary) -> Result<(Vec<Job>, Vec<i64>)> {
    let known = store.images()?;
    let by_path: HashMap<&Path, _> = known.iter().map(|i| (i.path.as_path(), i)).collect();
    let skipped: HashMap<PathBuf, (Stamp, bool)> = store.skipped()?.into_iter().map(|(p, s, r)| (p, (s, r))).collect();
    let (mut jobs, mut back, mut gone): (Vec<Job>, Vec<i64>, Vec<i64>) = Default::default();
    let (mut joined, mut queued): (Vec<(i64, i64)>, HashSet<PathBuf>) = Default::default();
    let own = Own::of(store);

    let mut consider = |path: PathBuf, folder: Option<i64>, asked: bool, sum: &mut Summary| {
        let Some(meta) = fs::metadata(&path).ok().filter(|m| m.is_file()) else { return };
        if own.has(&path) {
            return;
        }
        // The library can only store Unicode paths
        if path.to_str().is_none() {
            sum.failed += 1;
            return;
        }
        let stamp = Stamp::of(&meta);
        let old = by_path.get(path.as_path());
        if let Some(i) = old {
            if i.missing {
                back.push(i.id);
            }
            if let (None, Some(f)) = (i.folder, folder) {
                joined.push((i.id, f));
            }
            if i.bytes == stamp.bytes && i.modified == stamp.modified {
                return;
            }
        } else if let Some((s, removed)) = skipped.get(&path) {
            if !asked && (*removed || *s == stamp) {
                return;
            }
        }
        if in_cloud(&meta) {
            sum.in_cloud += 1;
        } else if queued.insert(path.clone()) {
            jobs.push(Job { path, folder, new: old.is_none(), stamp });
        }
    };

    for f in store.folders()? {
        if let Err(e) = fs::read_dir(&f.path) {
            let away = e.kind() == std::io::ErrorKind::NotFound;
            if away { &mut sum.offline } else { &mut sum.unreadable }.push(f.path.clone());
            if away == f.online {
                store.set_online(f.id, !away)?;
            }
            if away && !unplugged(&f.path) {
                gone.extend(known.iter().filter(|i| i.folder == Some(f.id) && !i.missing).map(|i| i.id));
            }
            continue;
        }
        if !f.online {
            store.set_online(f.id, true)?;
        }
        let mut blind: Vec<PathBuf> = vec![];
        for e in WalkDir::new(&f.path).into_iter().filter_entry(|e| !own.has(e.path()) && (e.depth() == 0 || wanted(e.path()))) {
            match e {
                Ok(e) if e.file_type().is_file() && is_image(e.path()) => consider(e.into_path(), Some(f.id), false, sum),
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
    for i in known.iter().filter(|i| i.folder.is_none()) {
        consider(i.path.clone(), None, false, sum);
    }
    for p in files {
        consider(p.clone(), None, true, sum);
    }
    gone.extend(known.iter().filter(|i| i.folder.is_none() && !i.missing && lost(&i.path) && i.path.parent().is_some_and(Path::exists)).map(|i| i.id));
    store.join_folders(&joined)?;
    store.set_missing(&back, false)?;
    store.set_missing(&gone, true)?;
    sum.missing = gone.len();
    Ok((jobs, gone))
}

/// The user says `from` moved to `to`, both files or both folders. Others moved along with it are recognized too.
/// Returns how things were before; hand that to `Store::place` to undo.
pub fn relink(store: &Store, from: &Path, to: &Path) -> Result<Vec<Image>> {
    let (all, folders) = (store.images()?, store.folders()?);
    let (mut old, mut new) = (from, to);
    if !to.is_dir() {
        while let (Some(a), Some(b)) = (old.parent(), new.parent())
            && old.file_name() == new.file_name()
        {
            (old, new) = (a, b);
        }
    }
    let used: HashSet<&Path> = all.iter().map(|i| i.path.as_path()).collect();
    let away = |i: &Image| i.missing || folders.iter().any(|f| Some(f.id) == i.folder && !f.online);
    let (mut was, mut now) = (vec![], vec![]);
    for i in all.iter().filter(|i| away(i)) {
        let Ok(rest) = i.path.strip_prefix(old) else { continue };
        // Joining an empty rest would add a trailing slash
        let path = if rest.as_os_str().is_empty() { new.to_path_buf() } else { new.join(rest) };
        let Some(meta) = fs::metadata(&path).ok().filter(|m| m.is_file()) else { continue };
        let stamp = Stamp::of(&meta);
        let same = || digest(&path).is_ok_and(|h| h == i.hash);
        if used.contains(path.as_path()) || (stamp.bytes, stamp.modified) != (i.bytes, i.modified) && !((i.path == from || !in_cloud(&meta)) && stamp.bytes == i.bytes && same()) {
            continue;
        }
        // Folders do not bring videos in, so they do not own them either
        let folder = folders.iter().filter(|f| !is_film(&path) && path.starts_with(&f.path)).max_by_key(|f| f.path.as_os_str().len()).map(|f| f.id);
        now.push(Image { path, folder, bytes: stamp.bytes, modified: stamp.modified, missing: false, ..i.clone() });
        was.push(i.clone());
    }
    if to.is_file() && !was.iter().any(|i| i.path == from) || was.is_empty() {
        return Err(if used.contains(to) { Error::Listed(to.into()) } else { Error::Other(to.into()) });
    }
    store.place(&now)?;
    Ok(was)
}

pub fn unplugged(folder: &Path) -> bool {
    match folder.parent() {
        None => true, // Windows' `E:\`
        // macOS mounts every external drive here, and this level stays after the drive is unplugged
        Some(p) if cfg!(target_os = "macos") && p == Path::new("/Volumes") => true,
        Some(p) => !p.is_dir(),
    }
}

/// Also when a folder has taken its name.
fn lost(p: &Path) -> bool {
    match fs::metadata(p) {
        Ok(m) => !m.is_file(),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

/// Only the case changed. On a case-insensitive disk the old name still finds it.
fn recased(old: &Path, new: &Path) -> bool {
    let low = |p: &Path| p.to_string_lossy().to_lowercase();
    low(old) == low(new) && old.canonicalize().is_ok_and(|o| new.canonicalize().is_ok_and(|n| o == n))
}

pub(crate) fn wanted(p: &Path) -> bool {
    let name = p.file_name().unwrap_or_default().to_string_lossy();
    let pack = [".photoslibrary", ".app", ".bundle", ".madesktop", ".lrdata", ".lrlibrary"];
    !name.starts_with('.') && !pack.iter().any(|x| name.to_lowercase().ends_with(x))
}

/// The library's own folder. The thumbnails and cropped wallpapers in it must not be imported.
pub(crate) struct Own([PathBuf; 2]);

impl Own {
    pub(crate) fn of(store: &Store) -> Self {
        Self::at(store.dir())
    }
    pub(crate) fn at(dir: &Path) -> Self {
        Own([dir.into(), dir.canonicalize().unwrap_or_else(|_| dir.into())])
    }
    pub(crate) fn has(&self, p: &Path) -> bool {
        let [given, real] = &self.0;
        // The folder may have been reached through a symlink, so the path looks different
        p.starts_with(given) || p.starts_with(real) || p.file_name() == real.file_name() && p.canonicalize().is_ok_and(|p| p == *real)
    }
}

/// Reading an iCloud or OneDrive file that isn't downloaded yet triggers the download, possibly several GB.
pub fn in_cloud(_meta: &fs::Metadata) -> bool {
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

fn name(h: blake3::Hash) -> String {
    h.to_hex()[..32].to_string()
}

/// Reads it piece by piece: a video can be larger than the memory.
fn digest(path: &Path) -> Result<String> {
    let mut h = blake3::Hasher::new();
    fs::File::open(path).and_then(|f| h.update_reader(f).map(|h| h.finalize())).map(name).at(path)
}

/// A picture comes with its bytes, so it is not read twice.
fn open(path: &Path) -> Result<(String, Option<Vec<u8>>)> {
    if is_film(path) {
        return Ok((digest(path)?, None));
    }
    let bytes = fs::read(path).at(path)?;
    Ok((name(blake3::hash(&bytes)), Some(bytes)))
}

fn study(store: &Store, path: &Path, hash: &str, bytes: Option<Vec<u8>>) -> Result<Analysis> {
    bytes.map_or_else(|| film::analyze(store, path, hash), |b| analyze(&b))
}

pub fn look(store: &Store, path: &Path) -> Result<(String, Analysis)> {
    let (hash, bytes) = open(path)?;
    let a = study(store, path, &hash, bytes)?;
    store.write_thumbs(&hash, &a)?;
    Ok((hash, a))
}

pub fn count(store: &Store, folder: &Path, most: usize) -> usize {
    let own = Own::of(store);
    let files = WalkDir::new(folder).into_iter().filter_entry(|e| !own.has(e.path()) && (e.depth() == 0 || wanted(e.path()))).flatten();
    files.take(most).filter(|e| e.file_type().is_file() && is_image(e.path())).count()
}

fn read(store: &Store, job: &Job) -> Result<Event> {
    let Job { path, folder, new, stamp } = job;
    let folders = store.folders()?;
    let mine = folder.map(|f| folders.iter().find(|x| x.id == f).ok_or_else(|| Error::NotFound(format!("資料夾 {f}")))).transpose()?;
    let failed = |e: Error| Event::Failed { path: path.clone(), code: e.code(), message: e.to_string() };
    let (hash, bytes) = match open(path) {
        Ok(o) => o,
        Err(e) => return Ok(failed(e)),
    };
    let twins = store.find_by_hash(&hash)?;
    if !twins.iter().any(|t| t.path == *path) {
        let here = |t: &Image| match t.folder {
            Some(f) => folders.iter().any(|x| x.id == f && x.online && x.path.exists()),
            None => t.path.parent().is_some_and(Path::exists),
        };
        for t in twins.iter().filter(|t| (t.missing || here(t)) && (lost(&t.path) || recased(&t.path, path))) {
            if store.move_image(t, path, *folder, *stamp)? {
                store.unskip(path)?;
                return Ok(Event::Moved(t.id));
            }
        }
    }
    let a = match study(store, path, &hash, bytes) {
        Ok(a) => a,
        Err(e) => {
            store.skip(path, *stamp, if matches!(e, Error::Codec) { Skip::Codec } else { Skip::Broken })?;
            return Ok(failed(e));
        }
    };
    if *new && a.size.0 < mine.map_or(0, |f| f.min_width) {
        store.skip(path, *stamp, Skip::Narrow)?;
        return Ok(Event::Skipped { path: path.clone(), why: Skip::Narrow });
    }
    store.write_thumbs(&hash, &a)?;
    let (id, new) = store.put_image(path, *folder, &hash, *stamp, &a, Timestamp::now())?;
    Ok(if new { Event::Added(id) } else { Event::Updated(id) })
}

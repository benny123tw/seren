use crate::albums::{Filled, Goal, Into};
use jiff::Timestamp;
use seren_core::{
    Error, Result,
    analyze::TIERS,
    color::Swatch,
    decode::{is_film, is_image},
    desktop::Desktop,
    display::{self, Display, Focus, Rect},
    engine::{Before, Engine, Trashed, same},
    film,
    import::{self, Control, Event, Summary},
    render,
    search::{self, Filter, Sort},
    store::{Folder, Gone, Image, Settings, Store, Taken, Target},
    trash::Bin,
};
use serde::{Deserialize, Serialize};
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

const BEAT: Duration = Duration::from_millis(120);
const MOST: usize = 50_000;
const AIR: f64 = 33.0;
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

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Tile {
    pub id: i64,
    pub name: String,
    pub hash: String,
    pub w: u32,
    pub h: u32,
    pub color: String,
    pub hue: Option<u8>,
    /// How long a video runs. None for a picture.
    pub seconds: Option<f64>,
}
impl From<&Image> for Tile {
    fn from(i: &Image) -> Self {
        Tile { id: i.id, name: i.name(), hash: i.hash.clone(), w: i.width, h: i.height, color: i.average.hex(), hue: i.average.hue_bucket(), seconds: i.seconds }
    }
}

#[derive(Debug, Serialize)]
pub struct Screen {
    pub id: String,
    pub name: String,
    pub main: bool,
    pub px: (u32, u32),
    pub place: Rect,
    /// Laid out with the real gap, for spanning. The gap in `place` is only for looks.
    pub real: Rect,
    pub image: Option<i64>,
    pub album: Option<i64>,
    pub span: bool,
    pub focus: Focus,
    pub hash: Option<String>,
    pub palette: Vec<Swatch>,
    /// The album on this screen has another picture to change to.
    pub more: bool,
}

/// Only the given fields change, so two windows changing different settings don't overwrite each other.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Change {
    pub paused: Option<bool>,
    pub battery_pause: Option<bool>,
    pub follow_spaces: Option<bool>,
    pub lock_screen: Option<bool>,
    pub check_updates: Option<bool>,
    pub gap: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct Found {
    pub all: Vec<i64>,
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

#[derive(Debug, Serialize)]
pub struct Detail {
    pub folder: String,
    pub kind: String,
    pub bytes: u64,
    pub added: i64,
    pub used: u32,
    pub focus: Focus,
    pub banned: bool,
    pub palette: Vec<Paint>,
    pub near: Vec<i64>,
}

#[derive(Debug, Serialize)]
pub struct Place {
    pub id: i64,
    pub path: String,
    pub min_width: u32,
    pub online: bool,
    pub count: usize,
}

#[derive(Debug, Serialize)]
pub struct Guess {
    pub path: PathBuf,
    pub count: usize,
}

#[derive(Default)]
pub struct Job {
    pub files: Vec<PathBuf>,
    pub asked: bool,
    pub into: Vec<Into>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Scan {
    pub asked: bool,
    pub found: usize,
    pub done: usize,
    pub fresh: Vec<Tile>,
    pub end: Option<End>,
    pub filled: Option<Filled>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum End {
    Done(Summary),
    Failed(Fail),
}

#[derive(Debug)]
pub enum Step {
    Wall(Before),
    List(i64, Vec<i64>),
    New(i64),
    Gone(Gone),
    Focus(i64, Focus),
    Both(Vec<(i64, i64)>),
    Trash(Vec<Trashed>),
    Taken(Option<Folder>, Vec<Taken>),
    Place(Option<Folder>, Vec<Image>),
    Width(i64, u32),
    Ban(i64, bool),
}

pub type Desk = Box<dyn Desktop + Send + Sync>;
pub type Can = Box<dyn Bin + Send + Sync>;
type Look = (String, Vec<Swatch>, Focus);
/// When it was changed and its size. As for the library, the same means the same content.
type Stamp = (SystemTime, u64);

pub struct Shelf {
    pub store: &'static Store,
    pub(crate) desk: Desk,
    pub(crate) bin: Can,
    /// Never lock it on the main thread: changing the wallpaper on macOS waits for the main thread, so they would deadlock.
    pub(crate) engine: Mutex<Engine<'static>>,
    pub(crate) images: RwLock<Vec<Image>>,
    /// Held from start to end when changing an album or a wallpaper, so nothing slips in between the read and the write.
    pub(crate) undo: Mutex<Vec<Step>>,
    strangers: Mutex<HashMap<PathBuf, (Option<Stamp>, Option<Look>)>>,
    ctl: Mutex<Control>,
}

pub(crate) fn hold<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shelf {
    pub fn open(dir: &Path, desk: Desk, bin: Can) -> Result<Self> {
        let store: &'static Store = Box::leak(Box::new(Store::open(dir)?));
        let me = Shelf {
            store,
            desk,
            bin,
            engine: Mutex::new(Engine::new(store)),
            images: Default::default(),
            undo: Default::default(),
            strangers: Default::default(),
            ctl: Default::default(),
        };
        me.reload()?;
        Ok(me)
    }

    pub(crate) fn reload(&self) -> Result<()> {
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

    pub fn places(&self) -> Result<Vec<Place>> {
        let n = self.store.tally()?;
        let of = |f: Folder| Place { id: f.id, path: short(&f.path), min_width: f.min_width, online: f.online, count: n.get(&f.id).copied().unwrap_or(0) };
        Ok(self.folders()?.into_iter().map(of).collect())
    }

    pub(crate) fn folder(&self, id: i64) -> Result<Folder> {
        self.folders()?.into_iter().find(|f| f.id == id).ok_or_else(|| Error::NotFound(format!("資料夾 {id}")))
    }

    /// Takes only pictures at least this wide. Returns how many were removed.
    pub fn narrow(&self, folder: i64, width: u32) -> Result<usize> {
        let mut last = hold(&self.undo);
        let was = self.folder(folder)?.min_width;
        let taken = self.store.set_min_width(folder, width)?;
        let n = taken.len();
        *last = vec![Step::Taken(None, taken), Step::Width(folder, was)];
        self.reload()?;
        Ok(n)
    }

    pub fn find(&self, filter: &Filter, sort: Sort) -> Found {
        let (images, now) = (self.images.read().unwrap(), Timestamp::now());
        let ids = |f: &Filter| search::search(&images, f, sort, now).into_iter().map(|i| i.id).collect();
        let any = Filter { text: filter.text.trim().into(), ..filter.clone() } == Filter::default();
        Found { all: ids(&Filter::default()), hit: (!any).then(|| ids(filter)) }
    }

    pub fn screens(&self) -> Result<Vec<Screen>> {
        let all = self.desk.displays()?;
        let places = display::layout(&all, AIR).into_iter().zip(display::layout(&all, self.store.settings()?.gap));
        let (walls, files): (_, Vec<_>) = {
            let e = hold(&self.engine);
            (self.store.walls()?, all.iter().map(|d| e.current(&*self.desk, &d.id)).collect())
        };
        let fit: HashSet<i64> = self.images.read().unwrap().iter().filter(|i| !i.hidden).map(|i| i.id).collect();
        let more = |a, now| Ok::<_, Error>(self.store.album_images(a)?.into_iter().any(|i| Some(i) != now && fit.contains(&i)));
        all.into_iter()
            .zip(places)
            .zip(files)
            .map(|((d, (place, real)), file)| {
                let hung = walls.iter().find(|w| w.display == d.id && Some(&w.file) == file.as_ref()).map(|w| w.image);
                let target = walls.iter().find(|w| w.display == d.id).map(|w| w.target);
                let album = if let Some(Target::Album(a)) = target { Some(a) } else { None };
                let span = hung.is_some() && matches!(target, Some(Target::Span(_)));
                let mine = file.as_ref().and_then(|f| self.shown(f, hung));
                let (image, look) = match mine {
                    Some((id, look)) => (Some(id), Some(look)),
                    None => (None, file.and_then(|f| self.stranger(&f))),
                };
                let (hash, palette, focus) = look.map_or((None, vec![], Focus::default()), |(h, p, f)| (Some(h), p, f));
                let Display { id, name, main, px, .. } = d;
                let more = album.map_or(Ok(false), |a| more(a, image))?;
                Ok(Screen { id, name, main, px, place, real, image, album, span, focus, hash, palette, more })
            })
            .collect()
    }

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
        let stamp = stamp(file);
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

    /// Returns whether anything changed. Hanging the same again does not, so the undo from before stays.
    pub fn hang(&self, display: &str, image: i64) -> Result<bool> {
        let mut last = hold(&self.undo);
        let before = hold(&self.engine).hang(&*self.desk, display, image, Timestamp::now())?;
        let changed = self.changed(&before)?;
        if changed {
            *last = vec![Step::Wall(before)];
        }
        self.take_in(&[image])?;
        Ok(changed)
    }

    /// Whether an undo would bring back anything else than what is up now.
    fn changed(&self, before: &Before) -> Result<bool> {
        let was = before.wall.as_ref().filter(|w| before.file.as_ref().is_some_and(|f| same(f, &w.file)));
        let (Some(was), Some(now)) = (was, self.store.wall(&before.display)?) else { return Ok(true) };
        let i = self.store.image(now.image)?;
        // Trashing a picture leaves a copy on the desktop, named after its content
        let whole = |f: &Path| same(f, &i.path) || f.starts_with(self.store.dir()) && f.file_stem().is_some_and(|s| s == i.hash.as_str());
        // A file that is gone comes back as the library has the picture now
        let alike = same(&was.file, &now.file) || !was.file.exists() || whole(&was.file) && whole(&now.file);
        Ok(was.target != now.target || !alike)
    }

    pub fn hang_all(&self, image: i64, span: Option<Focus>) -> Result<bool> {
        let mut last = hold(&self.undo);
        let (e, now) = (hold(&self.engine), Timestamp::now());
        let was = self.store.image(image)?.focus;
        let (moved, done) = match span {
            Some(at) => {
                self.store.set_focus(image, at)?;
                (Some(Step::Focus(image, was)), e.hang_span(&*self.desk, image, now))
            }
            None => (None, e.hang_all(&*self.desk, image, now)),
        };
        if moved.is_some() && done.is_err() {
            self.store.set_focus(image, was)?;
        }
        self.take_in(&[image])?;
        let done = done?;
        let changed = span.is_some_and(|at| at != was) || done.iter().map(|b| self.changed(b)).collect::<Result<Vec<_>>>()?.contains(&true);
        if changed {
            *last = moved.into_iter().chain(done.into_iter().map(Step::Wall)).collect();
        }
        Ok(changed)
    }

    pub fn settings(&self) -> Result<Settings> {
        self.store.settings()
    }

    pub fn configure(&self, c: Change) -> Result<()> {
        let mut e = hold(&self.engine);
        let was = e.settings;
        let s = Settings {
            paused: c.paused.unwrap_or(was.paused),
            battery_pause: c.battery_pause.unwrap_or(was.battery_pause),
            follow_spaces: c.follow_spaces.unwrap_or(was.follow_spaces),
            lock_screen: c.lock_screen.unwrap_or(was.lock_screen),
            check_updates: c.check_updates.unwrap_or(was.check_updates),
            gap: c.gap.unwrap_or(was.gap),
        };
        let moved = was.gap != s.gap;
        e.configure(s)?;
        let mut spans: Vec<i64> = self.store.walls()?.iter().filter_map(|w| if let Target::Span(i) = w.target { Some(i) } else { None }).collect();
        spans.dedup();
        spans.into_iter().filter(|_| moved).try_for_each(|i| e.refit(&*self.desk, i, Timestamp::now()))
    }

    pub fn undo(&self) -> Result<bool> {
        self.revert(&mut hold(&self.undo))
    }

    pub(crate) fn revert(&self, last: &mut Vec<Step>) -> Result<bool> {
        let (any, mut lost) = (!last.is_empty(), None);
        while let Some(s) = last.last_mut() {
            let done = match s {
                Step::Wall(b) => hold(&self.engine).undo(&*self.desk, b),
                Step::List(a, images) => self.store.set_album_images(*a, images),
                Step::New(a) => self.store.delete_album(*a).map(drop),
                Step::Gone(g) => self.store.put_album(g),
                Step::Focus(i, at) => self.focus(*i, *at),
                Step::Both(pairs) => self.store.ask_again(pairs),
                Step::Ban(i, was) => self.store.set_hidden(*i, *was).and_then(|_| self.take_in(&[*i])).map(drop),
                Step::Width(f, was) => self.store.set_min_width(*f, *was).and_then(|_| self.reload()),
                Step::Trash(all) => self.fetch(all, &mut lost),
                Step::Taken(f, taken) => f.as_ref().map_or(Ok(()), |f| self.store.put_folder(f)).and_then(|_| self.store.put_back(taken)).and_then(|_| self.reload()),
                Step::Place(f, was) => {
                    let back = |f: &Folder| self.store.move_folder(f.id, &f.path).and_then(|_| self.store.set_online(f.id, f.online));
                    f.as_ref().map_or(Ok(()), back).and_then(|_| self.store.place(was)).and_then(|_| self.reload())
                }
            };
            match done {
                Ok(()) => {}
                // Trying again would not help; undo the rest anyway
                Err(e @ Error::Original) => lost = Some(e),
                Err(e) => return Err(e),
            }
            last.pop();
        }
        lost.map_or(Ok(any), Err)
    }

    /// What is no longer in the trash is given up; anything else that can't be fetched is kept to try again.
    fn fetch(&self, all: &mut Vec<Trashed>, lost: &mut Option<Error>) -> Result<()> {
        let bad = hold(&self.engine).untrash(&*self.bin, all);
        self.reload()?;
        let (gone, stuck): (Vec<_>, Vec<_>) = bad.into_iter().partition(|(_, e)| matches!(e, Error::Missing(_)));
        *lost = gone.into_iter().next().map(|g| g.1).or(lost.take());
        all.retain(|t| stuck.iter().any(|s| s.0 == t.taken.image.id));
        stuck.into_iter().next().map_or(Ok(()), |s| Err(s.1))
    }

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
            banned: i.hidden,
            palette: i.palette.iter().map(|s| Paint { color: s.color.hex(), hue: s.color.hue_bucket() }).collect(),
            near,
        })
    }

    pub fn focus(&self, image: i64, at: Focus) -> Result<()> {
        self.store.set_focus(image, at)?;
        self.take_in(&[image])?;
        hold(&self.engine).refit(&*self.desk, image, Timestamp::now())
    }

    pub fn path(&self, image: i64) -> Result<PathBuf> {
        let p = self.with(image, |i| i.path.clone())?;
        if p.exists() { Ok(p) } else { Err(Error::Missing(p)) }
    }

    /// Every pixel of a picture, or of a video's first frame.
    pub fn pixels(&self, image: i64) -> Result<(u32, u32, Vec<u8>)> {
        let (path, hash) = (self.path(image)?, self.with(image, |i| i.hash.clone())?);
        render::pixels(&film::source(self.store, &path, &hash)?)
    }

    pub fn display(&self, id: &str) -> Result<Display> {
        self.desk.displays()?.into_iter().find(|d| d.id == id).ok_or_else(|| Error::NotFound(format!("螢幕 {id}")))
    }

    pub fn palette(&self, image: i64) -> Result<Vec<Swatch>> {
        self.with(image, |i| i.palette.clone())
    }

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

    /// Returns whether anything changed, like `hang`.
    pub fn try_keep(&self, image: i64) -> Result<bool> {
        let mut last = hold(&self.undo);
        let before = hold(&self.engine).try_keep(&*self.desk, image, Timestamp::now())?;
        let changed = self.changed(&before)?;
        if changed {
            *last = vec![Step::Wall(before)];
        }
        self.take_in(&[image])?;
        Ok(changed)
    }

    /// The app is quitting; called on the main thread. A busy engine is skipped: it is waiting for the main thread, so waiting would deadlock. The next launch catches up.
    pub fn leave(&self) {
        if let Ok(mut e) = self.engine.try_lock() {
            let _ = e.try_back(&*self.desk);
        }
    }

    pub fn recover(&self) -> Result<()> {
        hold(&self.engine).try_recover(&*self.desk)
    }

    fn wallpapers(&self) -> Vec<PathBuf> {
        let on = |d: Display| self.desk.current(&d.id);
        let mut all: Vec<_> = self.desk.displays().unwrap_or_default().into_iter().filter_map(on).collect();
        all.retain(|f| is_image(f) && !f.starts_with(self.store.dir()));
        all.sort();
        all.dedup();
        all
    }

    pub fn first(&self) -> Result<Job> {
        let new = self.store.folders()?.is_empty() && self.store.images()?.is_empty();
        Ok(Job { files: if new { self.wallpapers() } else { vec![] }, ..Default::default() })
    }

    pub fn guess(&self) -> Result<Vec<Guess>> {
        let have: Vec<_> = self.store.folders()?.into_iter().map(|f| f.path).collect();
        let home = std::env::home_dir().unwrap_or_default();
        let mut dirs: Vec<PathBuf> = self.wallpapers().iter().filter_map(|f| f.parent()).map(Path::to_path_buf).collect();
        dirs.dedup();
        dirs.retain(|d| {
            let system = ["/System", "/Library", "C:\\Windows"].iter().any(|s| d.starts_with(s)) || d.starts_with(home.join("Library"));
            !system && *d != home && d.parent().is_some() && !have.iter().any(|h| d.starts_with(h))
        });
        Ok(dirs.into_iter().map(|path| Guess { count: import::count(self.store, &path, MOST), path }).filter(|g| g.count > 1).collect())
    }

    pub fn add(&self, paths: &[PathBuf], goal: Option<Goal>) -> Result<Option<Job>> {
        let (mut files, mut all) = (vec![], vec![]);
        for p in paths.iter().map(|p| p.canonicalize().map(plain).unwrap_or_else(|_| p.clone())) {
            if p.is_dir() {
                self.store.add_folder(&p, 0)?;
                all.push(p);
            } else if is_image(&p) || is_film(&p) {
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

    pub(crate) fn take_in(&self, ids: &[i64]) -> Result<Vec<Tile>> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let mut set = HashSet::new();
        let new: Vec<Image> = ids.iter().filter(|id| set.insert(**id)).map(|&id| self.store.image(id)).collect::<Result<_>>()?;
        let tiles = new.iter().map(Tile::from).collect();
        let mut all = self.images.write().unwrap();
        all.retain(|i| !set.contains(&i.id));
        all.extend(new);
        Ok(tiles)
    }

    pub fn thumb(&self, url: &str) -> Option<Vec<u8>> {
        let (hash, tier) = url.trim_start_matches('/').split_once('/')?;
        let tier = tier.parse().ok()?;
        if hash.len() != 32 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        if LARGE.contains(&tier) {
            return self.originals(hash).iter().find_map(|p| film::source(self.store, p, hash).and_then(|p| render::large(&p, tier)).ok());
        }
        let file = TIERS.contains(&tier).then(|| self.store.thumb(hash, tier))?;
        if let Ok(b) = fs::read(&file) {
            return Some(b);
        }
        // Something cleaned the thumbnails away. One at a time, or a whole wall of originals is decoded at once
        static ONE: Mutex<()> = Mutex::new(());
        let _one = hold(&ONE);
        if !file.exists() {
            // Scrolling past a picture must not download it
            self.originals(hash).iter().filter(|p| at_hand(p)).find(|p| import::look(self.store, p).is_ok() && file.exists())?;
        }
        fs::read(&file).ok()
    }

    /// Every file with this content, those that need no download first.
    fn originals(&self, hash: &str) -> Vec<PathBuf> {
        let mut all: Vec<PathBuf> = self.images.read().unwrap().iter().filter(|i| i.hash == hash).map(|i| i.path.clone()).collect();
        let seen: Vec<_> = hold(&self.strangers).iter().filter(|(_, (_, look))| look.as_ref().is_some_and(|l| l.0 == hash)).map(|(p, s)| (p.clone(), s.0)).collect();
        // Those are not watched, so one may be another picture by now
        all.extend(seen.into_iter().filter(|(p, was)| stamp(p) == *was).map(|s| s.0));
        all.sort_by_cached_key(|p| !at_hand(p));
        all
    }
}

fn stamp(p: &Path) -> Option<Stamp> {
    fs::metadata(p).and_then(|m| Ok((m.modified()?, m.len()))).ok()
}

fn at_hand(p: &Path) -> bool {
    fs::metadata(p).is_ok_and(|m| !import::in_cloud(&m))
}

pub(crate) fn short(p: &Path) -> String {
    match std::env::home_dir().and_then(|h| p.strip_prefix(h).ok().map(Path::to_path_buf)) {
        Some(rest) if cfg!(not(windows)) => Path::new("~").join(rest).display().to_string(),
        _ => p.display().to_string(),
    }
}

/// Resolving links on Windows adds `\\?\`, and a stored path with it would not match paths from elsewhere.
pub(crate) fn plain(p: PathBuf) -> PathBuf {
    match p.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(s) => s.strip_prefix(r"UNC\").map_or_else(|| s.into(), |share| format!(r"\\{share}").into()),
        None => p,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tidy::Pile;
    use image::{Rgb, RgbImage};
    use seren_core::{color::Tone, search::Hue};
    use std::sync::Arc;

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
            Ok(vec![d("left", 0.0), d("right", 1920.0)])
        }
        fn current(&self, d: &str) -> Option<PathBuf> {
            self.0.lock().unwrap().get(d).cloned()
        }
        fn set(&self, d: &str, f: &Path) -> Result<()> {
            self.0.lock().unwrap().insert(d.into(), f.into());
            Ok(())
        }
    }

    pub(crate) struct Crate(pub PathBuf);
    impl Bin for Crate {
        fn put(&self, f: &Path) -> Result<PathBuf> {
            if !f.exists() {
                return Err(Error::Missing(f.into()));
            }
            let to = self.0.join(f.file_name().unwrap());
            fs::rename(f, &to).map_err(|e| Error::Trash(e.to_string()))?;
            Ok(to)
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
        // Like the paths the app stores and the desktop reports: no `\\?\` on Windows
        // The folder name is Chinese with a space so that every test runs on a non-English path
        let root = plain(tmp.path().canonicalize().unwrap()).join("圖 片");
        fs::create_dir_all(root.join("pics")).unwrap();
        let desk = Fake::default();
        fs::create_dir_all(root.join("trash")).unwrap();
        let shelf = Shelf::open(&root.join("library"), Box::new(desk.clone()), Box::new(Crate(root.join("trash")))).unwrap();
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
            self.shelf.tiles().iter().find(|t| t.name == name).unwrap_or_else(|| panic!("no {name}")).id
        }
    }

    #[test]
    fn adding_a_folder_reports_every_picture_exactly_once() {
        let b = bench();
        for n in 0..40 {
            b.save(&format!("pics/{n}.jpg"), [n as u8 * 6, 80, 120]);
        }
        fs::write(b.root.join("pics/broken.jpg"), "not a picture").unwrap();
        let job = b.shelf.add(&[b.root.join("pics")], None).unwrap().unwrap();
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
    fn a_folder_can_be_told_to_take_wide_pictures_only() {
        let b = bench();
        let dir = b.root.join("downloads");
        for (n, w) in [("narrow", 300), ("wide", 900)] {
            fs::create_dir_all(&dir).unwrap();
            RgbImage::from_pixel(w, 200, Rgb([w as u8, 80, 90])).save(dir.join(format!("{n}.png"))).unwrap();
        }
        b.scan(b.shelf.add(&[dir], None).unwrap().unwrap());
        let look = || b.shelf.places().unwrap().into_iter().map(|p| (p.min_width, p.count)).collect::<Vec<_>>();
        let (id, narrow) = (b.shelf.places().unwrap()[0].id, b.id("narrow.png"));
        assert_eq!(look(), [(0, 2)]);
        assert_eq!(b.shelf.narrow(id, 600).unwrap(), 1);
        b.scan(Job::default());
        assert_eq!((look(), b.shelf.tiles().len()), (vec![(600, 1)], 1));
        assert!(b.shelf.undo().unwrap());
        b.scan(Job::default());
        assert_eq!((look(), b.id("narrow.png")), (vec![(0, 2)], narrow));

        b.shelf.narrow(id, 600).unwrap();
        assert_eq!(b.shelf.narrow(id, 0).unwrap(), 0);
        b.scan(Job::default());
        assert_eq!(look(), [(0, 2)]);
        assert!(b.shelf.undo().unwrap());
        assert_eq!(look(), [(600, 1)], "after the undo, what had just been added back is removed again");
        assert_eq!(b.shelf.narrow(99, 0).unwrap_err().code(), "not-found");
    }

    #[test]
    fn removing_a_folder_and_undoing_brings_everything_back() {
        let b = bench();
        let dir = b.root.join("downloads");
        fs::create_dir_all(&dir).unwrap();
        for n in 1..4 {
            RgbImage::from_pixel(300, 200, Rgb([n * 60, 80, 90])).save(dir.join(format!("{n}.png"))).unwrap();
        }
        b.scan(b.shelf.add(&[dir], None).unwrap().unwrap());
        let (was, id) = (b.shelf.tiles(), b.shelf.places().unwrap()[0].id);
        b.shelf.hang("left", b.id("2.png")).unwrap();
        assert_eq!(b.shelf.forget(crate::tidy::What::Folder(id)).unwrap(), 3);
        b.scan(Job::default());
        assert!(b.shelf.places().unwrap().is_empty() && b.shelf.tiles().is_empty());
        assert!(b.shelf.screens().unwrap()[0].hash.is_some(), "what is on screen can still be seen");
        assert!(b.shelf.undo().unwrap());
        b.scan(Job::default());
        assert_eq!((b.shelf.tiles(), b.shelf.places().unwrap()[0].count), (was, 3));
    }

    #[test]
    fn deleted_files_leave_the_wall() {
        let b = bench();
        let (a, _) = (b.save("pics/a.jpg", [200, 30, 30]), b.save("pics/b.jpg", [30, 30, 200]));
        let job = b.shelf.add(&[b.root.join("pics")], None).unwrap().unwrap();
        b.scan(job);
        fs::remove_file(a).unwrap();
        b.scan(Job::default());
        assert_eq!(b.shelf.tiles().iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["b.jpg"]);
        assert_eq!(b.shelf.find(&Filter::default(), Sort::Light).all.len(), 1);
    }

    #[test]
    fn finding_keeps_the_whole_library_for_the_strip() {
        let b = bench();
        // One name is Chinese on purpose: searching must work for non-English file names
        for (n, c) in [("dark.jpg", [10, 10, 12]), ("藍.jpg", [30, 60, 200]), ("light.jpg", [240, 240, 235])] {
            b.save(&format!("pics/{n}"), c);
        }
        let job = b.shelf.add(&[b.root.join("pics")], None).unwrap().unwrap();
        b.scan(job);
        let all = [b.id("dark.jpg"), b.id("藍.jpg"), b.id("light.jpg")];
        let find = |f: Filter| b.shelf.find(&f, Sort::Light);
        assert_eq!((find(Filter::default()).all, find(Filter::default()).hit), (all.to_vec(), None));
        assert_eq!(find(Filter { text: "  ".into(), ..Default::default() }).hit, None);
        let gray = find(Filter { hue: Some(Hue::Gray), ..Default::default() });
        assert_eq!((gray.all, gray.hit), (all.to_vec(), Some(vec![all[0], all[2]])));
        assert_eq!(find(Filter { hue: Some(Hue::Gray), tone: Some(Tone::Mid), ..Default::default() }).hit, Some(vec![]));
        let f: Filter = serde_json::from_str(r#"{"hue":{"step":9},"tone":null,"suits":[192,108],"unused":true,"fresh":true,"text":"藍"}"#).unwrap();
        assert_eq!(find(f).hit, Some(vec![all[1]]));
    }

    #[test]
    fn hanging_shows_on_the_screen_and_can_be_undone() {
        let b = bench();
        let was = b.save("elsewhere/original.jpg", [90, 90, 30]);
        b.desk.set("left", &was).unwrap();
        b.save("pics/a.jpg", [200, 30, 30]);
        let job = b.shelf.add(&[b.root.join("pics")], None).unwrap().unwrap();
        b.scan(job);
        let s = b.shelf.screens().unwrap();
        assert_eq!((s[0].image, s[0].hash.is_some(), s[0].palette.is_empty()), (None, true, false));
        assert!(b.shelf.thumb(&format!("/{}/128", s[0].hash.as_ref().unwrap())).is_some());
        assert_eq!((s[1].image, s[1].hash.is_none()), (None, true));
        assert_eq!(b.shelf.tiles().len(), 1);

        let a = b.id("a.jpg");
        assert!(!b.shelf.undo().unwrap());
        b.shelf.hang("left", a).unwrap();
        assert_eq!(b.shelf.screens().unwrap()[0].image, Some(a));
        assert_eq!(b.shelf.find(&Filter { unused: true, ..Default::default() }, Sort::Light).hit, Some(vec![]));
        assert!(b.shelf.undo().unwrap());
        assert_eq!(b.desk.current("left"), Some(was));
        assert!(!b.shelf.undo().unwrap());
        b.shelf.hang("left", a).unwrap();
        fs::remove_file(b.root.join("pics/a.jpg")).unwrap();
        assert_eq!(b.shelf.hang("right", a).unwrap_err().code(), "missing");
        assert!(b.shelf.undo().unwrap());
    }

    #[test]
    fn hanging_the_same_again_leaves_the_earlier_undo_alone() {
        let b = bench();
        for (n, c) in [("a", [200, 30, 30]), ("b", [30, 200, 30])] {
            b.save(&format!("pics/{n}.jpg"), c);
        }
        b.scan(b.shelf.add(&[b.root.join("pics")], None).unwrap().unwrap());
        let (x, y) = (b.id("a.jpg"), b.id("b.jpg"));
        let on = || b.shelf.screens().unwrap().iter().map(|s| (s.image, s.span)).collect::<Vec<_>>();
        b.shelf.hang_all(x, None).unwrap();
        let was = on();

        b.shelf.hang("left", y).unwrap();
        b.shelf.hang("left", y).unwrap();
        b.shelf.undo().unwrap();
        assert_eq!(on(), was);

        for span in [None, Some(Focus { x: 0.5, y: 0.0 })] {
            b.shelf.hang_all(y, span).unwrap();
            b.shelf.hang_all(y, span).unwrap();
            b.shelf.undo().unwrap();
            assert_eq!(on(), was);
        }
    }

    #[test]
    fn hanging_the_same_picture_another_way_can_be_undone() {
        let b = bench();
        b.save("pics/a.jpg", [200, 30, 30]);
        b.scan(b.shelf.add(&[b.root.join("pics")], None).unwrap().unwrap());
        let a = b.id("a.jpg");
        let own = b.root.join("pics/a.jpg");
        b.desk.set("left", &own).unwrap();
        b.shelf.hang("left", a).unwrap();
        assert!(b.shelf.undo().unwrap(), "it was the user's own wallpaper before, not one hung here");

        b.shelf.hang_all(a, Some(Focus { x: 0.5, y: 0.0 })).unwrap();
        b.shelf.hang_all(a, Some(Focus { x: 0.5, y: 1.0 })).unwrap();
        b.shelf.undo().unwrap();
        assert_eq!(b.shelf.detail(a).unwrap().focus, Focus { x: 0.5, y: 0.0 });
        b.shelf.hang("left", a).unwrap();
        b.shelf.undo().unwrap();
        assert!(b.shelf.screens().unwrap()[0].span);
    }

    #[test]
    fn hanging_the_same_again_is_noticed_when_its_file_goes_by_another_path() {
        let b = bench();
        for (n, c) in [("a", [200, 30, 30]), ("b", [30, 200, 30])] {
            b.save(&format!("pics/{n}.jpg"), c);
        }
        b.scan(b.shelf.add(&[b.root.join("pics")], None).unwrap().unwrap());
        let (x, y) = (b.id("a.jpg"), b.id("b.jpg"));
        b.shelf.hang("left", y).unwrap();
        b.shelf.hang("left", x).unwrap();

        // Trashing and undoing leaves the library's own copy on the desktop
        b.shelf.toss(&[Pile { keep: vec![], out: vec![x] }]).unwrap();
        b.shelf.undo().unwrap();
        assert!(!b.shelf.hang("left", x).unwrap());

        // That copy keeps its name when the picture gets another
        b.shelf.toss(&[Pile { keep: vec![], out: vec![x] }]).unwrap();
        b.shelf.undo().unwrap();
        fs::rename(b.root.join("pics/a.jpg"), b.root.join("pics/a.jpeg")).unwrap();
        b.scan(Job::default());
        assert!(!b.shelf.hang("left", x).unwrap());
        fs::rename(b.root.join("pics/a.jpeg"), b.root.join("pics/a.jpg")).unwrap();
        b.scan(Job::default());
        assert!(!b.shelf.hang("left", x).unwrap());

        // macOS spells composed characters another way than the library does
        std::thread::sleep(Duration::from_millis(2100));
        b.desk.set("left", &b.root.join("pics/../pics/a.jpg")).unwrap();
        assert!(!b.shelf.hang("left", x).unwrap());

        std::thread::sleep(Duration::from_millis(2100));
        let other = b.save("elsewhere/other.jpg", [90, 90, 30]);
        b.desk.set("left", &other).unwrap();
        assert!(b.shelf.hang("left", x).unwrap(), "the user hung their own in between");
        b.shelf.undo().unwrap();
        assert_eq!(b.desk.current("left"), Some(other));
    }

    #[test]
    fn hanging_a_picture_whose_file_was_replaced_can_be_undone() {
        let b = bench();
        let draw = |c| RgbImage::from_pixel(400, 108, Rgb(c)).save(b.root.join("pics/a.png")).unwrap();
        draw([200, 30, 30]);
        b.scan(b.shelf.add(&[b.root.join("pics")], None).unwrap().unwrap());
        let (a, now) = (b.id("a.png"), || b.desk.current("left").unwrap());
        // Off-centre, so what goes up is a crop of its own
        b.shelf.focus(a, Focus { x: 0.0, y: 0.5 }).unwrap();
        b.shelf.hang("left", a).unwrap();
        let was = now();
        draw([30, 200, 30]);
        fs::File::options().write(true).open(b.root.join("pics/a.png")).unwrap().set_modified(SystemTime::now() + Duration::from_secs(5)).unwrap();
        b.scan(Job::default());
        assert!(b.shelf.hang("left", a).unwrap());
        assert_ne!(now(), was);
        assert!(b.shelf.undo().unwrap());
        assert_eq!(now(), was);
    }

    #[test]
    fn hanging_the_same_again_is_noticed_after_its_file_moved() {
        let b = bench();
        b.save("pics/a.jpg", [200, 30, 30]);
        b.scan(b.shelf.add(&[b.root.join("pics")], None).unwrap().unwrap());
        let a = b.id("a.jpg");
        b.shelf.hang("left", a).unwrap();
        fs::rename(b.root.join("pics/a.jpg"), b.root.join("pics/moved.jpg")).unwrap();
        b.scan(Job::default());
        assert_eq!(b.id("moved.jpg"), a);
        assert!(!b.shelf.hang("left", a).unwrap());
    }

    #[test]
    fn a_resolved_windows_path_reads_like_the_ones_from_elsewhere() {
        let read = |p: &str| plain(p.into());
        assert_eq!(read(r"\\?\C:\pics\a.jpg"), Path::new(r"C:\pics\a.jpg"));
        assert_eq!(read(r"\\?\UNC\nas\share\a.jpg"), Path::new(r"\\nas\share\a.jpg"));
        assert_eq!(read(r"\\nas\share\a.jpg"), Path::new(r"\\nas\share\a.jpg"));
        assert_eq!(read("/pics/a.jpg"), Path::new("/pics/a.jpg"));
    }

    #[test]
    fn the_first_run_takes_in_the_desktop_and_guesses_the_folder() {
        let b = bench();
        let now = b.save("wallpapers/now.jpg", [30, 120, 90]);
        b.save("wallpapers/summer/sea.jpg", [30, 60, 200]);
        b.desk.set("left", &now).unwrap();
        b.desk.set("right", &now).unwrap();
        let job = b.shelf.first().unwrap();
        assert_eq!((&job.files, job.asked), (&vec![now.clone()], false));
        b.scan(job);
        assert_eq!(b.shelf.screens().unwrap()[1].image, Some(b.id("now.jpg")));
        let g = b.shelf.guess().unwrap();
        assert_eq!((g.len(), g[0].count, g[0].path.as_path()), (1, 2, now.parent().unwrap()));
        assert!(b.shelf.first().unwrap().files.is_empty());
        b.shelf.add(&[g[0].path.clone()], None).unwrap().unwrap();
        assert!(b.shelf.guess().unwrap().is_empty());
    }

    #[test]
    fn only_pictures_and_folders_can_be_added() {
        let b = bench();
        let txt = b.root.join("notes.txt");
        fs::write(&txt, "x").unwrap();
        assert!(b.shelf.add(&[txt.clone(), b.root.join("no-such-thing")], None).unwrap().is_none());
        let pic = b.save("single.jpg", [1, 2, 3]);
        assert_eq!(b.shelf.add(&[txt, pic.clone()], None).unwrap().unwrap().files, [pic]);
        assert!(b.shelf.folders().unwrap().is_empty());
    }

    #[test]
    fn a_lost_thumbnail_is_made_again() {
        let b = bench();
        b.save("pics/a.jpg", [200, 30, 30]);
        b.scan(b.shelf.add(&[b.root.join("pics")], None).unwrap().unwrap());
        let url = format!("/{}/320", b.shelf.tiles()[0].hash);
        let was = b.shelf.thumb(&url).unwrap();
        fs::remove_dir_all(b.root.join("library/thumbs")).unwrap();
        assert!(b.shelf.thumb(&url) == Some(was));
        fs::remove_dir_all(b.root.join("library/thumbs")).unwrap();
        fs::remove_file(b.root.join("pics/a.jpg")).unwrap();
        assert!(b.shelf.thumb(&url).is_none());

        // The desktop page also shows wallpapers that are not in the library
        b.desk.set("left", &b.save("elsewhere/own.jpg", [30, 200, 30])).unwrap();
        let url = format!("/{}/320", b.shelf.screens().unwrap()[0].hash.as_ref().unwrap());
        let was = b.shelf.thumb(&url).unwrap();
        fs::remove_dir_all(b.root.join("library/thumbs")).unwrap();
        assert!(b.shelf.thumb(&url) == Some(was));

        // Once its file is another picture, that one must not be shown in its place
        let large = url.replace("/320", "/1080");
        assert!(b.shelf.thumb(&large).is_some());
        let own = b.root.join("elsewhere/own.jpg");
        let was = fs::metadata(&own).unwrap().modified().unwrap();
        // Files out of one archive can share a time
        for (side, time) in [(192, was + Duration::from_secs(5)), (64, was)] {
            RgbImage::from_pixel(side, 108, Rgb([30, 30, 200])).save(&own).unwrap();
            fs::File::options().write(true).open(&own).unwrap().set_modified(time).unwrap();
            assert!(b.shelf.thumb(&large).is_none());
        }
    }

    #[test]
    fn a_lost_thumbnail_comes_from_whichever_copy_is_in_reach() {
        let b = bench();
        let (one, two) = (b.save("pics/one.jpg", [200, 30, 30]), b.root.join("pics/two.jpg"));
        fs::copy(&one, &two).unwrap();
        b.scan(b.shelf.add(&[b.root.join("pics")], None).unwrap().unwrap());
        assert_eq!(b.shelf.tiles().len(), 2);
        let hash = b.shelf.tiles()[0].hash.clone();
        for away in [&one, &two] {
            let aside = b.root.join("aside.jpg");
            fs::rename(away, &aside).unwrap();
            fs::remove_dir_all(b.root.join("library/thumbs")).unwrap();
            assert!(b.shelf.thumb(&format!("/{hash}/320")).is_some());
            assert!(b.shelf.thumb(&format!("/{hash}/1080")).is_some());
            fs::rename(&aside, away).unwrap();
        }
    }

    #[test]
    fn thumbnail_urls_cannot_reach_other_files() {
        let b = bench();
        b.save("pics/a.jpg", [200, 30, 30]);
        let job = b.shelf.add(&[b.root.join("pics")], None).unwrap().unwrap();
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
        let p = b.save("pics/summer/red.jpg", [200, 40, 40]);
        for (n, c) in [("pink.jpg", [210, 60, 60]), ("blue.jpg", [30, 60, 200])] {
            b.save(&format!("pics/{n}"), c);
        }
        let job = b.shelf.add(&[b.root.join("pics")], None).unwrap().unwrap();
        b.scan(job);
        let id = b.id("red.jpg");
        let d = b.shelf.detail(id).unwrap();
        assert_eq!((d.kind.as_str(), d.bytes, d.used), ("JPG", fs::metadata(&p).unwrap().len(), 0));
        assert!(d.folder.ends_with("summer") && !d.palette.is_empty());
        assert_eq!(d.near, [b.id("pink.jpg"), b.id("blue.jpg")]);
        assert_eq!(b.shelf.path(id).unwrap(), p);

        let left = Focus { x: 0.1, y: 0.5 };
        b.shelf.focus(id, left).unwrap();
        assert_eq!(b.shelf.detail(id).unwrap().focus, left);
        b.shelf.hang("left", id).unwrap();
        assert_eq!(b.shelf.screens().unwrap()[0].focus, left);
        assert_eq!(b.shelf.detail(id).unwrap().used, 1);

        let url = format!("/{}/1080", b.shelf.some(&[id])[0].hash);
        assert!(b.shelf.thumb(&url).is_some());
        fs::remove_file(&p).unwrap();
        assert!(b.shelf.thumb(&url).is_none());
        assert_eq!(b.shelf.path(id).unwrap_err().code(), "missing");
        assert!(b.shelf.detail(-1).is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_video_dragged_in_is_shown_hung_and_copied_through_its_first_frame() {
        let b = bench();
        let (film, other) = (b.root.join("pics/clip.mp4"), b.root.join("pics/family.mov"));
        for p in [&film, &other] {
            fs::write(p, include_bytes!("../../../core/tests/films/red-blue.mp4")).unwrap();
        }
        let picture = b.save("pics/a.jpg", [30, 60, 200]);
        b.desk.set("left", &picture).unwrap();
        // A folder brings only its pictures in
        b.scan(b.shelf.add(&[b.root.join("pics")], None).unwrap().unwrap());
        assert_eq!(b.shelf.tiles().iter().map(|t| (t.name.as_str(), t.seconds)).collect::<Vec<_>>(), [("a.jpg", None)]);
        let filled = b.scan(b.shelf.add(std::slice::from_ref(&film), Some(Goal::New)).unwrap().unwrap()).pop().unwrap().filled.unwrap();
        assert_eq!((filled.count, b.shelf.tiles().len()), (1, 2));

        let id = b.id("clip.mp4");
        let tile = b.shelf.some(&[id]).remove(0);
        assert!(tile.seconds.is_some_and(|s| (s - 1.2).abs() < 0.05), "{tile:?}");
        assert_eq!(b.shelf.detail(id).unwrap().kind, "MP4");
        for tier in [320, 1080] {
            assert!(b.shelf.thumb(&format!("/{}/{tier}", tile.hash)).is_some(), "{tier}");
        }
        let (w, h, px) = b.shelf.pixels(id).unwrap();
        assert!((w, h) == (64, 36) && px[0] > 200 && px[2] < 40, "{w}x{h} {:?}", &px[..4]);

        assert!(b.shelf.hang("left", id).unwrap());
        assert!(!b.shelf.hang("left", id).unwrap(), "the same again is nothing to undo");
        let s = b.shelf.screens().unwrap();
        assert_eq!((s[0].image, s[0].hash.as_ref()), (Some(id), Some(&tile.hash)));
        b.shelf.undo().unwrap();
        assert_eq!(b.desk.current("left"), Some(picture));

        // Without its thumbnails and its still, everything comes from the video again
        for d in ["thumbs", "stills"] {
            fs::remove_dir_all(b.root.join("library").join(d)).unwrap();
        }
        assert!(b.shelf.thumb(&format!("/{}/1080", tile.hash)).is_some());
        assert!(b.shelf.thumb(&format!("/{}/320", tile.hash)).is_some());
    }

    #[test]
    fn one_picture_covers_every_screen_and_one_undo_takes_it_back() {
        let b = bench();
        let was = ["left", "right"].map(|d| {
            let p = b.save(&format!("elsewhere/{d}.jpg"), [90, 90, 30]);
            b.desk.set(d, &p).unwrap();
            Some(p)
        });
        b.save("pics/a.jpg", [200, 30, 30]);
        let job = b.shelf.add(&[b.root.join("pics")], None).unwrap().unwrap();
        b.scan(job);
        let a = b.id("a.jpg");
        let now = || ["left", "right"].map(|d| b.desk.current(d));
        let at = Focus { x: 0.5, y: 0.0 };
        for span in [None, Some(at)] {
            b.shelf.hang_all(a, span).unwrap();
            let s = b.shelf.screens().unwrap();
            assert!(s.iter().all(|s| s.image == Some(a) && s.span == span.is_some()));
            assert_eq!(now()[0] == now()[1], span.is_none());
            assert_eq!(b.shelf.detail(a).unwrap().focus, span.unwrap_or_default());
            assert!(b.shelf.undo().unwrap());
            assert_eq!(now(), was);
            assert_eq!(b.shelf.detail(a).unwrap().focus, Focus::default());
        }
        std::fs::remove_file(b.root.join("pics/a.jpg")).unwrap();
        assert!(b.shelf.hang_all(a, Some(Focus { x: 0.5, y: 1.0 })).is_err());
        assert_eq!((now(), b.shelf.detail(a).unwrap().focus), (was, Focus::default()));
    }

    #[test]
    fn changing_the_gap_moves_the_screens_and_the_picture_on_them() {
        let b = bench();
        b.save("pics/a.jpg", [200, 30, 30]);
        let job = b.shelf.add(&[b.root.join("pics")], None).unwrap().unwrap();
        b.scan(job);
        b.shelf.hang_all(b.id("a.jpg"), Some(Focus::default())).unwrap();
        let look = || (b.desk.current("right").unwrap(), b.shelf.screens().unwrap()[1].real.x);
        let was = look();
        let s = b.shelf.settings().unwrap();
        b.shelf.configure(Change { follow_spaces: Some(false), ..Default::default() }).unwrap();
        assert_eq!(look(), was);
        b.shelf.configure(Change { gap: Some(s.gap + 24.0), ..Default::default() }).unwrap();
        assert!(look().0 != was.0 && look().1 == was.1 + 24.0);
        assert_eq!(b.shelf.settings().unwrap(), Settings { follow_spaces: false, gap: s.gap + 24.0, ..s }, "what was not mentioned stays");
    }

    #[test]
    fn trying_goes_back_unless_kept() {
        let b = bench();
        let was = b.save("elsewhere/original.jpg", [90, 90, 30]);
        b.desk.set("left", &was).unwrap();
        for (n, c) in [("a.jpg", [200, 30, 30]), ("b.jpg", [30, 30, 200])] {
            b.save(&format!("pics/{n}"), c);
        }
        let job = b.shelf.add(&[b.root.join("pics")], None).unwrap().unwrap();
        b.scan(job);
        let [x, y] = ["a.jpg", "b.jpg"].map(|n| b.id(n));
        assert_eq!(b.shelf.some(&[y, -1, x]).iter().map(|t| t.id).collect::<Vec<_>>(), [y, x]);
        let now = || b.desk.current("left").unwrap();
        for end in [|s: &Shelf| s.try_back().unwrap(), |s: &Shelf| s.leave()] {
            b.shelf.try_on("left", x).unwrap();
            b.shelf.try_on("left", y).unwrap();
            assert_ne!(now(), was);
            end(&b.shelf);
            assert_eq!(now(), was);
        }
        assert!(!b.shelf.undo().unwrap(), "a try-on does not count as a change");
        b.shelf.try_on("left", x).unwrap();
        b.shelf.try_on("left", y).unwrap();
        b.shelf.try_keep(y).unwrap();
        assert_eq!(b.shelf.screens().unwrap()[0].image, Some(y));
        b.shelf.leave();
        assert_eq!(b.shelf.screens().unwrap()[0].image, Some(y), "a kept picture is not swapped back on quit");
        assert!(b.shelf.undo().unwrap());
        assert_eq!(now(), was, "one undo goes back to before the try-on");
    }

    #[test]
    fn keeping_what_was_already_up_leaves_the_earlier_undo_alone() {
        let b = bench();
        for (n, c) in [("a", [200, 30, 30]), ("b", [30, 200, 30])] {
            b.save(&format!("pics/{n}.jpg"), c);
        }
        b.scan(b.shelf.add(&[b.root.join("pics")], None).unwrap().unwrap());
        let (x, y) = (b.id("a.jpg"), b.id("b.jpg"));
        b.shelf.hang("left", x).unwrap();
        b.shelf.hang("left", y).unwrap();
        for (tried, changed) in [(y, false), (x, true)] {
            b.shelf.try_on("left", x).unwrap();
            b.shelf.try_on("left", tried).unwrap();
            assert_eq!(b.shelf.try_keep(tried).unwrap(), changed);
            b.shelf.undo().unwrap();
            assert_eq!(b.shelf.screens().unwrap()[0].image, Some(if changed { y } else { x }));
            b.shelf.hang("left", y).unwrap();
        }
    }
}

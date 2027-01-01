use crate::{
    Error, Result,
    color::Tone,
    desktop::{Desktop, Style},
    display::{self, Display, fit},
    error::At,
    film, render,
    rotate::is_night,
    store::{Image, Settings, Store, Taken, Target, Wall, write},
    trash::Bin,
};
use jiff::{Timestamp, ZonedDateTime};
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, collections::HashMap, fs, path::{Path, PathBuf}, time::{Duration, Instant}};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    Tick,
    Woke(Timestamp),
    Displays,
    Space,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Before {
    pub display: String,
    pub wall: Option<Wall>,
    pub file: Option<PathBuf>,
    /// How the user laid out their own wallpaper. Everything Seren hangs is fill, so that isn't recorded.
    #[serde(default)]
    pub style: Option<Style>,
}

/// `files` are what Seren put up. Only if the screen still shows one of them does it need to go back to `before`.
#[derive(Clone, Serialize, Deserialize)]
struct Trying {
    before: Before,
    files: Vec<PathBuf>,
    /// The picture being tried on now.
    #[serde(default)]
    image: i64,
}

#[derive(Debug)]
pub struct Change {
    pub display: String,
    pub image: i64,
    pub result: Result<()>,
}

/// What a screen shows now.
#[derive(Clone, Debug, PartialEq)]
pub struct Up {
    pub display: Display,
    pub image: Image,
    /// One picture across all screens, of which this one shows a piece.
    pub span: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trashed {
    pub taken: Taken,
    pub inside: PathBuf,
}

pub struct Engine<'a> {
    pub store: &'a Store,
    pub settings: Settings,
    pub rng: fastrand::Rng,
    trying: Option<Trying>,
    last: RefCell<HashMap<String, (PathBuf, Option<Style>, Instant)>>,
    lock_error: RefCell<Option<Error>>,
}

/// Whether both lead to one file. macOS spells composed characters in its own way, so the paths alone can differ.
pub fn same(a: &Path, b: &Path) -> bool {
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.into());
    a == b || real(a) == real(b)
}

impl Trying {
    fn on(&self, now: &Path) -> bool {
        self.files.iter().any(|f| same(f, now))
    }
    fn json(&self) -> String {
        serde_json::to_string(self).expect("always serializes to JSON")
    }
}

/// Retrying won't succeed either. But if the file is gone and its folder is too, the drive may just be unplugged.
fn hopeless(e: &Error) -> bool {
    match e {
        Error::Missing(f) => f.parent().is_some_and(Path::is_dir),
        e => matches!(e, Error::Original),
    }
}

/// After changing the wallpaper, macOS takes 0.2 to 0.3 s to report the new one; until then trust our own record.
const LAG: Duration = Duration::from_secs(2);

impl<'a> Engine<'a> {
    pub fn new(store: &'a Store) -> Self {
        Engine { store, settings: store.settings().unwrap_or_default(), rng: fastrand::Rng::new(), trying: None, last: Default::default(), lock_error: Default::default() }
    }

    pub fn configure(&mut self, s: Settings) -> Result<()> {
        self.store.set_settings(&s)?;
        self.settings = s;
        Ok(())
    }

    fn file(&self, desk: &dyn Desktop, i: &Image, d: &Display) -> Result<PathBuf> {
        if !i.path.exists() {
            return Err(Error::Missing(i.path.clone()));
        }
        let src = film::source(self.store, &i.path, &i.hash)?;
        let (want, middle) = (fit((i.width, i.height), d, i.focus).crop, fit((i.width, i.height), d, Default::default()).crop);
        if desk.shows(&src) && (want.x - middle.x).abs() < 1.0 && (want.y - middle.y).abs() < 1.0 {
            return Ok(src);
        }
        Ok(render::pieces(&src, &i.hash, &[(want, d.px)], &self.store.dir().join("walls"))?.remove(0))
    }

    /// If the hung file was renamed or moved, find it again from where the library has it now.
    fn hung(&self, desk: &dyn Desktop, w: &Wall, d: &Display) -> PathBuf {
        if w.file.exists() {
            return w.file.clone();
        }
        self.store.image(w.image).and_then(|i| self.file(desk, &i, d)).unwrap_or_else(|_| w.file.clone())
    }

    fn set(&self, desk: &dyn Desktop, display: &str, file: &Path, style: Option<&Style>) -> Result<()> {
        match style {
            Some(s) => desk.set_styled(display, file, s)?,
            None => desk.set(display, file)?,
        }
        self.last.borrow_mut().insert(display.into(), (file.into(), style.cloned(), Instant::now()));
        Ok(())
    }

    fn lock(&self, desk: &dyn Desktop, d: &Display, file: &Path) {
        if d.main && self.settings.lock_screen {
            self.lock_error.replace(desk.lock(file).err());
        }
    }

    pub fn lock_error(&self) -> Option<Error> {
        self.lock_error.take()
    }

    fn put(&self, desk: &dyn Desktop, d: &Display, target: Target, i: &Image, file: PathBuf, now: Timestamp) -> Result<()> {
        let old = self.current(desk, &d.id).filter(|f| !same(f, &file));
        self.set(desk, &d.id, &file, None)?;
        self.lock(desk, d, &file);
        self.store.paid(&d.id)?;
        if let Some(f) = old {
            self.store.saw(&d.id, &f)?;
        }
        self.store.set_wall(&Wall { display: d.id.clone(), target, image: i.id, file, changed: now })
    }

    fn display(desk: &dyn Desktop, id: &str) -> Result<Display> {
        desk.displays()?.into_iter().find(|d| d.id == id).ok_or_else(|| Error::NotFound(format!("螢幕 {id}")))
    }

    fn before(&self, desk: &dyn Desktop, display: &str) -> Result<Before> {
        if let Some(t) = self.owed(desk, display)? {
            return Ok(t.before);
        }
        let just = self.last.borrow().get(display).filter(|l| l.2.elapsed() < LAG).map(|l| (Some(l.0.clone()), l.1.clone()));
        let (file, style) = just.unwrap_or_else(|| (desk.current(display), desk.style(display)));
        Ok(Before { display: display.into(), wall: self.store.wall(display)?, file, style })
    }

    fn owed(&self, desk: &dyn Desktop, display: &str) -> Result<Option<Trying>> {
        Ok(self.debts()?.into_iter().find(|t| t.before.display == display && self.current(desk, display).is_some_and(|f| t.on(&f))))
    }
    fn debts(&self) -> Result<Vec<Trying>> {
        Ok(self.store.owed()?.iter().filter_map(|s| serde_json::from_str(s).ok()).collect())
    }

    pub fn current(&self, desk: &dyn Desktop, display: &str) -> Option<PathBuf> {
        let just = self.last.borrow().get(display).filter(|l| l.2.elapsed() < LAG).map(|l| l.0.clone());
        just.or_else(|| desk.current(display))
    }

    /// A try-on counts. A screen with a wallpaper that isn't Seren's is left out.
    pub fn up(&self, desk: &dyn Desktop) -> Result<Vec<Up>> {
        let walls = self.store.walls()?;
        let on = |d: Display| {
            let now = self.current(desk, &d.id)?;
            let tried = self.trying.as_ref().filter(|t| t.before.display == d.id && t.on(&now)).map(|t| (t.image, false));
            let hung = || walls.iter().find(|w| w.display == d.id && same(&w.file, &now)).map(|w| (w.image, matches!(w.target, Target::Span(_))));
            let (image, span) = tried.or_else(hung)?;
            Some(Up { display: d, image: self.store.image(image).ok()?, span })
        };
        Ok(desk.displays()?.into_iter().filter_map(on).collect())
    }

    pub fn hang(&self, desk: &dyn Desktop, display: &str, image: i64, now: Timestamp) -> Result<Before> {
        self.free(display)?;
        self.hang_on(desk, display, image, now)
    }

    fn hang_on(&self, desk: &dyn Desktop, display: &str, image: i64, now: Timestamp) -> Result<Before> {
        let (d, i, before) = (Self::display(desk, display)?, self.store.image(image)?, self.before(desk, display)?);
        self.put(desk, &d, Target::Image(image), &i, self.file(desk, &i, &d)?, now)?;
        self.store.mark_used(image, now)?;
        Ok(before)
    }

    pub fn try_on(&mut self, desk: &dyn Desktop, display: &str, image: i64) -> Result<()> {
        if self.trying.as_ref().is_some_and(|t| t.before.display != display) {
            self.try_back(desk)?;
        }
        let (d, i) = (Self::display(desk, display)?, self.store.image(image)?);
        let file = self.file(desk, &i, &d)?;
        let first = self.trying.is_none();
        let mut t = match self.trying.take() {
            Some(t) => t,
            None => match self.owed(desk, display)? {
                Some(t) => t,
                None => Trying { before: self.before(desk, display)?, files: vec![], image },
            },
        };
        if !t.files.contains(&file) {
            t.files.push(file.clone());
        }
        let done = write(&self.note(), t.json().as_bytes()).and_then(|_| self.set(desk, display, &file, None));
        if first && let Err(e) = done {
            let _ = self.forget();
            return Err(e);
        }
        if done.is_ok() {
            t.image = image;
        }
        self.trying = Some(t);
        done
    }

    pub fn try_back(&mut self, desk: &dyn Desktop) -> Result<()> {
        let Some(t) = self.trying.take() else { return Ok(()) };
        self.give_back(desk, t)
    }

    /// What can't be put back right now is recorded and retried later: the screen was unplugged, the system refused, or the try-on's Space isn't showing.
    fn give_back(&self, desk: &dyn Desktop, t: Trying) -> Result<()> {
        let id = &t.before.display;
        let away = desk.spaces() && self.current(desk, id).is_none_or(|f| !t.on(&f));
        let done = if away { Ok(()) } else { self.back(desk, &t.before, &t.files) };
        if away || done.as_ref().is_err_and(|e| !hopeless(e)) {
            self.store.owe(id, &t.json())?;
        }
        self.forget().and(done)
    }

    pub fn try_keep(&mut self, desk: &dyn Desktop, image: i64, now: Timestamp) -> Result<Before> {
        let b = self.trying.as_ref().map(|t| t.before.clone()).ok_or_else(|| Error::NotFound("試看中的螢幕".into()))?;
        self.hang_on(desk, &b.display, image, now)?;
        if let Some(f) = &b.file {
            self.store.saw(&b.display, f)?;
        }
        self.trying = None;
        self.forget()?;
        Ok(b)
    }

    pub fn try_recover(&self, desk: &dyn Desktop) -> Result<()> {
        let Some(t) = fs::read(self.note()).ok().and_then(|b| serde_json::from_slice::<Trying>(&b).ok()) else { return Ok(()) };
        let id = &t.before.display;
        let changed = !desk.spaces() && desk.displays()?.iter().any(|d| d.id == *id) && self.current(desk, id).is_none_or(|f| !t.on(&f));
        if changed { self.forget() } else { self.give_back(desk, t) }
    }

    pub(crate) fn settle(&self, desk: &dyn Desktop) -> Result<()> {
        let mut debts = self.debts()?;
        debts.retain(|t| !self.tried(&t.before.display));
        if debts.is_empty() {
            return Ok(());
        }
        let all = desk.displays()?;
        for t in debts {
            let id = &t.before.display;
            let Some(now) = desk.current(id).filter(|_| all.iter().any(|d| d.id == *id)) else { continue };
            if t.on(&now) {
                if self.back(desk, &t.before, &t.files).is_err_and(|e| hopeless(&e)) {
                    self.store.paid(id)?;
                }
            } else if !desk.spaces() {
                self.store.paid(id)?;
            }
        }
        Ok(())
    }

    fn note(&self) -> PathBuf {
        self.store.dir().join("trying.json")
    }
    fn forget(&self) -> Result<()> {
        match fs::remove_file(self.note()) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e).at(&self.note()),
            _ => Ok(()),
        }
    }

    fn tried(&self, display: &str) -> bool {
        self.trying.as_ref().is_some_and(|t| t.before.display == display)
    }
    fn free(&self, display: &str) -> Result<()> {
        if self.tried(display) { Err(Error::Trying) } else { Ok(()) }
    }

    pub fn hang_album(&mut self, desk: &dyn Desktop, display: &str, album: i64, now: &ZonedDateTime) -> Result<Before> {
        self.free(display)?;
        let (d, before) = (Self::display(desk, display)?, self.before(desk, display)?);
        let turned = self.store.album(album)?.turned;
        let shared = self.store.walls()?.iter().any(|w| w.display != display && w.target == Target::Album(album));
        let again = before.wall.as_ref().is_some_and(|w| w.target == Target::Album(album));
        self.turn(desk, album, &[d], now, again)?.remove(0).result?;
        if let (true, Some(t)) = (shared, turned) {
            self.store.turned(album, &self.store.round(album)?, t)?;
        }
        Ok(before)
    }

    pub fn release(&self, desk: &dyn Desktop, display: &str) -> Result<Option<Before>> {
        let b = self.before(desk, display)?;
        let Some(w) = b.wall.clone().filter(|w| matches!(w.target, Target::Album(_))) else { return Ok(None) };
        if b.file.as_ref().is_none_or(|f| same(f, &w.file)) {
            self.store.set_wall(&Wall { target: Target::Image(w.image), ..w })?;
        } else {
            self.store.clear_wall(display)?;
        }
        Ok(Some(b))
    }

    pub fn yield_changed(&self, desk: &dyn Desktop) -> Result<()> {
        for w in self.store.walls()? {
            if matches!(w.target, Target::Album(_)) || self.tried(&w.display) {
                continue;
            }
            let Some(now) = self.current(desk, &w.display).filter(|f| !same(f, &w.file)) else { continue };
            let other_space = desk.spaces() && self.store.shown(&w.display)?.iter().any(|f| same(f, &now));
            if !other_space && self.owed(desk, &w.display)?.is_none() {
                self.store.clear_wall(&w.display)?;
                self.store.forget_shown(&w.display)?;
            }
        }
        Ok(())
    }

    pub fn hang_span(&self, desk: &dyn Desktop, image: i64, now: Timestamp) -> Result<Vec<Before>> {
        let (all, i) = (desk.displays()?, self.store.image(image)?);
        self.put_all(desk, &all, self.cuts(&i, &all)?, Target::Span(image), &i, now)
    }

    pub fn hang_all(&self, desk: &dyn Desktop, image: i64, now: Timestamp) -> Result<Vec<Before>> {
        let (all, i) = (desk.displays()?, self.store.image(image)?);
        let files = all.iter().map(|d| self.file(desk, &i, d)).collect::<Result<_>>()?;
        self.put_all(desk, &all, files, Target::Image(image), &i, now)
    }

    fn cuts(&self, i: &Image, all: &[Display]) -> Result<Vec<PathBuf>> {
        let plan = display::span((i.width, i.height), all, self.settings.gap, i.focus);
        let crops: Vec<_> = plan.pieces.iter().map(|p| (p.crop, p.px)).collect();
        render::pieces(&film::source(self.store, &i.path, &i.hash)?, &i.hash, &crops, &self.store.dir().join("walls"))
    }

    fn put_all(&self, desk: &dyn Desktop, all: &[Display], files: Vec<PathBuf>, target: Target, i: &Image, now: Timestamp) -> Result<Vec<Before>> {
        all.iter().try_for_each(|d| self.free(&d.id))?;
        let mut done: Vec<Before> = vec![];
        for (d, file) in all.iter().zip(files) {
            let before = self.before(desk, &d.id)?;
            if let Err(e) = self.put(desk, d, target, i, file, now) {
                for b in &done {
                    let _ = self.undo(desk, b);
                }
                return Err(e);
            }
            done.push(before);
        }
        self.store.mark_used(i.id, now)?;
        Ok(done)
    }

    /// The crop or the screen gap changed, so screens currently hanging this picture are cropped again.
    pub fn refit(&self, desk: &dyn Desktop, image: i64, now: Timestamp) -> Result<()> {
        let (all, i) = (desk.displays()?, self.store.image(image)?);
        for w in self.store.walls()?.into_iter().filter(|w| w.image == image && !self.tried(&w.display)) {
            let Some(at) = all.iter().position(|d| d.id == w.display) else { continue };
            if self.current(desk, &w.display).is_none_or(|f| !same(&f, &w.file)) {
                continue;
            }
            let file = match w.target {
                Target::Span(_) => self.cuts(&i, &all)?.swap_remove(at),
                _ => self.file(desk, &i, &all[at])?,
            };
            if file != w.file {
                self.put(desk, &all[at], w.target, &i, file, now)?;
            }
        }
        Ok(())
    }

    pub fn undo(&self, desk: &dyn Desktop, b: &Before) -> Result<()> {
        self.free(&b.display)?;
        let on: Vec<PathBuf> = self.store.wall(&b.display)?.into_iter().map(|w| w.file).collect();
        self.back(desk, b, &on)
    }

    fn back(&self, desk: &dyn Desktop, b: &Before, on: &[PathBuf]) -> Result<()> {
        let theirs = b.file.as_ref().filter(|f| b.wall.as_ref().is_none_or(|w| !same(f, &w.file) && f.exists()));
        if theirs.is_none() && b.wall.is_none() {
            self.store.clear_wall(&b.display)?;
            return Err(Error::Original);
        }
        let mut wall = b.wall.clone();
        if let Some(d) = desk.displays()?.iter().find(|d| d.id == b.display) {
            if let Some(w) = &mut wall {
                w.file = self.hung(desk, w, d);
            }
            if let Some(f) = theirs {
                let shared = desk.one_style() && self.store.walls()?.iter().any(|w| w.display != b.display);
                self.set(desk, &b.display, f, b.style.as_ref().filter(|_| !shared))?;
            } else if let Some(w) = &wall {
                self.set(desk, &b.display, &w.file, None)?;
                self.lock(desk, d, &w.file);
            }
            self.store.paid(&b.display)?;
        } else {
            self.store.owe(&b.display, &Trying { before: b.clone(), files: on.to_vec(), image: 0 }.json())?;
        }
        match &wall {
            Some(w) => self.store.set_wall(w),
            None => self.store.clear_wall(&b.display),
        }
    }

    pub fn trash(&self, desk: &dyn Desktop, bin: &dyn Bin, ids: &[i64]) -> (Vec<Trashed>, Vec<(i64, Error)>) {
        let (mut done, mut failed) = (vec![], vec![]);
        let one = |id: i64| -> Result<Trashed> {
            let i = self.store.image(id)?;
            // A folder that has taken its name would go with everything in it
            if !i.path.is_file() {
                return Err(Error::Missing(i.path));
            }
            self.keep_hanging(desk, &i)?;
            let inside = bin.put(&i.path)?;
            match self.store.take(&[id], false).map(|mut t| t.pop()) {
                Ok(Some(taken)) => Ok(Trashed { taken, inside }),
                r => bin.back(&inside, &i.path).and(Err(r.err().unwrap_or(Error::NotFound(format!("圖片 {id}"))))),
            }
        };
        for &id in ids {
            match one(id) {
                Ok(t) => done.push(t),
                Err(e) => failed.push((id, e)),
            }
        }
        (done, failed)
    }

    pub fn untrash(&self, bin: &dyn Bin, trashed: &[Trashed]) -> Vec<(i64, Error)> {
        let one = |t: &Trashed| {
            bin.back(&t.inside, &t.taken.image.path)?;
            self.store.put_back(std::slice::from_ref(&t.taken))
        };
        trashed.iter().filter_map(|t| Some((t.taken.image.id, one(t).err()?))).collect()
    }

    fn keep_hanging(&self, desk: &dyn Desktop, i: &Image) -> Result<()> {
        let walls: Vec<Wall> = self.store.walls()?.into_iter().filter(|w| w.file == i.path).collect();
        let mut on: Vec<String> = desk.displays()?.into_iter().map(|d| d.id).collect();
        on.retain(|d| walls.iter().any(|w| w.display == *d) || desk.current(d).is_some_and(|c| same(&c, &i.path)));
        if walls.is_empty() && on.is_empty() || !i.path.exists() {
            return Ok(());
        }
        let dir = self.store.dir().join("walls");
        let copy = dir.join(&i.hash).with_extension(i.path.extension().unwrap_or_default());
        fs::create_dir_all(&dir).at(&dir)?;
        fs::copy(&i.path, &copy).at(&copy)?;
        for d in on.iter().filter(|d| !self.tried(d)) {
            self.set(desk, d, &copy, None)?;
        }
        for mut w in walls {
            w.file = copy.clone();
            self.store.set_wall(&w)?;
        }
        Ok(())
    }

    pub fn skip(&mut self, desk: &dyn Desktop, album: i64, now: &ZonedDateTime) -> Result<Vec<Change>> {
        let on = self.showing(desk, album)?;
        self.turn(desk, album, &on, now, true)
    }

    fn showing(&self, desk: &dyn Desktop, album: i64) -> Result<Vec<Display>> {
        let walls = self.store.walls()?;
        let has = |d: &Display| !self.tried(&d.id) && walls.iter().any(|w| w.display == d.id && w.target == Target::Album(album));
        Ok(desk.displays()?.into_iter().filter(has).collect())
    }

    pub fn signal(&mut self, desk: &dyn Desktop, s: Signal, hold: bool, now: &ZonedDateTime) -> Result<Vec<Change>> {
        let mut out = vec![];
        self.settle(desk)?;
        if matches!(s, Signal::Displays | Signal::Space) {
            out.extend(self.restore(desk, now.timestamp())?);
        }
        if hold {
            return Ok(out);
        }
        let woke = if let Signal::Woke(t) = s { Some(t) } else { None };
        for a in self.store.albums()? {
            let on = self.showing(desk, a.id)?;
            if !on.is_empty() && a.schedule.due(a.turned, now, woke) {
                match self.turn(desk, a.id, &on, now, false) {
                    Ok(c) => out.extend(c),
                    Err(Error::Empty) => {}
                    Err(e) => return Err(e),
                }
            }
        }
        Ok(out)
    }

    pub fn next(&self, desk: &dyn Desktop, now: &ZonedDateTime) -> Result<Option<Timestamp>> {
        let mut out: Option<Timestamp> = None;
        for a in self.store.albums()? {
            if let Some(t) = a.schedule.next(a.turned, now).filter(|_| self.showing(desk, a.id).is_ok_and(|d| !d.is_empty())) {
                out = Some(out.map_or(t, |o| o.min(t)));
            }
        }
        Ok(out)
    }

    fn restore(&self, desk: &dyn Desktop, now: Timestamp) -> Result<Vec<Change>> {
        let (all, walls) = (desk.displays()?, self.store.walls()?);
        let mut spans: Vec<i64> = walls.iter().filter(|w| all.iter().any(|d| d.id == w.display)).filter_map(|w| if let Target::Span(i) = w.target { Some(i) } else { None }).collect();
        spans.sort();
        spans.dedup();
        let mut fresh: Vec<((i64, String), PathBuf)> = vec![];
        for id in spans {
            if let Ok(files) = self.store.image(id).and_then(|i| self.cuts(&i, &all)) {
                fresh.extend(all.iter().map(|d| (id, d.id.clone())).zip(files));
            }
        }
        let mut out = vec![];
        for mut w in walls {
            let Some(d) = all.iter().find(|d| d.id == w.display && !self.tried(&d.id)) else { continue };
            let piece = fresh.iter().find(|f| w.target == Target::Span(f.0.0) && f.0.1 == w.display);
            w.file = piece.map_or_else(|| self.hung(desk, &w, d), |f| f.1.clone());
            if desk.current(&w.display).is_some_and(|c| same(&c, &w.file)) {
                continue;
            }
            let result = self.set(desk, &w.display, &w.file, None).and_then(|_| {
                w.changed = now;
                self.store.set_wall(&w)
            });
            out.push(Change { display: w.display, image: w.image, result });
        }
        Ok(out)
    }

    fn turn(&mut self, desk: &dyn Desktop, album: i64, on: &[Display], now: &ZonedDateTime, asked: bool) -> Result<Vec<Change>> {
        let (plan, order) = (self.store.album(album)?.schedule, self.store.album_images(album)?);
        let mut pool: Vec<Image> = vec![];
        for &id in &order {
            let i = self.store.image(id)?;
            if !i.hidden && !i.missing {
                pool.push(i);
            }
        }
        let walls = self.store.walls()?;
        // The user may have changed it elsewhere, so go by what is actually up
        let facing: Vec<Option<i64>> = on
            .iter()
            .map(|d| {
                let w = walls.iter().find(|w| w.display == d.id);
                let other = self.current(desk, &d.id).filter(|f| w.is_none_or(|w| !same(f, &w.file)));
                other.map_or(w.map(|w| w.image), |f| pool.iter().find(|i| same(&i.path, &f)).map(|i| i.id))
            })
            .collect();
        let showing: Vec<i64> = facing.iter().flatten().copied().collect();
        let mut light = vec![];
        if plan.night_dark && is_night(now) {
            (pool, light) = pool.into_iter().partition(|i| i.average.tone() == Tone::Dark);
        }
        let (mut round, mut out) = (self.store.round(album)?, vec![]);
        round.seen.retain(|id| order.contains(id));
        for (d, mine) in on.iter().zip(&facing) {
            let (seen, mut refused) = (round.seen.clone(), 0);
            let result = loop {
                // The user asked for a change and the only dark one left is the current one, so pick bright ones too, or the press seems to do nothing
                if pool.is_empty() || asked && pool.iter().all(|i| showing.contains(&i.id)) {
                    pool.append(&mut light);
                }
                let ids: Vec<i64> = pool.iter().map(|i| i.id).collect();
                let done: Vec<i64> = out.iter().map(|c: &Change| c.image).collect();
                // When there aren't enough pictures, rather take another screen's previous one than show the same on two screens
                let taken = [[&done[..], &showing].concat(), [&done[..], mine.as_slice()].concat(), done];
                let taken = taken.into_iter().find(|t| ids.iter().any(|i| !t.contains(i))).unwrap_or_default();
                let Some(&id) = round.draw(1, &ids, &taken, plan.shuffle, &mut self.rng).first() else { return if out.is_empty() { Err(Error::Empty) } else { Ok(out) } };
                let at = pool.iter().position(|i| i.id == id).unwrap();
                match self.file(desk, &pool[at], d) {
                    Ok(f) => match self.put(desk, d, Target::Album(album), &pool[at], f, now.timestamp()) {
                        // The system may reject this picture, so try a few more; if it rejects them all, the problem is something else
                        Err(Error::Desktop(_)) if refused < 3 && pool.len() + light.len() > 1 => {
                            refused += 1;
                            pool.remove(at);
                        }
                        r => break (id, r),
                    },
                    Err(_) => _ = pool.remove(at),
                }
            };
            match result.1 {
                Ok(()) => self.store.mark_used(result.0, now.timestamp())?,
                Err(_) => round.seen = seen,
            }
            out.push(Change { display: d.id.clone(), image: result.0, result: result.1 });
        }
        if out.iter().any(|c| c.result.is_ok()) {
            self.store.turned(album, &round, now.timestamp())?;
        }
        Ok(out)
    }
}

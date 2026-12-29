use crate::{
    Error, Result,
    color::Tone,
    desktop::Desktop,
    display::{self, Display, fit},
    error::At,
    render,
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
}

#[derive(Serialize, Deserialize)]
struct Trying {
    before: Before,
    files: Vec<PathBuf>,
}

#[derive(Debug)]
pub struct Change {
    pub display: String,
    pub image: i64,
    pub result: Result<()>,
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
    last: RefCell<HashMap<String, (PathBuf, Instant)>>,
    lock_error: RefCell<Option<Error>>,
}

fn same(a: &Path, b: &Path) -> bool {
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.into());
    a == b || real(a) == real(b)
}

/// mac 換完桌布要 0.2 到 0.3 秒才問得到新的，這段時間以自己記的為準。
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
        let (want, middle) = (fit((i.width, i.height), d, i.focus).crop, fit((i.width, i.height), d, Default::default()).crop);
        if desk.shows(&i.path) && (want.x - middle.x).abs() < 1.0 && (want.y - middle.y).abs() < 1.0 {
            return Ok(i.path.clone());
        }
        Ok(render::pieces(&i.path, &i.hash, &[(want, d.px)], &self.store.dir().join("walls"))?.remove(0))
    }

    fn set(&self, desk: &dyn Desktop, display: &str, file: &Path) -> Result<()> {
        desk.set(display, file)?;
        self.last.borrow_mut().insert(display.into(), (file.into(), Instant::now()));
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
        self.set(desk, &d.id, &file)?;
        self.lock(desk, d, &file);
        self.store.set_wall(&Wall { display: d.id.clone(), target, image: i.id, file, changed: now })
    }

    fn display(desk: &dyn Desktop, id: &str) -> Result<Display> {
        desk.displays()?.into_iter().find(|d| d.id == id).ok_or_else(|| Error::NotFound(format!("螢幕 {id}")))
    }

    fn before(&self, desk: &dyn Desktop, display: &str) -> Result<Before> {
        Ok(Before { display: display.into(), wall: self.store.wall(display)?, file: self.current(desk, display) })
    }

    pub fn current(&self, desk: &dyn Desktop, display: &str) -> Option<PathBuf> {
        let just = self.last.borrow().get(display).filter(|l| l.1.elapsed() < LAG).map(|l| l.0.clone());
        just.or_else(|| desk.current(display))
    }

    pub fn hang(&self, desk: &dyn Desktop, display: &str, image: i64, now: Timestamp) -> Result<Before> {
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
        let mut t = match self.trying.take() {
            Some(t) => t,
            None => Trying { before: self.before(desk, display)?, files: vec![] },
        };
        if !t.files.contains(&file) {
            t.files.push(file.clone());
        }
        let noted = write(&self.note(), &serde_json::to_vec(&t).expect("一定能轉成 JSON"));
        self.trying = Some(t);
        noted?;
        self.set(desk, display, &file)
    }

    pub fn try_back(&mut self, desk: &dyn Desktop) -> Result<()> {
        let Some(t) = self.trying.take() else { return Ok(()) };
        self.undo(desk, &t.before)?;
        self.forget()
    }

    pub fn try_keep(&mut self, desk: &dyn Desktop, image: i64, now: Timestamp) -> Result<Before> {
        let b = self.trying.as_ref().map(|t| t.before.clone()).ok_or_else(|| Error::NotFound("試看中的螢幕".into()))?;
        self.hang(desk, &b.display, image, now)?;
        self.trying = None;
        self.forget()?;
        Ok(b)
    }

    pub fn try_recover(&self, desk: &dyn Desktop) -> Result<()> {
        let Some(t) = fs::read(self.note()).ok().and_then(|b| serde_json::from_slice::<Trying>(&b).ok()) else { return Ok(()) };
        if self.current(desk, &t.before.display).is_some_and(|now| t.files.iter().any(|f| same(f, &now))) {
            self.undo(desk, &t.before)?;
        }
        self.forget()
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

    pub fn hang_album(&mut self, desk: &dyn Desktop, display: &str, album: i64, now: &ZonedDateTime) -> Result<Before> {
        let (d, before) = (Self::display(desk, display)?, self.before(desk, display)?);
        let turned = self.store.album(album)?.turned;
        let shared = self.store.walls()?.iter().any(|w| w.display != display && w.target == Target::Album(album));
        self.turn(desk, album, &[d], now)?.remove(0).result?;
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
            let ours = matches!(w.target, Target::Album(_)) || self.tried(&w.display) || self.current(desk, &w.display).is_none_or(|f| same(&f, &w.file));
            if !ours {
                self.store.clear_wall(&w.display)?;
            }
        }
        Ok(())
    }

    pub fn hang_span(&self, desk: &dyn Desktop, image: i64, now: Timestamp) -> Result<Vec<Before>> {
        let (all, i) = (desk.displays()?, self.store.image(image)?);
        let plan = display::span((i.width, i.height), &all, self.settings.gap, i.focus);
        let crops: Vec<_> = plan.pieces.iter().map(|p| (p.crop, p.px)).collect();
        let files = render::pieces(&i.path, &i.hash, &crops, &self.store.dir().join("walls"))?;
        let mut done: Vec<Before> = vec![];
        for (d, file) in all.iter().zip(files) {
            let before = self.before(desk, &d.id)?;
            if let Err(e) = self.put(desk, d, Target::Span(image), &i, file, now) {
                for b in &done {
                    let _ = self.undo(desk, b);
                }
                return Err(e);
            }
            done.push(before);
        }
        self.store.mark_used(image, now)?;
        Ok(done)
    }

    pub fn undo(&self, desk: &dyn Desktop, b: &Before) -> Result<()> {
        let ours = b.wall.as_ref().map(|w| &w.file);
        let theirs = b.file.as_ref().filter(|f| ours.is_none_or(|o| !same(f, o) && f.exists()));
        let here = desk.displays()?.iter().any(|d| d.id == b.display);
        if let Some(f) = theirs.or(ours).filter(|_| here) {
            self.set(desk, &b.display, f)?;
            if theirs.is_none() && let Ok(d) = Self::display(desk, &b.display) {
                self.lock(desk, &d, f);
            }
        }
        match &b.wall {
            Some(w) => self.store.set_wall(w),
            None => self.store.clear_wall(&b.display),
        }
    }

    pub fn trash(&self, desk: &dyn Desktop, bin: &dyn Bin, ids: &[i64]) -> (Vec<Trashed>, Vec<(i64, Error)>) {
        let (mut done, mut failed) = (vec![], vec![]);
        let one = |id: i64| -> Result<Trashed> {
            let i = self.store.image(id)?;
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
            self.store.put_back(std::slice::from_ref(&t.taken))?;
            bin.back(&t.inside, &t.taken.image.path).inspect_err(|_| _ = self.store.take(&[t.taken.image.id], false))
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
            self.set(desk, d, &copy)?;
        }
        for mut w in walls {
            w.file = copy.clone();
            self.store.set_wall(&w)?;
        }
        Ok(())
    }

    pub fn skip(&mut self, desk: &dyn Desktop, album: i64, now: &ZonedDateTime) -> Result<Vec<Change>> {
        let on = self.showing(desk, album)?;
        self.turn(desk, album, &on, now)
    }

    fn showing(&self, desk: &dyn Desktop, album: i64) -> Result<Vec<Display>> {
        let walls = self.store.walls()?;
        let has = |d: &Display| !self.tried(&d.id) && walls.iter().any(|w| w.display == d.id && w.target == Target::Album(album));
        Ok(desk.displays()?.into_iter().filter(has).collect())
    }

    pub fn signal(&mut self, desk: &dyn Desktop, s: Signal, hold: bool, now: &ZonedDateTime) -> Result<Vec<Change>> {
        let mut out = vec![];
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
                match self.turn(desk, a.id, &on, now) {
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
        let mut fresh: Vec<(String, PathBuf)> = vec![];
        for id in spans {
            let Ok(i) = self.store.image(id) else { continue };
            let plan = display::span((i.width, i.height), &all, self.settings.gap, i.focus);
            let crops: Vec<_> = plan.pieces.iter().map(|p| (p.crop, p.px)).collect();
            if let Ok(files) = render::pieces(&i.path, &i.hash, &crops, &self.store.dir().join("walls")) {
                fresh.extend(all.iter().map(|d| d.id.clone()).zip(files));
            }
        }
        let mut out = vec![];
        for mut w in walls {
            if self.tried(&w.display) || !all.iter().any(|d| d.id == w.display) {
                continue;
            }
            if let (Target::Span(_), Some((_, f))) = (w.target, fresh.iter().find(|f| f.0 == w.display)) {
                w.file = f.clone();
            }
            if desk.current(&w.display).is_some_and(|c| same(&c, &w.file)) {
                continue;
            }
            let result = self.set(desk, &w.display, &w.file).and_then(|_| {
                w.changed = now;
                self.store.set_wall(&w)
            });
            out.push(Change { display: w.display, image: w.image, result });
        }
        Ok(out)
    }

    fn turn(&mut self, desk: &dyn Desktop, album: i64, on: &[Display], now: &ZonedDateTime) -> Result<Vec<Change>> {
        let (plan, order) = (self.store.album(album)?.schedule, self.store.album_images(album)?);
        let mut pool: Vec<Image> = vec![];
        for &id in &order {
            let i = self.store.image(id)?;
            if !i.hidden && !i.missing {
                pool.push(i);
            }
        }
        if plan.night_dark && is_night(now) && pool.iter().any(|i| i.average.tone() == Tone::Dark) {
            pool.retain(|i| i.average.tone() == Tone::Dark);
        }
        let walls = self.store.walls()?;
        let showing: Vec<i64> = on.iter().filter_map(|d| walls.iter().find(|w| w.display == d.id)).map(|w| w.image).collect();
        let (mut round, mut out) = (self.store.round(album)?, vec![]);
        round.seen.retain(|id| order.contains(id));
        for d in on {
            let result = loop {
                let ids: Vec<i64> = pool.iter().map(|i| i.id).collect();
                let taken: Vec<i64> = showing.iter().copied().chain(out.iter().map(|c: &Change| c.image)).collect();
                let Some(&id) = round.draw(1, &ids, &taken, plan.shuffle, &mut self.rng).first() else { return if out.is_empty() { Err(Error::Empty) } else { Ok(out) } };
                let at = pool.iter().position(|i| i.id == id).unwrap();
                match self.file(desk, &pool[at], d) {
                    Ok(f) => break (id, self.put(desk, d, Target::Album(album), &pool[at], f, now.timestamp())),
                    Err(e) => {
                        if let Error::Missing(_) = e {
                            self.store.set_missing(&[id], true)?;
                        }
                        pool.remove(at);
                    }
                }
            };
            if result.1.is_ok() {
                self.store.mark_used(result.0, now.timestamp())?;
            }
            out.push(Change { display: d.id.clone(), image: result.0, result: result.1 });
        }
        if out.iter().any(|c| c.result.is_ok()) {
            self.store.turned(album, &round, now.timestamp())?;
        }
        Ok(out)
    }
}

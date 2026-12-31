use crate::shelf::{Change, Fail, Screen, Shelf, Step, Tile, hold};
use jiff::ZonedDateTime;
use seren_core::{
    Error, Result,
    engine::Engine,
    resident::{self, Note, Pace},
    rotate::{Every, Schedule},
    store::Target,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::mpsc::Receiver,
};

#[derive(Debug, PartialEq, Serialize)]
pub struct Album {
    pub id: i64,
    pub name: String,
    pub plan: Schedule,
    pub images: Vec<i64>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Goal {
    New,
    Old(i64),
}

#[derive(Debug)]
pub struct Into {
    pub goal: Goal,
    pub paths: Vec<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Filled {
    pub album: i64,
    pub count: usize,
    pub new: bool,
}

/// Only the given fields change, as with `Change`.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Plan {
    pub every: Option<Every>,
    pub shuffle: Option<bool>,
    pub night_dark: Option<bool>,
    pub paused: Option<bool>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Spin {
    pub name: String,
    pub paused: bool,
}

#[derive(Debug, Serialize)]
pub struct Glance {
    pub screens: Vec<Screen>,
    pub tiles: Vec<Tile>,
    pub spins: HashMap<i64, Spin>,
    pub paused: bool,
}

impl Shelf {
    pub fn albums(&self) -> Result<Vec<Album>> {
        let here: HashSet<i64> = self.images.read().unwrap().iter().map(|i| i.id).collect();
        let of = |a: seren_core::store::Album| {
            let mut images = self.store.album_images(a.id)?;
            images.retain(|i| here.contains(i));
            Ok(Album { id: a.id, name: a.name, plan: a.schedule, images })
        };
        self.store.albums()?.into_iter().map(of).collect()
    }

    fn create(&self, images: &[i64]) -> Result<i64> {
        let used: HashSet<String> = self.store.albums()?.into_iter().map(|a| a.name).collect();
        let name = (1..).map(|n| format!("未命名 {n}")).find(|n| !used.contains(n)).expect("numbers never run out");
        self.store.create_album(&name, images)
    }

    pub fn new_album(&self, images: &[i64], display: Option<&str>) -> Result<i64> {
        let mut last = hold(&self.undo);
        let id = self.create(images)?;
        let mut steps = vec![Step::New(id)];
        if let Some(d) = display {
            match self.hang_album(&mut hold(&self.engine), d, id) {
                Ok(s) => steps.push(s),
                Err(e) => {
                    self.store.delete_album(id)?;
                    return Err(e);
                }
            }
        }
        *last = steps;
        Ok(id)
    }

    /// A new album that someone works on stays. Returns whether that took away the undo of making it.
    fn settle(&self, id: i64) -> bool {
        let mut last = hold(&self.undo);
        let new = last.iter().any(|s| matches!(s, Step::New(a) if *a == id));
        if new {
            last.clear();
        }
        new
    }

    /// Returns what `settle` does.
    pub fn name_album(&self, id: i64, name: &str) -> Result<bool> {
        let settled = self.settle(id);
        match name.trim() {
            "" => Ok(settled),
            n => self.store.rename_album(id, n).map(|_| settled),
        }
    }

    /// Returns what `settle` does.
    pub fn plan_album(&self, id: i64, p: Plan) -> Result<bool> {
        let settled = self.settle(id);
        let _one = hold(&self.engine);
        let was = self.store.album(id)?.schedule;
        self.store.set_schedule(id, Schedule {
            every: p.every.unwrap_or(was.every),
            shuffle: p.shuffle.unwrap_or(was.shuffle),
            night_dark: p.night_dark.unwrap_or(was.night_dark),
            paused: p.paused.unwrap_or(was.paused),
        })?;
        Ok(settled)
    }

    pub fn fill_album(&self, id: i64, images: &[i64]) -> Result<usize> {
        let mut last = hold(&self.undo);
        let was = self.store.album_images(self.store.album(id)?.id)?;
        let n = self.store.add_to_album(id, images)?;
        if n > 0 {
            *last = vec![Step::List(id, was)];
        }
        Ok(n)
    }

    pub fn thin_album(&self, id: i64, images: &[i64]) -> Result<()> {
        let mut last = hold(&self.undo);
        let was = self.store.album_images(id)?;
        self.store.remove_from_album(id, images)?;
        *last = vec![Step::List(id, was)];
        Ok(())
    }

    pub fn order_album(&self, id: i64, order: &[i64]) -> Result<()> {
        let mut last = hold(&self.undo);
        let was = self.store.album_images(id)?;
        let shown: HashSet<i64> = order.iter().copied().collect();
        let mut out: Vec<i64> = was.iter().copied().take_while(|i| !shown.contains(i)).collect();
        for i in order.iter().filter(|i| was.contains(i)) {
            out.push(*i);
            let at = was.iter().position(|w| w == i).expect("just checked that it is in there");
            out.extend(was[at + 1..].iter().take_while(|w| !shown.contains(w)));
        }
        self.store.set_album_images(id, &out)?;
        *last = vec![Step::List(id, was)];
        Ok(())
    }

    pub fn drop_album(&self, id: i64) -> Result<()> {
        let mut last = hold(&self.undo);
        let on: Vec<String> = self.store.walls()?.into_iter().filter(|w| w.target == Target::Album(id)).map(|w| w.display).collect();
        let mut steps = vec![];
        for d in on {
            steps.extend(hold(&self.engine).release(&*self.desk, &d)?.map(Step::Wall));
        }
        steps.push(Step::Gone(self.store.delete_album(id)?));
        *last = steps;
        Ok(())
    }

    fn hang_album(&self, e: &mut Engine, display: &str, id: i64) -> Result<Step> {
        let before = e.hang_album(&*self.desk, display, id, &ZonedDateTime::now())?;
        if let Some(w) = self.store.wall(display)? {
            self.take_in(&[w.image])?;
        }
        Ok(Step::Wall(before))
    }

    pub fn next(&self, display: &str) -> Result<()> {
        let mut last = hold(&self.undo);
        let Some(Target::Album(a)) = self.store.wall(display)?.map(|w| w.target) else { return Err(Error::NotFound("這個螢幕上的合輯".into())) };
        *last = vec![self.hang_album(&mut hold(&self.engine), display, a)?];
        Ok(())
    }

    /// What the menu bar popover needs.
    pub fn glance(&self) -> Result<Glance> {
        let screens = self.screens()?;
        let tiles = self.some(&screens.iter().filter_map(|s| s.image).collect::<Vec<_>>());
        let on = |a: &Album| screens.iter().any(|s| s.album == Some(a.id));
        let spins = self.albums()?.into_iter().filter(on).map(|a| (a.id, Spin { name: a.name, paused: a.plan.paused })).collect();
        Ok(Glance { screens, tiles, spins, paused: self.settings()?.paused })
    }

    /// Pause stops everything. On resume, if the album on this screen is paused itself, it is resumed too.
    pub fn halt(&self, display: &str, on: bool) -> Result<()> {
        self.configure(Change { paused: Some(on), ..Default::default() })?;
        let Some(Target::Album(a)) = self.store.wall(display)?.map(|w| w.target).filter(|_| !on) else { return Ok(()) };
        if self.store.album(a)?.schedule.paused { self.plan_album(a, Plan { paused: Some(false), ..Default::default() }).map(drop) } else { Ok(()) }
    }

    /// Rotation never picks this picture again. If `display` is showing it now, it moves on to the next one.
    pub fn ban(&self, image: i64, on: bool, display: Option<&str>) -> Result<()> {
        let mut last = hold(&self.undo);
        // A rotation landing in between would change one picture too many, or pick this one again
        let mut e = hold(&self.engine);
        let set = |on| self.store.set_hidden(image, on).and_then(|_| self.take_in(&[image]));
        let was = self.store.image(image)?.hidden;
        set(on)?;
        let mut steps = vec![Step::Ban(image, was)];
        let wall = display.map_or(Ok(None), |d| self.store.wall(d))?.filter(|w| w.image == image);
        if let Some((d, Target::Album(a))) = wall.map(|w| (w.display, w.target)) {
            match self.hang_album(&mut e, &d, a) {
                Ok(s) => steps.push(s),
                Err(e) => {
                    set(was)?;
                    return Err(e);
                }
            }
        }
        *last = steps;
        Ok(())
    }

    /// Undoes the last `ban`. If something else was done since, only lets the picture show again and leaves that alone.
    pub fn unban(&self, image: i64) -> Result<()> {
        let mut last = hold(&self.undo);
        if matches!(last.first(), Some(Step::Ban(i, false)) if *i == image) {
            return self.revert(&mut last).map(drop);
        }
        self.store.set_hidden(image, false).and_then(|_| self.take_in(&[image])).map(drop)
    }

    pub fn spin_album(&self, id: i64, displays: &[String]) -> Result<()> {
        let mut last = hold(&self.undo);
        let walls = self.store.walls()?;
        let has = |d: &str| walls.iter().any(|w| w.display == d && w.target == Target::Album(id));
        let mut steps = vec![];
        let mut go = || -> Result<()> {
            for d in displays.iter().filter(|d| !has(d)) {
                steps.push(self.hang_album(&mut hold(&self.engine), d, id)?);
            }
            for d in self.desk.displays()?.iter().filter(|d| has(&d.id) && !displays.contains(&d.id)) {
                steps.extend(hold(&self.engine).release(&*self.desk, &d.id)?.map(Step::Wall));
            }
            Ok(())
        };
        let done = go();
        if !steps.is_empty() {
            *last = steps;
        }
        done
    }

    pub(crate) fn fill(&self, into: &[Into]) -> Result<Option<Filled>> {
        let mut out = None;
        for Into { goal, paths } in into {
            let mut found: Vec<(PathBuf, i64)> = {
                let all = self.images.read().unwrap();
                let inside = |p: &Path| paths.iter().any(|q| p.starts_with(q));
                all.iter().filter(|i| inside(&i.path)).map(|i| (i.path.clone(), i.id)).collect()
            };
            found.sort();
            let ids: Vec<i64> = found.into_iter().map(|f| f.1).collect();
            if ids.is_empty() {
                continue;
            }
            out = Some(match *goal {
                Goal::New => Filled { album: self.new_album(&ids, None)?, count: ids.len(), new: true },
                Goal::Old(a) => match self.fill_album(a, &ids) {
                    Ok(count) => Filled { album: a, count, new: false },
                    Err(Error::NotFound(_)) => continue,
                    Err(e) => return Err(e),
                },
            });
        }
        Ok(out)
    }

    pub fn reside(&self, battery: bool, notes: Receiver<Note>, on: &dyn Fn(Option<Fail>)) {
        resident::run(&self.engine, &*self.desk, battery, notes, &Pace::default(), &|r| {
            let (ids, bad) = match r {
                Err(e) => (vec![], Some(e)),
                Ok(all) => {
                    let ids: Vec<i64> = all.iter().filter(|c| c.result.is_ok()).map(|c| c.image).collect();
                    (ids, all.into_iter().find_map(|c| c.result.err()))
                }
            };
            let bad = self.take_in(&ids).err().or(bad);
            on(bad.map(|e: Error| e.into()));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shelf::{End, tests::{Bench, bench}};
    use seren_core::desktop::Desktop;
    use std::{fs, sync::{Mutex, mpsc::channel}, time::Duration};

    fn four() -> (Bench, [i64; 4]) {
        let b = bench();
        for (d, c) in [("left", [90, 90, 30]), ("right", [30, 90, 90])] {
            b.desk.set(d, &b.save(&format!("elsewhere/{d}.jpg"), c)).unwrap();
        }
        let names = ["a.jpg", "b.jpg", "c.jpg", "d.jpg"];
        for (n, c) in names.iter().zip([[200, 30, 30], [30, 200, 30], [30, 30, 200], [200, 200, 30]]) {
            b.save(&format!("pics/{n}"), c);
        }
        b.scan(b.shelf.add(&[b.root.join("pics")], None).unwrap().unwrap());
        let ids = names.map(|n| b.id(n));
        (b, ids)
    }
    impl Bench {
        fn on(&self) -> [Option<i64>; 2] {
            let s = self.shelf.screens().unwrap();
            [s[0].album, s[1].album]
        }
        fn files(&self) -> [PathBuf; 2] {
            ["left", "right"].map(|d| self.desk.current(d).unwrap())
        }
        fn images(&self, a: i64) -> Vec<i64> {
            self.shelf.albums().unwrap().into_iter().find(|x| x.id == a).unwrap().images
        }
    }

    #[test]
    fn a_new_album_can_start_right_away_and_be_undone() {
        let (b, [x, y, z, _]) = four();
        let was = b.files();
        let a = b.shelf.new_album(&[z, x], Some("right")).unwrap();
        assert_eq!((b.on(), b.images(a)), ([None, Some(a)], vec![z, x]));
        assert_eq!(b.files()[0], was[0]);
        assert_ne!(b.files()[1], was[1]);
        assert!(b.shelf.undo().unwrap());
        assert_eq!((b.shelf.albums().unwrap(), b.on(), b.files()), (vec![], [None; 2], was));
        assert!(!b.shelf.undo().unwrap(), "can only be undone once");

        let one = b.shelf.new_album(&[], None).unwrap();
        assert_eq!(b.shelf.new_album(&[], Some("left")).unwrap_err().code(), "empty");
        let two = b.shelf.new_album(&[y], None).unwrap();
        let names: Vec<_> = b.shelf.albums().unwrap().into_iter().map(|a| a.name).collect();
        assert_eq!(names, ["未命名 1", "未命名 2"]);
        assert!(b.shelf.name_album(two, "  Winter ").unwrap(), "from here on it stays, so its undo is gone");
        assert!(!b.shelf.name_album(one, "   ").unwrap());
        assert!(!b.shelf.undo().unwrap());
        let names: Vec<_> = b.shelf.albums().unwrap().into_iter().map(|a| a.name).collect();
        assert_eq!(names, ["未命名 1", "Winter"]);
    }

    #[test]
    fn a_banned_picture_never_comes_up_again_until_it_is_let_back() {
        let (b, [x, y, z, _]) = four();
        let a = b.shelf.new_album(&[x, y, z], Some("right")).unwrap();
        let showing = || b.shelf.screens().unwrap()[1].image.unwrap();
        let bad = showing();
        let was = b.files();
        b.shelf.ban(bad, true, Some("right")).unwrap();
        assert!(showing() != bad && b.shelf.detail(bad).unwrap().banned);
        assert_eq!(b.images(a).len(), 3, "the picture is still in the album");
        for _ in 0..8 {
            b.shelf.next("right").unwrap();
            assert_ne!(showing(), bad);
        }
        b.shelf.ban(bad, false, None).unwrap();
        assert!(!b.shelf.detail(bad).unwrap().banned);
        assert!((0..6).any(|_| (b.shelf.next("right").unwrap(), showing() == bad).1));

        let (now, file) = (showing(), b.files());
        b.shelf.ban(now, true, Some("right")).unwrap();
        assert!(b.shelf.undo().unwrap());
        assert_eq!((b.files(), b.shelf.detail(now).unwrap().banned), (file, false));
        assert_eq!(b.files()[0], was[0], "the other screens did not change");

        let one = b.shelf.new_album(&[x], Some("right")).unwrap();
        assert!(!b.shelf.screens().unwrap()[1].more);
        assert_eq!(b.shelf.ban(x, true, Some("right")).unwrap_err().code(), "empty");
        assert!(!b.shelf.detail(x).unwrap().banned, "with nothing else to change to, it is as if it was never pressed");
        b.shelf.fill_album(one, &[y]).unwrap();
        assert!(b.shelf.screens().unwrap()[1].more);
        b.shelf.thin_album(one, &[x]).unwrap();
        assert!(b.shelf.screens().unwrap()[1].more, "the one on screen has left the album, the remaining one can still be changed to");
    }

    #[test]
    fn letting_a_picture_back_leaves_what_happened_since_alone() {
        let (b, [x, y, z, w]) = four();
        b.shelf.new_album(&[x, y], Some("right")).unwrap();
        let bad = b.shelf.screens().unwrap()[1].image.unwrap();
        b.shelf.ban(bad, true, Some("right")).unwrap();
        let other = b.shelf.new_album(&[z, w], None).unwrap();
        let files = b.files();
        b.shelf.unban(bad).unwrap();
        assert!(!b.shelf.detail(bad).unwrap().banned);
        assert_eq!((b.images(other).len(), b.files()), (2, files));
        assert!(b.shelf.undo().unwrap(), "what was done afterwards can still be undone");
        assert_eq!(b.shelf.albums().unwrap().len(), 1);
        b.shelf.ban(bad, true, None).unwrap();
        b.shelf.ban(bad, false, None).unwrap();
        b.shelf.unban(bad).unwrap();
        assert!(!b.shelf.detail(bad).unwrap().banned, "another window already let it back, don't take that away again");
    }

    #[test]
    fn pausing_stops_everything_and_going_on_starts_this_screen() {
        let (b, [x, y, z, w]) = four();
        let (a, c) = (b.shelf.new_album(&[x, y], Some("left")).unwrap(), b.shelf.new_album(&[z, w], Some("right")).unwrap());
        let paused = || {
            let g = b.shelf.glance().unwrap();
            (g.paused, g.spins[&a].paused, g.spins[&c].paused)
        };
        assert_eq!((paused(), b.shelf.glance().unwrap().tiles.len()), ((false, false, false), 2));
        b.shelf.halt("left", true).unwrap();
        assert_eq!(paused(), (true, false, false));
        for id in [a, c] {
            b.shelf.plan_album(id, Plan { paused: Some(true), ..Default::default() }).unwrap();
        }
        b.shelf.halt("left", false).unwrap();
        assert_eq!(paused(), (false, false, true));
    }

    #[test]
    fn filling_thinning_and_ordering_can_be_undone() {
        let (b, [x, y, z, w]) = four();
        let a = b.shelf.new_album(&[x, y], None).unwrap();
        assert_eq!(b.shelf.fill_album(a, &[y, z, w]).unwrap(), 2);
        assert_eq!(b.images(a), [x, y, z, w]);
        assert_eq!(b.shelf.fill_album(a, &[y]).unwrap(), 0);
        assert!(b.shelf.undo().unwrap(), "the call that added nothing does not count");
        assert_eq!(b.images(a), [x, y]);
        b.shelf.fill_album(a, &[z, w]).unwrap();
        b.shelf.order_album(a, &[w, x, z, y]).unwrap();
        assert_eq!(b.images(a), [w, x, z, y]);
        b.shelf.thin_album(a, &[x, z]).unwrap();
        assert_eq!(b.images(a), [w, y]);
        b.shelf.undo().unwrap();
        assert_eq!(b.images(a), [w, x, z, y]);

        fs::rename(b.root.join("pics/c.jpg"), b.root.join("c.jpg")).unwrap();
        b.scan(b.shelf.add(&[b.root.join("pics")], None).unwrap().unwrap());
        assert_eq!(b.images(a), [w, x, y]);
        b.shelf.order_album(a, &[y, x, w]).unwrap();
        assert_eq!(b.shelf.store.album_images(a).unwrap(), [y, x, z, w]);
        assert_eq!(b.shelf.fill_album(-1, &[x]).unwrap_err().code(), "not-found");
    }

    #[test]
    fn an_album_moves_between_screens_and_leaves_its_picture_behind() {
        let (b, all) = four();
        let was = b.files();
        let a = b.shelf.new_album(&all, None).unwrap();
        let s = |d: &[&str]| b.shelf.spin_album(a, &d.iter().map(|d| d.to_string()).collect::<Vec<_>>());
        s(&["left", "right"]).unwrap();
        assert_eq!(b.on(), [Some(a); 2]);
        b.shelf.undo().unwrap();
        assert_eq!((b.on(), b.files()), ([None; 2], was), "both screens are undone together");

        s(&["left"]).unwrap();
        let left = b.files()[0].clone();
        s(&["right"]).unwrap();
        assert_eq!((b.on(), &b.files()[0]), ([None, Some(a)], &left));
        b.shelf.undo().unwrap();
        assert_eq!(b.on(), [Some(a), None]);

        b.shelf.drop_album(a).unwrap();
        assert_eq!((b.shelf.albums().unwrap(), b.on(), &b.files()[0]), (vec![], [None; 2], &left));
        b.shelf.undo().unwrap();
        assert_eq!((b.images(a), b.on(), &b.files()[0]), (all.to_vec(), [Some(a), None], &left));
    }

    #[test]
    fn dropped_files_land_in_the_album_after_reading() {
        let (b, [x, ..]) = four();
        let end = |goal, p: &[PathBuf]| {
            let last = b.scan(b.shelf.add(p, Some(goal)).unwrap().unwrap()).pop().unwrap();
            assert!(matches!(last.end, Some(End::Done(_))));
            last.filled
        };
        let new = b.save("new/summer/e.jpg", [250, 250, 250]);
        let a = end(Goal::New, &[b.root.join("new")]).unwrap();
        assert_eq!((a.count, a.new, b.images(a.album)), (1, true, vec![b.id("e.jpg")]));
        let old = [b.root.join("pics/a.jpg"), new];
        assert_eq!(end(Goal::Old(a.album), &old), Some(Filled { album: a.album, count: 1, new: false }));
        assert_eq!(end(Goal::Old(a.album), &old).unwrap().count, 0);
        assert_eq!(b.images(a.album), [b.id("e.jpg"), x]);
        assert_eq!(b.scan(b.shelf.add(&old, None).unwrap().unwrap()).pop().unwrap().filled, None);
    }

    #[test]
    fn an_album_deleted_while_reading_does_not_hold_up_the_others() {
        let (b, [x, y, ..]) = four();
        let (gone, kept) = (b.shelf.new_album(&[], None).unwrap(), b.shelf.new_album(&[y], None).unwrap());
        let a = [b.root.join("pics/a.jpg")];
        let mut job = b.shelf.add(&a, Some(Goal::Old(gone))).unwrap().unwrap();
        job.into.extend(b.shelf.add(&a, Some(Goal::Old(kept))).unwrap().unwrap().into);
        b.shelf.drop_album(gone).unwrap();
        let last = b.scan(job).pop().unwrap();
        assert_eq!(last.filled, Some(Filled { album: kept, count: 1, new: false }));
        assert_eq!(b.images(kept), [y, x]);
    }

    #[test]
    fn sorting_waits_for_a_change_in_progress() {
        let (b, [x, y, z, w]) = four();
        let a = b.shelf.new_album(&[x, y], None).unwrap();
        std::thread::scope(|s| {
            let adding = hold(&b.shelf.undo);
            s.spawn(|| b.shelf.order_album(a, &[y, x]).unwrap());
            std::thread::sleep(Duration::from_millis(100));
            assert_eq!(b.images(a), [x, y]);
            b.shelf.store.add_to_album(a, &[z, w]).unwrap();
            drop(adding);
        });
        assert_eq!(b.images(a), [y, z, w, x], "the new ones stay behind the picture they followed");
    }

    #[test]
    fn the_next_picture_only_changes_that_display() {
        let (b, all) = four();
        let a = b.shelf.new_album(&all, None).unwrap();
        b.shelf.spin_album(a, &["left".into(), "right".into()]).unwrap();
        let now = || ["left", "right"].map(|d| b.desk.current(d).unwrap());
        let was = now();
        b.shelf.next("left").unwrap();
        assert!(now()[0] != was[0] && now()[1] == was[1]);
        assert!(b.shelf.screens().unwrap().iter().all(|s| s.album == Some(a)));
        assert!(b.shelf.undo().unwrap());
        assert_eq!(now(), was);
        b.shelf.hang("left", all[0]).unwrap();
        assert_eq!(b.shelf.next("left").unwrap_err().code(), "not-found");
    }

    #[test]
    fn one_picture_on_two_displays_is_listed_once() {
        let (b, [x, ..]) = four();
        let n = b.shelf.tiles().len();
        assert_eq!(b.shelf.take_in(&[x, x]).unwrap().len(), 1);
        assert_eq!(b.shelf.tiles().len(), n);
    }

    #[test]
    fn undo_says_so_when_the_system_never_told_the_original() {
        let (b, all) = four();
        b.desk.0.lock().unwrap().remove("left");
        b.shelf.new_album(&all, Some("left")).unwrap();
        assert_eq!(b.shelf.undo().unwrap_err().code(), "original");
        assert_eq!((b.shelf.albums().unwrap(), b.on()), (vec![], [None; 2]), "the rest is still undone");
        assert!(!b.shelf.undo().unwrap(), "it does not get stuck on this step");
    }

    #[test]
    fn rotation_goes_on_by_itself_and_tells_the_window() {
        let (b, all) = four();
        let a = b.shelf.new_album(&all, Some("left")).unwrap();
        b.shelf.plan_album(a, Plan { every: Some(Every::Hour), shuffle: Some(false), night_dark: Some(false), paused: None }).unwrap();
        b.shelf.plan_album(a, Plan { paused: Some(true), ..Default::default() }).unwrap();
        assert_eq!(b.shelf.store.album(a).unwrap().schedule, Schedule { every: Every::Hour, shuffle: false, night_dark: false, paused: true }, "what was not mentioned stays");
        let was = b.files();
        let (tx, rx) = channel();
        let heard = Mutex::new(vec![]);
        std::thread::scope(|s| {
            s.spawn(|| b.shelf.reside(false, rx, &|bad| heard.lock().unwrap().push(bad.is_none())));
            let hour = b.shelf.store.album(a).unwrap().turned.unwrap() - jiff::ToSpan::hours(2);
            b.shelf.store.turned(a, &b.shelf.store.round(a).unwrap(), hour).unwrap();
            tx.send(Note::Changed).unwrap();
            std::thread::sleep(Duration::from_millis(300));
            assert_eq!(b.files(), was, "nothing changes while paused");
            b.shelf.plan_album(a, Plan { paused: Some(false), ..Default::default() }).unwrap();
            tx.send(Note::Changed).unwrap();
            for _ in 0..50 {
                std::thread::sleep(Duration::from_millis(100));
                if !heard.lock().unwrap().is_empty() {
                    break;
                }
            }
            tx.send(Note::Stop).unwrap();
        });
        assert_eq!(*heard.lock().unwrap(), [true]);
        assert_ne!(b.files()[0], was[0]);
        assert_eq!(b.files()[1], was[1]);
        assert_eq!(b.on(), [Some(a), None]);
    }
}

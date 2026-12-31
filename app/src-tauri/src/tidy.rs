use crate::shelf::{Fail, Shelf, Step, hold, short};
use seren_core::{
    Error, Result, display, duplicates,
    engine::Trashed,
    import,
    store::Image,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

#[derive(Debug, Serialize)]
pub struct Tidy {
    pub twins: Vec<Vec<i64>>,
    pub small: Vec<Small>,
    /// The screen where the small pictures look best; it is used as their frame.
    pub frame: Option<String>,
    pub lost: Vec<Lost>,
    pub about: HashMap<i64, About>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Small {
    pub id: i64,
    pub scale: f64,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct About {
    pub folder: String,
    pub bytes: u64,
    pub added: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum What {
    Folder(i64),
    Image(i64),
}

#[derive(Debug, Serialize)]
pub struct Lost {
    pub what: What,
    pub name: String,
    pub place: String,
    pub unplugged: bool,
    pub count: usize,
    pub hash: String,
}

/// Several versions of one picture, or several that are too small (`keep` is empty then).
#[derive(Debug, Deserialize)]
pub struct Pile {
    pub keep: Vec<i64>,
    pub out: Vec<i64>,
}

#[derive(Debug, Serialize)]
pub struct Tossed {
    pub done: usize,
    pub failed: usize,
    pub why: Option<Fail>,
}

impl Shelf {
    pub fn tidy(&self) -> Result<Tidy> {
        let (all, folders) = (self.store.images()?, self.store.folders()?);
        let offline = |f: Option<i64>| f.and_then(|id| folders.iter().find(|f| f.id == id && !f.online));
        let (here, away): (Vec<Image>, Vec<Image>) = all.into_iter().partition(|i| !i.missing && offline(i.folder).is_none());

        let twins: Vec<Vec<i64>> = duplicates::find(&here, &self.store.kept()?).into_iter().map(|g| g.images).collect();
        let paired: HashSet<i64> = twins.iter().flatten().copied().collect();
        let of = |i: &Image| About { folder: short(i.path.parent().unwrap_or(Path::new(""))), bytes: i.bytes, added: i.added.as_millisecond() };
        let about = here.iter().filter(|i| paired.contains(&i.id)).map(|i| (i.id, of(i))).collect();

        let screens = self.desk.displays()?;
        let fits = here.iter().map(|i| (i.id, screens.iter().map(|d| display::fit((i.width, i.height), d, i.focus)).collect::<Vec<_>>()));
        let soft: Vec<_> = fits.filter(|(_, f)| !f.is_empty() && f.iter().all(|f| f.soft())).collect();
        let total = |n: usize| soft.iter().map(|(_, f)| f[n].scale).sum::<f64>();
        let frame = (0..screens.len()).min_by(|a, b| total(*a).total_cmp(&total(*b)));
        let mut small: Vec<Small> = frame.map_or(vec![], |n| soft.iter().map(|(id, f)| Small { id: *id, scale: f[n].scale }).collect());
        small.sort_by(|a, b| b.scale.total_cmp(&a.scale));

        let mut lost = vec![];
        for f in folders.iter().filter(|f| !f.online) {
            let mut inside = away.iter().filter(|i| i.folder == Some(f.id));
            let Some(first) = inside.next() else { continue };
            lost.push(Lost {
                what: What::Folder(f.id),
                name: f.path.file_name().unwrap_or(f.path.as_os_str()).to_string_lossy().into(),
                place: short(f.path.parent().unwrap_or(Path::new(""))),
                unplugged: import::unplugged(&f.path),
                count: 1 + inside.count(),
                hash: first.hash.clone(),
            });
        }
        lost.extend(away.iter().filter(|i| offline(i.folder).is_none()).map(|i| Lost {
            what: What::Image(i.id),
            name: i.name(),
            place: short(i.path.parent().unwrap_or(Path::new(""))),
            unplugged: false,
            count: 1,
            hash: i.hash.clone(),
        }));
        Ok(Tidy { twins, small, frame: frame.map(|n| screens[n].id.clone()), lost, about })
    }

    pub fn keep_both(&self, images: &[i64]) -> Result<()> {
        let mut last = hold(&self.undo);
        *last = vec![Step::Both(self.store.keep_both(images)?)];
        Ok(())
    }

    pub fn toss(&self, piles: &[Pile]) -> Result<Tossed> {
        let mut last = hold(&self.undo);
        // If the kept one has gone missing, trashing the other versions would leave none
        let lost = |p: &Pile| p.keep.first().and_then(|k| self.store.image(*k).map_or_else(Some, |i| (!i.path.is_file()).then_some(Error::Missing(i.path))));
        let (safe, risky): (Vec<&Pile>, Vec<&Pile>) = piles.iter().partition(|p| lost(p).is_none());
        let out: Vec<i64> = safe.iter().flat_map(|p| p.out.iter().copied()).collect();
        let albums = self.store.albums()?.into_iter().map(|a| Ok((a.id, self.store.album_images(a.id)?))).collect::<Result<Vec<_>>>()?;
        let (done, mut failed) = hold(&self.engine).trash(&*self.desk, &*self.bin, &out);
        let why = risky.first().and_then(|p| lost(p)).or_else(|| failed.pop().map(|f| f.1));
        let tossed = Tossed { done: done.len(), failed: piles.iter().map(|p| p.out.len()).sum::<usize>() - done.len(), why: why.map(Fail::from) };
        if done.is_empty() {
            return Ok(tossed);
        }
        let mut steps = vec![];
        let rest = self.stand_in(&safe, &done, albums, &mut steps);
        steps.push(Step::Trash(done));
        *last = steps;
        self.reload()?;
        rest.map(|_| tossed)
    }

    /// A trashed picture that is in an album is replaced by the kept one.
    fn stand_in(&self, piles: &[&Pile], done: &[Trashed], albums: Vec<(i64, Vec<i64>)>, steps: &mut Vec<Step>) -> Result<()> {
        let instead: HashMap<i64, i64> = done
            .iter()
            .map(|t| t.taken.image.id)
            .filter_map(|id| Some((id, *piles.iter().find(|p| p.out.contains(&id))?.keep.first()?)))
            .collect();
        for (album, was) in albums.into_iter().filter(|(_, l)| l.iter().any(|i| instead.contains_key(i))) {
            let mut seen = HashSet::new();
            let now: Vec<i64> = was.iter().map(|i| *instead.get(i).unwrap_or(i)).filter(|i| seen.insert(*i)).collect();
            self.store.set_album_images(album, &now)?;
            steps.push(Step::List(album, was));
        }
        for p in piles.iter().filter(|p| p.keep.len() > 1) {
            steps.push(Step::Both(self.store.keep_both(&p.keep)?));
        }
        Ok(())
    }

    pub fn relink(&self, what: What, to: &Path) -> Result<usize> {
        let mut last = hold(&self.undo);
        let to: PathBuf = to.canonicalize().map(crate::shelf::plain).map_err(|_| Error::Missing(to.into()))?;
        let (folder, was) = match what {
            What::Image(id) => (None, import::relink(self.store, &self.store.image(id)?.path, &to)?),
            What::Folder(id) => {
                let f = self.folder(id)?;
                self.store.move_folder(id, &to)?;
                match import::relink(self.store, &f.path, &to) {
                    Ok(was) => (Some(f), was),
                    Err(e) => {
                        self.store.move_folder(id, &f.path)?;
                        return Err(e);
                    }
                }
            }
        };
        if let Some(f) = &folder {
            self.store.set_online(f.id, true)?;
        }
        let n = was.len();
        *last = vec![Step::Place(folder, was)];
        self.reload()?;
        Ok(n)
    }

    pub fn forget(&self, what: What) -> Result<usize> {
        let mut last = hold(&self.undo);
        let (folder, taken) = match what {
            What::Image(id) => (None, self.store.remove_images(&[id])?),
            What::Folder(id) => (Some(self.folder(id)?), self.store.remove_folder(id)?),
        };
        let n = taken.len();
        *last = vec![Step::Taken(folder, taken)];
        self.reload()?;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shelf::{Job, tests::{Bench, bench}};
    use image::{Rgb, RgbImage, imageops};
    use seren_core::desktop::Desktop;
    use std::fs;

    fn paint(seed: u32, w: u32, h: u32) -> RgbImage {
        let c = |k: u32| (40 + (seed * 67 + k * 91) % 170) as f32;
        let big = RgbImage::from_fn(384, 216, |x, y| {
            let (u, v) = (x as f32 / 384.0, y as f32 / 216.0);
            let bump = 1.0 - ((u - 0.2 - 0.1 * (seed % 6) as f32).powi(2) + (v - 0.5).powi(2)).sqrt().min(1.0);
            Rgb([c(0) * u + 60.0 * bump, c(1) * v + 40.0 * bump, c(2) * (1.0 - u) + 20.0 * bump].map(|v| v as u8))
        });
        imageops::resize(&big, w, h, imageops::FilterType::Triangle)
    }
    impl Bench {
        fn draw(&self, name: &str, seed: u32, w: u32, h: u32) -> PathBuf {
            let p = self.root.join(name);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            paint(seed, w, h).save(&p).unwrap();
            p
        }
        fn read(&self, dir: &str) {
            self.scan(self.shelf.add(&[self.root.join(dir)], None).unwrap().unwrap());
        }
        fn list(&self, a: i64) -> Vec<i64> {
            self.shelf.store.album_images(a).unwrap()
        }
    }
    /// Three versions, one big enough and one too small.
    fn five() -> (Bench, [i64; 5]) {
        let b = bench();
        let names = ["large.png", "medium.png", "small.png", "big-enough.png", "tiny.png"];
        for (n, (seed, w)) in names.iter().zip([(1, 1920), (1, 1280), (1, 640), (4, 1920), (9, 960)]) {
            b.draw(&format!("pics/{n}"), seed, w, w * 9 / 16);
        }
        b.read("pics");
        let ids = names.map(|n| b.id(n));
        (b, ids)
    }

    #[test]
    fn it_finds_versions_small_pictures_and_lost_files() {
        let (b, [big, mid, small, _, tiny]) = five();
        let t = b.shelf.tidy().unwrap();
        assert_eq!(t.twins, [[big, mid, small]]);
        assert_eq!(t.small.iter().map(|s| s.id).collect::<Vec<_>>(), [small, tiny, mid], "the blurriest comes first");
        assert!((t.small[0].scale - 3.0).abs() < 1e-9 && t.frame.is_some() && t.lost.is_empty());
        assert!(t.about.len() == 3 && t.about[&big].folder.ends_with("pics") && t.about[&big].bytes > t.about[&small].bytes);

        fs::remove_file(b.root.join("pics/large.png")).unwrap();
        b.draw("drive/wallpapers/x.png", 2, 960, 540);
        b.draw("drive/wallpapers/y.png", 1, 1600, 900);
        b.read("drive/wallpapers");
        fs::rename(b.root.join("drive"), b.root.join("unplugged")).unwrap();
        b.scan(Job::default());
        let t = b.shelf.tidy().unwrap();
        assert_eq!(t.twins, [[mid, small]], "files out of reach are not compared");
        assert_eq!(t.small.len(), 3);
        let lost: Vec<_> = t.lost.iter().map(|l| (l.name.as_str(), l.count, l.unplugged)).collect();
        assert_eq!(lost, [("wallpapers", 2, true), ("large.png", 1, false)]);
        assert_eq!(t.lost[1].what, What::Image(big));
    }

    #[test]
    fn the_kept_version_takes_the_place_of_the_others_in_albums() {
        let (b, [big, mid, small, fine, tiny]) = five();
        let one = b.shelf.new_album(&[fine, small, tiny], None).unwrap();
        let two = b.shelf.new_album(&[mid, small, big], None).unwrap();
        b.shelf.hang("left", small).unwrap();
        let was = b.shelf.store.images().unwrap();

        let r = b.shelf.toss(&[Pile { keep: vec![big, mid], out: vec![small] }, Pile { keep: vec![], out: vec![tiny] }]).unwrap();
        assert_eq!((r.done, r.failed), (2, 0));
        assert!(b.root.join("trash/small.png").exists() && !b.root.join("pics/small.png").exists());
        assert_eq!((b.list(one), b.list(two)), (vec![fine, big], vec![mid, big]));
        assert!(b.desk.current("left").unwrap().exists(), "the desktop must not go blank");
        let t = b.shelf.tidy().unwrap();
        assert!(t.twins.is_empty() && t.small.len() == 1);

        assert!(b.shelf.undo().unwrap());
        assert_eq!((b.list(one), b.list(two)), (vec![fine, small, tiny], vec![mid, small, big]));
        assert_eq!((b.shelf.store.images().unwrap(), b.shelf.tiles().len()), (was, 5));
        assert_eq!(b.shelf.tidy().unwrap().twins, [[big, mid, small]]);
        assert!(!b.shelf.undo().unwrap());
    }

    #[test]
    fn what_cannot_be_tossed_or_fetched_is_reported_and_the_rest_goes_on() {
        let (b, [big, mid, small, fine, tiny]) = five();
        let a = b.shelf.new_album(&[small], None).unwrap();
        fs::remove_file(b.root.join("pics/small.png")).unwrap();
        let r = b.shelf.toss(&[Pile { keep: vec![big], out: vec![small] }]).unwrap();
        assert_eq!((r.done, r.failed, r.why.unwrap().code), (0, 1, "missing"));
        assert_eq!(b.list(a), [small]);
        assert!(b.shelf.undo().unwrap(), "nothing was trashed, so undo still takes back the thing before");
        assert!(b.shelf.albums().unwrap().is_empty());

        let r = b.shelf.toss(&[Pile { keep: vec![], out: vec![mid, small, fine, tiny] }]).unwrap();
        assert_eq!((r.done, r.failed), (3, 1));
        fs::remove_file(b.root.join("trash/medium.png")).unwrap();
        fs::write(b.root.join("pics/tiny.png"), "someone else's file").unwrap();
        assert_eq!(b.shelf.undo().unwrap_err().code(), "taken");
        assert!(b.root.join("pics/big-enough.png").exists() && b.shelf.tiles().iter().any(|t| t.id == fine));
        fs::remove_file(b.root.join("pics/tiny.png")).unwrap();
        assert!(b.shelf.undo().unwrap(), "once the place is free, undoing again brings it back");
        assert!(b.root.join("pics/tiny.png").exists());

        b.shelf.toss(&[Pile { keep: vec![], out: vec![fine, tiny] }]).unwrap();
        fs::remove_file(b.root.join("trash/big-enough.png")).unwrap();
        assert_eq!(b.shelf.undo().unwrap_err().code(), "missing");
        assert!(b.shelf.tiles().iter().any(|t| t.id == tiny));
        assert!(!b.shelf.undo().unwrap(), "it does not get stuck on this step");
    }

    #[test]
    fn the_last_copy_is_never_tossed() {
        let (b, [big, mid, small, _, tiny]) = five();
        fs::remove_file(b.root.join("pics/large.png")).unwrap();
        let r = b.shelf.toss(&[Pile { keep: vec![big], out: vec![mid, small] }, Pile { keep: vec![], out: vec![tiny] }]).unwrap();
        assert_eq!((r.done, r.failed, r.why.unwrap().code), (1, 2, "missing"));
        assert!(b.root.join("pics/medium.png").exists() && b.root.join("pics/small.png").exists());
        assert!(b.shelf.undo().unwrap() && b.root.join("pics/tiny.png").exists());
    }

    #[test]
    fn a_folder_that_took_the_name_of_a_picture_is_never_tossed() {
        let (b, [big, mid, _, _, tiny]) = five();
        for n in ["large.png", "tiny.png"] {
            let p = b.root.join("pics").join(n);
            fs::remove_file(&p).unwrap();
            fs::create_dir(&p).unwrap();
            fs::write(p.join("diary.txt"), "someone else's file").unwrap();
        }
        let r = b.shelf.toss(&[Pile { keep: vec![], out: vec![tiny] }, Pile { keep: vec![big], out: vec![mid] }]).unwrap();
        assert_eq!((r.done, r.failed, r.why.unwrap().code), (0, 2, "missing"));
        assert!(b.root.join("pics/tiny.png/diary.txt").exists() && b.root.join("pics/medium.png").exists());
        b.scan(Job::default());
        assert_eq!((b.shelf.tidy().unwrap().lost.len(), b.shelf.tiles().len()), (2, 3));
    }

    #[test]
    fn keeping_both_is_remembered_until_undone() {
        let (b, [big, mid, small, ..]) = five();
        b.shelf.keep_both(&[big, mid, small]).unwrap();
        assert!(b.shelf.tidy().unwrap().twins.is_empty());
        assert!(b.shelf.undo().unwrap());
        assert_eq!(b.shelf.tidy().unwrap().twins, [[big, mid, small]]);
    }

    #[test]
    fn lost_files_can_be_found_again_or_forgotten() {
        let (b, [big, mid, ..]) = five();
        let a = b.shelf.new_album(&[mid, big], None).unwrap();
        fs::create_dir_all(b.root.join("new")).unwrap();
        for n in ["large.png", "medium.png"] {
            fs::rename(b.root.join("pics").join(n), b.root.join("new").join(n)).unwrap();
        }
        b.scan(Job::default());
        assert_eq!((b.shelf.tidy().unwrap().lost.len(), b.shelf.tiles().len()), (2, 3));
        assert_eq!(b.shelf.relink(What::Image(big), &b.root.join("new/medium.png")).unwrap_err().code(), "other");
        assert_eq!(b.shelf.relink(What::Image(big), &b.root.join("new/none.png")).unwrap_err().code(), "missing");
        assert_eq!(b.shelf.relink(What::Image(big), &b.root.join("new/large.png")).unwrap(), 2);
        assert_eq!((b.shelf.tidy().unwrap().lost.len(), b.shelf.tiles().len()), (0, 5));
        assert!(b.shelf.undo().unwrap());
        assert_eq!((b.shelf.tidy().unwrap().lost.len(), b.shelf.tiles().len()), (2, 3));

        assert_eq!(b.shelf.forget(What::Image(big)).unwrap(), 1);
        assert_eq!((b.shelf.tidy().unwrap().lost.len(), b.list(a)), (1, vec![mid]));
        assert!(b.shelf.undo().unwrap());
        assert_eq!((b.shelf.tidy().unwrap().lost.len(), b.list(a)), (2, vec![mid, big]));
    }

    #[test]
    fn a_lost_folder_is_one_line_and_moves_or_leaves_as_a_whole() {
        let (b, ids) = five();
        let f = b.shelf.folders().unwrap();
        let a = b.shelf.new_album(&ids, None).unwrap();
        fs::rename(b.root.join("pics"), b.root.join("renamed")).unwrap();
        fs::create_dir_all(b.root.join("empty")).unwrap();
        b.scan(Job::default());
        let state = || (b.shelf.folders().unwrap(), b.shelf.store.images().unwrap(), b.list(a));
        let was = state();
        let what = b.shelf.tidy().unwrap().lost.iter().map(|l| (l.what, l.count, l.unplugged)).collect::<Vec<_>>();
        assert_eq!(what, [(What::Folder(f[0].id), 5, false)]);
        let what = what[0].0;

        assert_eq!(b.shelf.relink(what, &b.root.join("empty")).unwrap_err().code(), "other");
        assert_eq!(state(), was);
        assert_eq!(b.shelf.relink(what, &b.root.join("renamed")).unwrap(), 5);
        b.scan(Job::default());
        assert_eq!((b.shelf.tidy().unwrap().lost.len(), b.shelf.tiles().len()), (0, 5));
        assert!(b.shelf.folders().unwrap()[0].path.ends_with("renamed"));
        assert!(b.shelf.undo().unwrap());
        assert_eq!(state(), was);

        assert_eq!(b.shelf.forget(what).unwrap(), 5);
        assert_eq!((b.shelf.folders().unwrap().len(), b.list(a).len(), b.shelf.tidy().unwrap().lost.len()), (0, 0, 0));
        assert!(b.shelf.undo().unwrap());
        assert_eq!(state(), was);
    }
}

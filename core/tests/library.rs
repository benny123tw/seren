use image::{ImageFormat, Rgb, RgbImage, imageops};
use jiff::{Timestamp, ToSpan};
use seren_core::{
    color::Tone,
    duplicates,
    import::{self, Control, Event, Options, Summary},
    render,
    rotate::{Every, Round, Schedule},
    search::{Filter, Hue, Sort, near as near_to, search},
    store::{Skip, Store, Target, Wall},
};
use std::{fs, path::{Path, PathBuf}, sync::Mutex};

struct Lab {
    _tmp: tempfile::TempDir,
    pics: PathBuf,
    store: Store,
}

fn lab() -> Lab {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let pics = root.join("圖 片"); // Chinese on purpose: a non-English path
    fs::create_dir_all(&pics).unwrap();
    let store = Store::open(&root.join("lib")).unwrap();
    Lab { pics, store, _tmp: tmp }
}

#[test]
fn a_library_from_the_first_version_still_opens() {
    let l = lab();
    l.add(&[l.save("a.png", &photo(1, 400, 300))]);
    let (dir, was) = (l.store.dir().to_path_buf(), l.store.images().unwrap());
    let db = rusqlite::Connection::open(dir.join("library.sqlite")).unwrap();
    db.execute_batch("ALTER TABLE shown RENAME TO old_shown; ALTER TABLE owed RENAME TO old_owed; ALTER TABLE image DROP COLUMN seconds; PRAGMA user_version=1").unwrap();
    for _ in 0..2 {
        assert_eq!(Store::open(&dir).unwrap().images().unwrap(), was);
    }
}

#[test]
fn an_upgrade_changes_nothing_and_leaves_a_copy_for_the_older_version() {
    let l = lab();
    l.add(&[l.save("a.png", &photo(1, 400, 300)), l.save("b.png", &photo(2, 400, 300))]);
    let (dir, images) = (l.store.dir().to_path_buf(), l.store.images().unwrap());
    let album = l.store.create_album("album", &[images[1].id, images[0].id]).unwrap();
    let wall = Wall { display: "A".into(), target: Target::Album(album), image: images[0].id, file: images[0].path.clone(), changed: images[0].added };
    l.store.set_wall(&wall).unwrap();
    let old = |p: &Path| {
        let db = rusqlite::Connection::open(p).unwrap();
        let version: u32 = db.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        let names = db.prepare("SELECT path FROM image ORDER BY id").unwrap().query_map([], |r| r.get::<_, String>(0)).unwrap().map(|r| PathBuf::from(r.unwrap())).collect::<Vec<_>>();
        (version, names, db.prepare("SELECT seconds FROM image").is_ok())
    };
    assert!(!dir.join("library-2.sqlite").exists(), "a new library has nothing to keep");
    rusqlite::Connection::open(dir.join("library.sqlite")).unwrap().execute_batch("ALTER TABLE image DROP COLUMN seconds; PRAGMA user_version=2").unwrap();
    // One is there already if an earlier upgrade did not finish
    fs::write(dir.join("library-2.sqlite"), "half a copy").unwrap();
    fs::write(dir.join("library-2.tmp"), "half a copy").unwrap();

    for _ in 0..2 {
        let s = Store::open(&dir).unwrap();
        assert_eq!((s.images().unwrap(), s.walls().unwrap()), (images.clone(), vec![wall.clone()]));
        assert_eq!(s.album_images(album).unwrap(), [images[1].id, images[0].id]);
    }
    let names: Vec<PathBuf> = images.iter().map(|i| i.path.clone()).collect();
    assert_eq!(old(&dir.join("library.sqlite")), (3, names.clone(), true));
    assert_eq!(old(&dir.join("library-2.sqlite")), (2, names, false));

    rusqlite::Connection::open(dir.join("library.sqlite")).unwrap().execute_batch("PRAGMA user_version=4").unwrap();
    assert_eq!(Store::open(&dir).err().unwrap().code(), "not-found", "one from a newer version is left alone");
}

fn photo(seed: u32, w: u32, h: u32) -> RgbImage {
    let mut r = fastrand::Rng::with_seed(seed as u64);
    let blobs: Vec<_> = (0..8).map(|_| (r.f32(), r.f32(), 0.1 + r.f32() * 0.25, [r.u8(..), r.u8(..), r.u8(..)])).collect();
    let base = [r.u8(..), r.u8(..), r.u8(..)];
    RgbImage::from_fn(w, h, |x, y| {
        let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
        let mut c = base.map(|c| c as f32 * (0.6 + 0.4 * v));
        for (bx, by, br, bc) in &blobs {
            let k = (1.0 - ((u - bx).powi(2) + (v - by).powi(2)).sqrt() / br).clamp(0.0, 1.0);
            c = std::array::from_fn(|i| c[i] * (1.0 - k) + bc[i] as f32 * k);
        }
        Rgb(c.map(|c| c as u8))
    })
}
fn flat(c: [u8; 3]) -> RgbImage {
    RgbImage::from_pixel(400, 250, Rgb(c))
}

impl Lab {
    fn save(&self, name: &str, img: &RgbImage) -> PathBuf {
        let p = self.pics.join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        img.save(&p).unwrap();
        p
    }
    fn scan(&self) -> Summary {
        self.add(&[])
    }
    fn add(&self, files: &[PathBuf]) -> Summary {
        import::run(&self.store, files, &Options { threads: 4 }, &Control::default(), &|_| {}).unwrap()
    }
    fn id(&self, p: &Path) -> i64 {
        self.store.images().unwrap().into_iter().find(|i| i.path == p).unwrap_or_else(|| panic!("{p:?} is not in the library")).id
    }
}

#[test]
fn a_folder_is_read_once_and_only_changes_are_read_again() {
    let l = lab();
    let a = l.save("a.png", &photo(1, 800, 500));
    l.save("deep/er/b.jpg", &photo(2, 500, 800));
    l.save(".hidden/c.png", &photo(3, 400, 300));
    l.save("Photos.photoslibrary/d.png", &photo(4, 400, 300));
    fs::write(l.pics.join("notes.txt"), "not a picture").unwrap();
    fs::write(l.pics.join("broken.jpg"), b"\xff\xd8\xff\xe0 broken").unwrap();
    l.store.add_folder(&l.pics, 0).unwrap();

    let s = l.scan();
    assert_eq!((s.added, s.failed, s.stopped), (2, 1, false), "{s:?}");
    let i = l.store.image(l.id(&a)).unwrap();
    assert_eq!((i.width, i.height, i.name()), (800, 500, "a.png".into()));
    for (tier, h) in [(128, 128), (320, 320), (640, 500)] {
        assert_eq!(image::image_dimensions(l.store.thumb(&i.hash, tier)).unwrap().1, h, "thumbnails are not scaled up");
    }

    assert_eq!(l.scan(), Summary::default());

    l.save("a.png", &photo(9, 640, 480));
    let s = l.scan();
    assert_eq!((s.added, s.updated), (0, 1), "{s:?}");
    assert_eq!(l.store.image(i.id).unwrap().width, 640);
}

#[test]
fn moved_files_keep_their_history() {
    let l = lab();
    let a = l.save("a.png", &photo(1, 400, 300));
    l.store.add_folder(&l.pics, 0).unwrap();
    l.scan();
    let id = l.id(&a);
    let album = l.store.create_album("album", &[id]).unwrap();
    l.store.mark_used(id, Timestamp::now()).unwrap();

    let b = l.pics.join("new-name.png");
    fs::rename(&a, &b).unwrap();
    let s = l.scan();
    assert_eq!((s.moved, s.added), (1, 0), "{s:?}");
    let i = l.store.image(id).unwrap();
    assert_eq!((i.path, i.used, i.missing), (b.clone(), 1, false));
    assert_eq!(l.store.album_images(album).unwrap(), [id]);

    fs::copy(&b, l.pics.join("copy.png")).unwrap();
    assert_eq!(l.scan().added, 1);
}

#[test]
fn a_deleted_album_comes_back_whole() {
    let l = lab();
    let files = [1u8, 2, 3].map(|n| l.save(&format!("{n}.png"), &photo(n.into(), 400, 300)));
    l.store.add_folder(&l.pics, 0).unwrap();
    l.scan();
    let [x, y, z] = files.each_ref().map(|f| l.id(f));
    let a = l.store.create_album("winter", &[z, x, y]).unwrap();
    l.store.set_schedule(a, Schedule { every: Every::Wake, shuffle: false, ..Default::default() }).unwrap();
    l.store.turned(a, &Round { seen: vec![z] }, Timestamp::now()).unwrap();
    let was = l.store.album(a).unwrap();

    let gone = l.store.delete_album(a).unwrap();
    assert!(l.store.albums().unwrap().is_empty());
    assert_eq!(l.store.delete_album(a).unwrap_err().code(), "not-found");
    l.store.remove_images(&[x]).unwrap();
    l.store.put_album(&gone).unwrap();
    assert_eq!((l.store.album(a).unwrap(), l.store.album_images(a).unwrap()), (was, vec![z, y]));
    assert_eq!(l.store.round(a).unwrap().seen, [z]);

    l.store.set_album_images(a, &[y, z, y, -1]).unwrap();
    assert_eq!(l.store.album_images(a).unwrap(), [y, z]);
    assert_eq!(l.store.add_to_album(a, &[y]).unwrap(), 0);
}

#[test]
fn renaming_one_picture_over_another_does_not_stop_the_import() {
    let l = lab();
    let (a, b) = (l.save("a.png", &photo(1, 400, 300)), l.save("b.png", &photo(2, 500, 300)));
    l.store.add_folder(&l.pics, 0).unwrap();
    l.scan();
    let (ia, ib) = (l.id(&a), l.id(&b));
    fs::rename(&a, &b).unwrap();
    let s = l.scan();
    assert_eq!((s.updated, s.failed, s.missing), (1, 0, 1), "{s:?}");
    assert_eq!(l.store.image(ib).unwrap().width, 400);
    assert!(l.store.image(ia).unwrap().missing);
}

#[test]
fn an_unplugged_drive_is_not_a_missing_file() {
    let l = lab();
    let (a, b) = (l.save("wallpapers/a.png", &photo(1, 400, 300)), l.save("wallpapers/b.png", &photo(2, 400, 300)));
    let f = l.store.add_folder(&l.pics.join("wallpapers"), 0).unwrap();
    l.scan();
    let (ia, ib) = (l.id(&a), l.id(&b));

    let away = l.pics.with_extension("unplugged");
    fs::rename(&l.pics, &away).unwrap();
    let s = l.scan();
    assert_eq!((s.missing, s.offline.len()), (0, 1), "{s:?}");
    assert!(!l.store.folders().unwrap()[0].online);

    fs::rename(&away, &l.pics).unwrap();
    fs::remove_file(&a).unwrap();
    let s = l.scan();
    assert_eq!((s.missing, s.added), (1, 0), "{s:?}");
    assert!(l.store.folders().unwrap()[0].online);
    assert!(l.store.image(ia).unwrap().missing && !l.store.image(ib).unwrap().missing);

    l.save("wallpapers/a.png", &photo(1, 400, 300));
    l.scan();
    assert!(!l.store.image(ia).unwrap().missing);

    let (was, folder) = (l.store.images().unwrap(), l.store.folders().unwrap());
    let album = l.store.create_album("album", &[ib, ia]).unwrap();
    let taken = l.store.remove_folder(f).unwrap();
    assert_eq!((taken.len(), l.store.images().unwrap().len(), l.store.folders().unwrap().len()), (2, 0, 0));
    assert!(a.exists() && b.exists(), "removing a folder must not touch the files");
    l.store.put_folder(&folder[0]).unwrap();
    l.store.put_back(&taken).unwrap();
    assert_eq!((l.store.images().unwrap(), l.store.folders().unwrap()), (was, folder));
    assert_eq!(l.store.album_images(album).unwrap(), [ib, ia]);
}

#[test]
fn a_renamed_folder_keeps_its_history_once_added_again() {
    let l = lab();
    let a = l.save("wallpapers/a.png", &photo(1, 400, 300));
    l.store.add_folder(&l.pics.join("wallpapers"), 0).unwrap();
    l.scan();
    let id = l.id(&a);
    l.store.mark_used(id, Timestamp::now()).unwrap();

    fs::rename(l.pics.join("wallpapers"), l.pics.join("new-wallpapers")).unwrap();
    let s = l.scan();
    assert_eq!((s.missing, s.offline.len()), (1, 1), "the parent is still there, so the folder itself is gone: {s:?}");
    l.store.add_folder(&l.pics.join("new-wallpapers"), 0).unwrap();
    let s = l.scan();
    assert_eq!((s.moved, s.added), (1, 0), "{s:?}");
    let i = l.store.image(id).unwrap();
    assert_eq!((i.path, i.used, i.missing), (l.pics.join("new-wallpapers/a.png"), 1, false));
}

#[test]
fn pointing_at_one_moved_file_finds_the_others_that_moved_with_it() {
    let l = lab();
    let names = ["warm/a.png", "warm/b.png", "cold/c.png", "cold/d.png", "e.png"];
    let was: Vec<PathBuf> = names.iter().zip(1..).map(|(n, k)| l.save(&format!("old/{n}"), &photo(k, 400, 300))).collect();
    let f = l.store.add_folder(&l.pics.join("old"), 0).unwrap();
    l.scan();
    let ids: Vec<i64> = was.iter().map(|p| l.id(p)).collect();
    let new = |n: &str| l.pics.join("new").join(n);
    fs::create_dir_all(l.pics.join("new")).unwrap();
    for d in ["warm", "cold"] {
        fs::rename(l.pics.join("old").join(d), new(d)).unwrap();
    }
    fs::write(new("cold/c.png"), fs::read(new("warm/a.png")).unwrap()).unwrap();
    let copy = fs::read(new("cold/d.png")).unwrap();
    fs::remove_file(new("cold/d.png")).unwrap();
    fs::write(new("cold/d.png"), copy).unwrap();
    l.scan();
    let before = l.store.images().unwrap();
    assert_eq!(before.iter().filter(|i| i.missing).count(), 4);

    assert_eq!(import::relink(&l.store, &was[0], &new("warm/b.png")).unwrap_err().code(), "other");
    assert_eq!(import::relink(&l.store, &was[0], &was[4]).unwrap_err().code(), "listed");
    assert_eq!(import::relink(&l.store, &was[2], &new("cold/c.png")).unwrap_err().code(), "other", "same name, different content");
    assert_eq!(l.store.images().unwrap(), before);

    let old = import::relink(&l.store, &was[0], &new("warm/a.png")).unwrap();
    let mut found: Vec<&PathBuf> = old.iter().map(|i| &i.path).collect();
    found.sort();
    assert_eq!(found, [&was[3], &was[0], &was[1]], "a changed time with the same content still counts");
    let i = l.store.image(ids[3]).unwrap();
    assert_eq!((i.path, i.missing, i.folder), (new("cold/d.png"), false, None));
    assert_eq!(l.store.image(ids[4]).unwrap().folder, Some(f));
    assert_eq!(l.scan(), Summary::default());

    l.store.place(&old).unwrap();
    assert_eq!(l.store.images().unwrap(), before);

    fs::rename(new("warm/a.png"), new("renamed.png")).unwrap();
    assert_eq!(import::relink(&l.store, &was[0], &new("renamed.png")).unwrap().len(), 1, "once renamed, only this one is recognized");
}

#[test]
fn a_whole_folder_can_be_pointed_to_its_new_place() {
    let l = lab();
    let (a, b) = (l.save("drive/wallpapers/summer/a.png", &photo(1, 400, 300)), l.save("drive/wallpapers/b.png", &photo(2, 400, 300)));
    let dir = l.pics.join("drive/wallpapers");
    let f = l.store.add_folder(&dir, 0).unwrap();
    l.scan();
    let (ia, ib) = (l.id(&a), l.id(&b));
    let to = l.pics.join("backup");
    fs::rename(&dir, &to).unwrap();
    fs::remove_dir_all(l.pics.join("drive")).unwrap();
    fs::remove_file(to.join("b.png")).unwrap();
    l.scan();
    let was = l.store.images().unwrap();
    assert!(import::unplugged(&dir) && was.iter().all(|i| !i.missing));

    assert_eq!(import::relink(&l.store, &dir, &l.pics).unwrap_err().code(), "other");
    l.store.move_folder(f, &to).unwrap();
    let old = import::relink(&l.store, &dir, &to).unwrap();
    assert_eq!((old.len(), l.store.image(ia).unwrap().folder), (1, Some(f)));
    let s = l.scan();
    assert_eq!((s.missing, s.added, s.moved), (1, 0, 0), "{s:?}");
    assert!(l.store.image(ib).unwrap().missing);

    let other = l.store.add_folder(&l.pics.join("other"), 0).unwrap();
    assert_eq!(l.store.move_folder(other, &to).unwrap_err().code(), "listed");
}

#[cfg(unix)]
#[test]
fn a_folder_without_permission_keeps_its_pictures() {
    use std::os::unix::fs::PermissionsExt;
    let l = lab();
    let a = l.save("locked/a.png", &photo(1, 400, 300));
    l.store.add_folder(&l.pics, 0).unwrap();
    l.scan();
    let dir = l.pics.join("locked");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o000)).unwrap();
    let s = l.scan();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!((s.missing, s.unreadable), (0, vec![dir]));
    assert!(!l.store.image(l.id(&a)).unwrap().missing);
}

#[test]
fn removed_pictures_stay_out_until_asked_for() {
    let l = lab();
    let a = l.save("a.png", &photo(1, 400, 300));
    l.store.add_folder(&l.pics, 0).unwrap();
    l.scan();
    let was = l.store.images().unwrap();
    let taken = l.store.remove_images(&[l.id(&a)]).unwrap();
    assert!(a.exists());
    assert_eq!(l.scan(), Summary::default());

    l.store.put_back(&taken).unwrap();
    assert_eq!((l.store.images().unwrap(), l.scan()), (was.clone(), Summary::default()));
    l.store.remove_images(&[was[0].id]).unwrap();

    assert_eq!(l.add(std::slice::from_ref(&a)).added, 1, "taken in when added by hand");
    let new = l.id(&a);
    assert_ne!(new, was[0].id, "a used id must not go to another picture");
    let album = l.store.create_album("album", &[new]).unwrap();
    l.store.put_back(&taken).unwrap();
    assert_eq!((l.store.images().unwrap(), l.store.album_images(album).unwrap()), (was.clone(), vec![was[0].id]));
}

#[cfg(any(target_os = "macos", windows))]
#[test]
#[ignore = "uses the real trash"]
fn the_real_trash_gives_files_back() {
    use seren_core::trash::{Bin, System};
    let l = lab();
    let a = l.save("seren test, safe to delete.png", &photo(1, 400, 300));
    let was = fs::read(&a).unwrap();
    let inside = System.put(&a).unwrap();
    println!("{}", inside.display());
    assert!(!a.exists() && inside.exists());
    System.back(&inside, &a).unwrap();
    assert!(!inside.exists() && fs::read(&a).unwrap() == was);
    assert_eq!(System.put(&l.pics.join("no-such-picture.png")).unwrap_err().code(), "missing");
}

#[cfg(any(target_os = "macos", windows))]
#[test]
fn a_folder_named_like_a_picture_stays_out_of_the_trash() {
    use seren_core::trash::{Bin, System};
    let l = lab();
    let folder = l.pics.join("folder.png");
    fs::create_dir(&folder).unwrap();
    assert_eq!(System.put(&folder).unwrap_err().code(), "missing");
    assert!(folder.exists());
}

#[test]
fn narrow_pictures_are_left_out_until_the_limit_changes() {
    let l = lab();
    l.save("narrow.png", &photo(1, 400, 300));
    l.save("wide.png", &photo(2, 900, 300));
    let f = l.store.add_folder(&l.pics, 600).unwrap();
    let seen = Mutex::new(vec![]);
    import::run(&l.store, &[], &Options::default(), &Control::default(), &|e| seen.lock().unwrap().push(e)).unwrap();
    assert!(seen.into_inner().unwrap().iter().any(|e| matches!(e, Event::Skipped { why: Skip::Narrow, .. })));
    assert_eq!(l.store.images().unwrap().len(), 1);
    assert_eq!(l.scan(), Summary::default());
    l.store.set_min_width(f, 0).unwrap();
    assert_eq!(l.scan().added, 1);
}

#[test]
fn a_new_limit_takes_out_narrow_pictures_nobody_uses() {
    let l = lab();
    let [plain, listed, hung, wide] = [("unused", 400), ("listed", 401), ("hung", 402), ("wide", 900)].map(|(n, w)| l.save(&format!("{n}.png"), &photo(w, w, 300)));
    let f = l.store.add_folder(&l.pics, 0).unwrap();
    l.scan();
    assert_eq!(l.store.tally().unwrap()[&f], 4);
    let album = l.store.create_album("night", &[l.id(&listed)]).unwrap();
    l.store.set_wall(&Wall { display: "1".into(), target: Target::Image(l.id(&hung)), image: l.id(&hung), file: hung.clone(), changed: Timestamp::now() }).unwrap();
    let before = l.store.images().unwrap();

    let taken = l.store.set_min_width(f, 600).unwrap();
    assert_eq!(taken.iter().map(|t| &t.image.path).collect::<Vec<_>>(), [&plain]);
    assert_eq!(l.scan(), Summary::default(), "not read in again");
    assert_eq!(l.store.tally().unwrap()[&f], 3);

    l.save("listed.png", &photo(7, 410, 300));
    assert_eq!(l.scan().updated, 1, "a kept picture is still updated when changed");
    assert_eq!((l.scan(), l.store.album_images(album).unwrap()), (Summary::default(), vec![l.id(&listed)]));

    l.store.set_min_width(f, 0).unwrap();
    l.store.put_back(&taken).unwrap();
    let after = l.store.images().unwrap();
    assert_eq!(after.iter().find(|i| i.path == plain), before.iter().find(|i| i.path == plain));
    assert!(after.iter().any(|i| i.path == wide) && l.scan() == Summary::default());
}

#[test]
fn a_folder_can_be_removed_while_it_is_being_read() {
    let l = lab();
    for n in 0..40 {
        l.save(&format!("one/{n}.png"), &photo(n, 300, 200));
    }
    let kept = l.save("two/kept.png", &photo(99, 300, 200));
    let [a, _] = ["one", "two"].map(|d| l.store.add_folder(&l.pics.join(d), 0).unwrap());
    let (seen, gone) = (Mutex::new(0), Mutex::new(false));
    let s = import::run(&l.store, &[], &Options { threads: 4 }, &Control::default(), &|e| {
        if let Event::Added(_) = e {
            *seen.lock().unwrap() += 1;
        }
        let mut gone = gone.lock().unwrap();
        if *seen.lock().unwrap() == 5 && !*gone {
            *gone = true;
            l.store.remove_folder(a).unwrap();
        }
    })
    .unwrap();
    assert!(s.added < 41 && !s.stopped && s.narrow == 0, "{s:?}");
    assert_eq!(l.store.images().unwrap().iter().map(|i| &i.path).collect::<Vec<_>>(), [&kept]);
    assert_eq!(l.scan(), Summary::default());
}

#[test]
fn import_can_pause_and_stop_and_pick_up_later() {
    let l = lab();
    for n in 0..30 {
        l.save(&format!("{n}.png"), &photo(n, 300, 200));
    }
    l.store.add_folder(&l.pics, 0).unwrap();
    let ctl = Control::default();
    let done = Mutex::new(0);
    let s = std::thread::scope(|s| {
        let run = s.spawn(|| {
            import::run(&l.store, &[], &Options { threads: 2 }, &ctl, &|e| {
                if let Event::Added(_) = e {
                    let mut d = done.lock().unwrap();
                    *d += 1;
                    if *d == 5 {
                        ctl.pause();
                    }
                }
            })
        });
        while *done.lock().unwrap() < 5 {
            std::thread::yield_now();
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
        let held = *done.lock().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(150));
        assert_eq!(*done.lock().unwrap(), held, "must not advance after pausing");
        assert!(held <= 6, "stops after the one in hand");
        ctl.stop();
        run.join().unwrap().unwrap()
    });
    assert!(s.stopped);
    assert_eq!(l.store.images().unwrap().len(), s.added, "everything already read is kept");
    assert_eq!(l.scan().added, 30 - s.added, "picks up where it left off");
}

#[test]
fn duplicates_are_versions_of_one_picture_and_nothing_else() {
    let l = lab();
    let big = photo(1, 1600, 1000);
    let best = l.save("original.png", &big);
    l.save("smaller.png", &imageops::resize(&big, 640, 400, imageops::FilterType::Lanczos3));
    big.save_with_format(l.pics.join("compressed.jpg"), ImageFormat::Jpeg).unwrap();
    let mut edited = big.clone();
    for (x, y, p) in edited.enumerate_pixels_mut() {
        if x < 250 && y < 200 {
            *p = Rgb([255 - p[0], 255 - p[1], 255 - p[2]]);
        }
    }
    l.save("edited.png", &edited);
    l.save("mirrored.png", &imageops::flip_horizontal(&big));
    l.save("navy.png", &flat([20, 30, 60]));
    l.save("dark-green.png", &flat([20, 50, 40]));
    for n in 10..40 {
        l.save(&format!("other{n}.png"), &photo(n, 640, 400));
    }
    l.store.add_folder(&l.pics, 0).unwrap();
    l.scan();
    let all = l.store.images().unwrap();
    let names = |g: &duplicates::Group| g.images.iter().map(|id| all.iter().find(|i| i.id == *id).unwrap().name()).collect::<Vec<_>>();
    let g = duplicates::find(&all, &l.store.kept().unwrap());
    assert_eq!(g.len(), 1, "{:?}", g.iter().map(names).collect::<Vec<_>>());
    assert_eq!(names(&g[0]), ["original.png", "compressed.jpg", "smaller.png"]);
    assert_eq!(g[0].images[0], l.id(&best));
    let first = l.store.keep_both(&g[0].images[..2]).unwrap();
    let rest = l.store.keep_both(&g[0].images).unwrap();
    assert_eq!((first.len(), rest.len()), (1, 2), "returns only what was added this time");
    assert!(duplicates::find(&all, &l.store.kept().unwrap()).is_empty());
    l.store.ask_again(&rest).unwrap();
    assert_eq!((duplicates::find(&all, &l.store.kept().unwrap()), l.store.kept().unwrap()), (g, first));
}

#[test]
fn filters_and_sorts() {
    let l = lab();
    for (n, c) in [("black", [12, 12, 12]), ("white", [240, 240, 240]), ("Red", [200, 30, 30]), ("blue", [30, 60, 200]), ("green", [40, 150, 50])] {
        l.save(&format!("{n}.png"), &flat(c));
    }
    l.store.add_folder(&l.pics, 0).unwrap();
    l.scan();
    let (all, now) = (l.store.images().unwrap(), Timestamp::now());
    let get = |f: Filter, s: Sort, now| search(&all, &f, s, now).iter().map(|i| i.name().replace(".png", "")).collect::<Vec<_>>();
    let any = Filter::default;
    let by_light = get(any(), Sort::Light, now);
    assert_eq!((by_light[0].as_str(), by_light[4].as_str()), ("black", "white"));
    assert_eq!(get(any(), Sort::Hue, now), ["Red", "green", "blue", "black", "white"]);
    assert_eq!(get(Filter { hue: Some(Hue::Gray), ..any() }, Sort::Light, now), ["black", "white"]);
    assert_eq!(get(Filter { tone: Some(Tone::Dark), ..any() }, Sort::Light, now), ["black"]);
    assert_eq!(get(Filter { text: " red ".into(), ..any() }, Sort::Light, now), ["Red"]);
    assert_eq!(get(Filter { suits: Some((400, 250)), ..any() }, Sort::Light, now).len(), 5);
    assert_eq!(get(Filter { suits: Some((1920, 1080)), ..any() }, Sort::Light, now).len(), 0);
    assert_eq!(get(Filter { fresh: true, ..any() }, Sort::Light, now).len(), 5);
    assert_eq!(get(Filter { fresh: true, ..any() }, Sort::Light, now + (61 * 24).hours()).len(), 0);

    let blue = all.iter().find(|i| i.name() == "blue.png").unwrap().id;
    l.store.mark_used(blue, now).unwrap();
    let all = l.store.images().unwrap();
    assert_eq!(search(&all, &any(), Sort::Used, now)[0].id, blue);
    assert_eq!(search(&all, &Filter { unused: true, ..any() }, Sort::Light, now).len(), 4);
}

#[test]
fn everything_survives_reopening() {
    let l = lab();
    let a = l.save("a.png", &photo(1, 400, 300));
    l.store.add_folder(&l.pics, 0).unwrap();
    l.scan();
    let (dir, before) = (l.store.dir().to_path_buf(), l.store.image(l.id(&a)).unwrap());
    let l2 = Lab { store: Store::open(&dir).unwrap(), ..l };
    assert_eq!(l2.store.image(before.id).unwrap(), before);
}

#[test]
fn looking_at_a_picture_does_not_add_it() {
    let l = lab();
    let p = l.save("wallpaper.png", &photo(5, 600, 400));
    let (hash, a) = import::look(&l.store, &p).unwrap();
    assert!(l.store.thumb(&hash, 320).exists() && !a.palette.is_empty());
    assert!(l.store.images().unwrap().is_empty());
    l.add(&[p.clone()]);
    assert_eq!(l.store.images().unwrap()[0].hash, hash);
    assert!(import::look(&l.store, &l.pics.join("missing.png")).is_err());
}

#[test]
fn counting_pictures_skips_what_import_would_skip_and_gives_up_on_huge_folders() {
    let l = lab();
    for p in ["a.jpg", "summer/b.PNG", "summer/c.heic", ".hidden/d.jpg", "notes.txt"] {
        let p = l.pics.join(p);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, "").unwrap();
    }
    assert_eq!(import::count(&l.store, &l.pics, 1000), 3);
    assert!(import::count(&l.store, &l.pics, 2) <= 2);
    assert_eq!(import::count(&l.store, &l.pics.join("nowhere"), 1000), 0);
}

#[test]
fn near_colours_come_first_and_other_versions_of_the_same_picture_do_not_count() {
    let l = lab();
    let of = |n: &str, c| l.save(n, &flat(c));
    let red = of("red.png", [200, 40, 40]);
    let near = [of("red-2.png", [190, 50, 40]), of("orange.png", [200, 90, 30]), of("blue.png", [40, 60, 200])];
    let blue = of("blue-2.png", [50, 70, 190]);
    fs::copy(&red, l.pics.join("red (1).png")).unwrap();
    l.store.add_folder(&l.pics, 0).unwrap();
    l.scan();
    let (all, id) = (l.store.images().unwrap(), l.id(&red));
    assert_eq!(near_to(&all, id, 2), [l.id(&near[0]), l.id(&near[1])]);
    assert_eq!(near_to(&all, l.id(&blue), 1), [l.id(&near[2])]);
    assert!(near_to(&all, -1, 4).is_empty());
}

#[test]
fn large_pictures_are_shrunk_but_never_blown_up() {
    let l = lab();
    let p = l.save("big.png", &photo(3, 1200, 800));
    let size = |h| image::load_from_memory(&render::large(&p, h).unwrap()).map(|i| (i.width(), i.height())).unwrap();
    let (w, h) = size(400);
    assert!((400..800).contains(&h) && (w as f64 / h as f64 - 1.5).abs() < 0.01, "{w}×{h}");
    assert_eq!(size(2000), (1200, 800));
    assert!(render::large(&l.pics.join("missing.png"), 400).is_err());
}

#[test]
fn a_picture_is_copied_whole_and_opaque() {
    let l = lab();
    let img = photo(3, 1200, 800);
    let (w, h, bytes) = render::pixels(&l.save("big.png", &img)).unwrap();
    assert_eq!((w, h), (1200, 800));
    let want = image::DynamicImage::from(img).into_rgba8().into_raw();
    // The system may round a color differently
    assert!(bytes.len() == want.len() && bytes.iter().zip(&want).all(|(a, b)| a.abs_diff(*b) <= 2));
}

#[test]
fn the_library_never_takes_in_its_own_files() {
    let l = lab();
    let root = l.pics.parent().unwrap();
    l.save("a.png", &photo(1, 800, 700));
    l.store.add_folder(root, 0).unwrap();
    assert_eq!(l.scan().added, 1);
    assert_eq!(l.scan(), Summary::default());
    assert_eq!(import::count(&l.store, root, 1000), 1);
    let thumb = l.store.thumb(&l.store.images().unwrap()[0].hash, 640);
    assert_eq!(l.add(&[thumb]).added, 0);
    l.store.add_folder(l.store.dir(), 0).unwrap();
    #[cfg(unix)]
    {
        let link = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(root, link.path().join("shortcut")).unwrap();
        assert_eq!(import::count(&l.store, &link.path().join("shortcut/"), 1000), 1);
    }
    assert_eq!(l.scan().added, 0);
}

#[test]
fn a_picture_too_wide_for_a_thumbnail_does_not_stop_the_others() {
    let l = lab();
    l.save("a.png", &RgbImage::from_pixel(70_000, 4, Rgb([9, 9, 9])));
    l.save("b.png", &photo(1, 400, 300));
    l.store.add_folder(&l.pics, 0).unwrap();
    let s = l.scan();
    assert_eq!((s.added, s.failed), (1, 1), "{s:?}");
}

#[test]
fn a_single_picture_joins_its_folder_and_can_come_back() {
    let l = lab();
    let (a, b) = (l.save("wallpapers/a.png", &photo(1, 400, 300)), l.save("b.png", &photo(2, 400, 300)));
    l.add(&[a.clone(), b.clone()]);
    let (ia, ib) = (l.id(&a), l.id(&b));

    let away = b.with_extension("away");
    fs::rename(&b, &away).unwrap();
    assert_eq!(l.scan().missing, 1);
    fs::rename(&away, &b).unwrap();
    l.scan();
    assert!(!l.store.image(ib).unwrap().missing);

    let f = l.store.add_folder(&l.pics.join("wallpapers"), 0).unwrap();
    l.scan();
    assert_eq!((l.store.image(ia).unwrap().folder, l.store.image(ib).unwrap().folder), (Some(f), None));
    fs::remove_dir_all(l.pics.join("wallpapers")).unwrap();
    assert_eq!(l.scan().missing, 1);
}

#[test]
fn a_single_picture_changed_in_place_is_read_again() {
    let l = lab();
    let a = l.save("a.png", &photo(1, 400, 300));
    l.add(std::slice::from_ref(&a));
    let was = l.store.images().unwrap().remove(0);
    l.save("a.png", &photo(2, 500, 300));
    assert_eq!(l.scan().updated, 1);
    let now = l.store.images().unwrap().remove(0);
    assert_eq!((now.id, now.width), (was.id, 500));
    assert_ne!(now.hash, was.hash);
}

#[test]
fn changing_only_the_case_of_a_name_keeps_the_picture() {
    let l = lab();
    let old = l.save("Walls/Beach.png", &photo(1, 400, 300));
    l.store.add_folder(&l.pics, 0).unwrap();
    l.scan();
    let id = l.id(&old);
    let new = l.pics.join("walls/beach.png");
    if !new.exists() {
        return; // this disk is case-sensitive
    }
    fs::rename(&old, old.with_file_name("beach.png")).unwrap();
    fs::rename(l.pics.join("Walls"), l.pics.join("walls")).unwrap();
    assert_eq!(l.scan().moved, 1);
    assert_eq!((l.store.images().unwrap().len(), l.id(&new)), (1, id));
    assert_eq!(l.scan(), Summary::default());
}

#[cfg(unix)]
#[test]
fn a_pipe_with_a_picture_name_does_not_block() {
    let l = lab();
    let p = l.pics.join("a.jpg");
    assert!(std::process::Command::new("mkfifo").arg(&p).status().unwrap().success());
    assert_eq!(l.add(&[p]), Summary::default());
}

#[cfg(target_os = "macos")]
mod films {
    use super::*;

    const RED_BLUE: &[u8] = include_bytes!("films/red-blue.mp4");
    const RED_GREEN: &[u8] = include_bytes!("films/red-green.mp4");

    impl Lab {
        fn film(&self, name: &str, data: &[u8]) -> PathBuf {
            let p = self.pics.join(name);
            fs::write(&p, data).unwrap();
            p
        }
    }

    #[test]
    fn a_video_is_kept_with_its_first_frame_and_length() {
        let l = lab();
        let (flat, turned) = (l.film("red.MP4", RED_BLUE), l.film("turned.mov", include_bytes!("films/turned.mov")));
        assert_eq!(l.add(&[flat.clone(), turned.clone()]).added, 2);

        let i = l.store.image(l.id(&flat)).unwrap();
        assert_eq!((i.width, i.height), (64, 36));
        assert!((i.seconds.unwrap() - 1.2).abs() < 0.05, "{:?}", i.seconds);
        let still = image::open(l.store.still(&i.hash)).unwrap().into_rgb8();
        let [r, g, b] = still.get_pixel(32, 18).0;
        assert!(still.dimensions() == (64, 36) && r > 200 && g < 40 && b < 40, "{r} {g} {b}");
        assert!(l.store.thumb(&i.hash, 128).exists());

        let i = l.store.image(l.id(&turned)).unwrap();
        assert_eq!((i.width, i.height), (36, 64), "the way up it plays");

        // Recorders often leave a moment without a picture at the start
        let late = l.film("late.mp4", include_bytes!("films/late.mp4"));
        l.add(std::slice::from_ref(&late));
        assert_eq!(l.store.image(l.id(&late)).unwrap().average.hex(), l.store.image(l.id(&flat)).unwrap().average.hex());
    }

    #[test]
    fn a_video_that_cannot_be_read_does_not_stop_the_others() {
        let l = lab();
        let files = [
            l.film("broken.mp4", b"\0\0\0\x18ftypmp42 broken"),
            l.film("half.mp4", &RED_BLUE[..900]),
            l.film("sound.m4v", include_bytes!("films/sound.m4v")),
            l.film("empty.mov", b""),
            l.film("fine.mp4", RED_BLUE),
        ];
        let codes = Mutex::new(vec![]);
        let on = |e| {
            if let Event::Failed { path, code, .. } = e {
                codes.lock().unwrap().push((path, code));
            }
        };
        let s = import::run(&l.store, &files, &Options { threads: 2 }, &Control::default(), &on).unwrap();
        assert_eq!((s.added, s.failed), (1, 4));
        assert!(codes.lock().unwrap().iter().all(|c| c.1 == "film"), "{codes:?}");
        assert_eq!((l.scan().failed, l.store.images().unwrap().len()), (0, 1), "and they are not tried again every time");
    }

    #[test]
    fn a_folder_does_not_bring_its_videos_in() {
        let l = lab();
        l.save("a.png", &photo(1, 400, 300));
        let film = l.film("family.mov", include_bytes!("films/turned.mov"));
        let folder = l.store.add_folder(&l.pics, 0).unwrap();
        assert_eq!(l.scan().added, 1);

        assert_eq!(l.add(std::slice::from_ref(&film)).added, 1, "unless one is asked for");
        let id = l.id(&film);
        assert_eq!((l.scan(), l.store.image(id).unwrap().missing), (Summary::default(), false));

        // Renamed, it is missing until pointed to again
        let to = l.pics.join("trip.mov");
        fs::rename(&film, &to).unwrap();
        assert_eq!(l.scan().missing, 1);
        import::relink(&l.store, &film, &to).unwrap();
        l.store.remove_folder(folder).unwrap();
        assert_eq!(l.store.images().unwrap().iter().map(|i| (i.id, i.path.clone(), i.missing)).collect::<Vec<_>>(), [(id, to.clone(), false)]);

        // Or until it is dragged in again
        fs::rename(&to, &film).unwrap();
        assert_eq!((l.add(std::slice::from_ref(&film)).moved, l.id(&film)), (1, id));
    }

    #[test]
    fn videos_that_start_alike_are_not_duplicates() {
        let l = lab();
        let same = [l.film("a.mp4", RED_BLUE), l.film("copy.mp4", RED_BLUE)];
        l.add(&[&same[..], &[l.film("b.mp4", RED_GREEN)]].concat());
        let still = l.store.still(&l.store.image(l.id(&same[0])).unwrap().hash);
        let picture = l.pics.join("still.jpg");
        fs::copy(still, &picture).unwrap();
        l.add(&[picture]);
        let all = l.store.images().unwrap();
        assert_eq!(all.len(), 4);
        let groups = duplicates::find(&all, &[]);
        assert!(groups.len() == 1 && groups[0].images.len() == 2 && same.iter().all(|p| groups[0].images.contains(&l.id(p))), "{groups:?}");
    }

    #[test]
    fn a_still_somebody_deleted_is_taken_again() {
        let l = lab();
        let film = l.film("a.mp4", RED_BLUE);
        l.add(std::slice::from_ref(&film));
        let i = l.store.image(l.id(&film)).unwrap();
        fs::remove_dir_all(l.store.dir().join("stills")).unwrap();
        let still = seren_core::film::source(&l.store, &i.path, &i.hash).unwrap();
        assert!(still == l.store.still(&i.hash) && still.exists());
        fs::remove_file(&film).unwrap();
        assert_eq!(seren_core::film::source(&l.store, &i.path, &i.hash).unwrap(), still, "it does not need the video while it is there");
        fs::remove_file(&still).unwrap();
        assert_eq!(seren_core::film::source(&l.store, &i.path, &i.hash).unwrap_err().code(), "missing");
    }
}

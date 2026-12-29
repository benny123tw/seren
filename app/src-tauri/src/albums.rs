//! 合輯：裡面有哪些圖、多久換一張、掛在哪些螢幕，還有常駐的輪播。
use crate::shelf::{Fail, Shelf, Step, hold};
use jiff::ZonedDateTime;
use seren_core::{
    Error, Result,
    resident::{self, Note, Pace},
    rotate::Schedule,
    store::Target,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::mpsc::Receiver,
};

/// 掛在哪些螢幕，看 `Screen::album`。
#[derive(Debug, PartialEq, Serialize)]
pub struct Album {
    pub id: i64,
    pub name: String,
    pub plan: Schedule,
    /// 照使用者排的順序。檔案不見的不列出來，但還在合輯裡。
    pub images: Vec<i64>,
}

/// 拖進來的檔案要放進哪裡。
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Goal {
    New,
    Old(i64),
}

/// 掃完之後，這些位置的圖要放進合輯。
#[derive(Debug)]
pub struct Into {
    pub goal: Goal,
    pub paths: Vec<PathBuf>,
}

/// 掃完之後真的放進去了。
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Filled {
    pub album: i64,
    pub count: usize,
    pub new: bool,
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

    /// 還沒取名的叫「未命名 1」、「未命名 2」。
    fn create(&self, images: &[i64]) -> Result<i64> {
        let used: HashSet<String> = self.store.albums()?.into_iter().map(|a| a.name).collect();
        let name = (1..).map(|n| format!("未命名 {n}")).find(|n| !used.contains(n)).expect("數字用不完");
        self.store.create_album(&name, images)
    }

    /// 開一個新的。給了螢幕就馬上在那裡輪播，掛不上去就當作沒開過。
    pub fn new_album(&self, images: &[i64], display: Option<&str>) -> Result<i64> {
        let id = self.create(images)?;
        let mut steps = vec![Step::New(id)];
        if let Some(d) = display {
            match self.hang_album(d, id) {
                Ok(s) => steps.push(s),
                Err(e) => {
                    self.store.delete_album(id)?;
                    return Err(e);
                }
            }
        }
        self.did(steps);
        Ok(id)
    }

    /// 取了名字、排了時間，就不再是「剛開的」，復原不該把它整個刪掉。
    fn settle(&self, id: i64) {
        let mut last = hold(&self.undo);
        if last.iter().any(|s| matches!(s, Step::New(a) if *a == id)) {
            last.clear();
        }
    }

    /// 空白的名字不收，維持原樣。
    pub fn name_album(&self, id: i64, name: &str) -> Result<()> {
        self.settle(id);
        match name.trim() {
            "" => Ok(()),
            n => self.store.rename_album(id, n),
        }
    }

    pub fn plan_album(&self, id: i64, plan: Schedule) -> Result<()> {
        self.settle(id);
        self.store.set_schedule(id, plan)
    }

    /// 回傳真的加進幾張，本來就在的不算。
    pub fn fill_album(&self, id: i64, images: &[i64]) -> Result<usize> {
        let was = self.store.album_images(self.store.album(id)?.id)?;
        let n = self.store.add_to_album(id, images)?;
        if n > 0 {
            self.did(vec![Step::List(id, was)]);
        }
        Ok(n)
    }

    /// 圖還在圖庫裡，正掛在螢幕上的也不會馬上換掉。
    pub fn thin_album(&self, id: i64, images: &[i64]) -> Result<()> {
        let was = self.store.album_images(id)?;
        self.store.remove_from_album(id, images)?;
        self.did(vec![Step::List(id, was)]);
        Ok(())
    }

    /// `order` 是看得到的那些。檔案不見的跟著它前面那張走。
    pub fn order_album(&self, id: i64, order: &[i64]) -> Result<()> {
        let was = self.store.album_images(id)?;
        let shown: HashSet<i64> = order.iter().copied().collect();
        let mut out: Vec<i64> = was.iter().copied().take_while(|i| !shown.contains(i)).collect();
        for i in order.iter().filter(|i| was.contains(i)) {
            out.push(*i);
            let at = was.iter().position(|w| w == i).expect("剛確認過在裡面");
            out.extend(was[at + 1..].iter().take_while(|w| !shown.contains(w)));
        }
        self.store.set_album_images(id, &out)?;
        self.did(vec![Step::List(id, was)]);
        Ok(())
    }

    /// 掛著它的螢幕留著現在那張，不再輪播。
    pub fn drop_album(&self, id: i64) -> Result<()> {
        let on: Vec<String> = self.store.walls()?.into_iter().filter(|w| w.target == Target::Album(id)).map(|w| w.display).collect();
        let mut steps = vec![];
        for d in on {
            steps.extend(hold(&self.engine).release(&*self.desk, &d)?.map(Step::Wall));
        }
        steps.push(Step::Gone(self.store.delete_album(id)?));
        self.did(steps);
        Ok(())
    }

    fn hang_album(&self, display: &str, id: i64) -> Result<Step> {
        let before = hold(&self.engine).hang_album(&*self.desk, display, id, &ZonedDateTime::now())?;
        if let Some(w) = self.store.wall(display)? {
            self.take_in(&[w.image])?; // 用過的次數變了
        }
        Ok(Step::Wall(before))
    }

    /// 就掛在這些螢幕上。新的馬上換上一張，拿掉的留著現在那張。
    pub fn spin_album(&self, id: i64, displays: &[String]) -> Result<()> {
        let walls = self.store.walls()?;
        let has = |d: &str| walls.iter().any(|w| w.display == d && w.target == Target::Album(id));
        let mut steps = vec![];
        let mut go = || -> Result<()> {
            for d in displays.iter().filter(|d| !has(d)) {
                steps.push(self.hang_album(d, id)?);
            }
            for d in self.desk.displays()?.iter().filter(|d| has(&d.id) && !displays.contains(&d.id)) {
                steps.extend(hold(&self.engine).release(&*self.desk, &d.id)?.map(Step::Wall));
            }
            Ok(())
        };
        let done = go();
        // 中途失敗的話，前面做好的也要能復原
        if !steps.is_empty() {
            self.did(steps);
        }
        done
    }

    /// 掃完了，把拖進來的圖放進合輯。回傳最後一個。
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
                Goal::Old(a) => Filled { album: a, count: self.fill_album(a, &ids)?, new: false },
            });
        }
        Ok(out)
    }

    /// 常駐的輪播，會擋住執行緒。換了圖或換不了，都叫一次 `on`。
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
    use seren_core::{desktop::Desktop, rotate::Every};
    use std::{fs, sync::{Mutex, mpsc::channel}, time::Duration};

    /// 圖庫裡有四張圖，兩個螢幕掛著別處的圖。
    fn four() -> (Bench, [i64; 4]) {
        let b = bench();
        for (d, c) in [("左", [90, 90, 30]), ("右", [30, 90, 90])] {
            b.desk.set(d, &b.save(&format!("別處/{d}.jpg"), c)).unwrap();
        }
        let names = ["a.jpg", "b.jpg", "c.jpg", "d.jpg"];
        for (n, c) in names.iter().zip([[200, 30, 30], [30, 200, 30], [30, 30, 200], [200, 200, 30]]) {
            b.save(&format!("圖/{n}"), c);
        }
        b.scan(b.shelf.add(&[b.root.join("圖")], None).unwrap().unwrap());
        let ids = names.map(|n| b.id(n));
        (b, ids)
    }
    impl Bench {
        fn on(&self) -> [Option<i64>; 2] {
            let s = self.shelf.screens().unwrap();
            [s[0].album, s[1].album]
        }
        fn files(&self) -> [PathBuf; 2] {
            ["左", "右"].map(|d| self.desk.current(d).unwrap())
        }
        fn images(&self, a: i64) -> Vec<i64> {
            self.shelf.albums().unwrap().into_iter().find(|x| x.id == a).unwrap().images
        }
    }

    #[test]
    fn a_new_album_can_start_right_away_and_be_undone() {
        let (b, [x, y, z, _]) = four();
        let was = b.files();
        let a = b.shelf.new_album(&[z, x], Some("右")).unwrap();
        assert_eq!((b.on(), b.images(a)), ([None, Some(a)], vec![z, x]));
        assert_eq!(b.files()[0], was[0]);
        assert_ne!(b.files()[1], was[1]);
        assert!(b.shelf.undo().unwrap());
        assert_eq!((b.shelf.albums().unwrap(), b.on(), b.files()), (vec![], [None; 2], was));
        assert!(!b.shelf.undo().unwrap(), "只能復原一次");

        // 空的可以開，但不能掛；掛不上去就不留下空殼
        let one = b.shelf.new_album(&[], None).unwrap();
        assert_eq!(b.shelf.new_album(&[], Some("左")).unwrap_err().code(), "empty");
        let two = b.shelf.new_album(&[y], None).unwrap();
        let names: Vec<_> = b.shelf.albums().unwrap().into_iter().map(|a| a.name).collect();
        assert_eq!(names, ["未命名 1", "未命名 2"]);
        // 取過名字就不會被復原刪掉
        b.shelf.name_album(two, "  冬天 ").unwrap();
        b.shelf.name_album(one, "   ").unwrap();
        assert!(!b.shelf.undo().unwrap());
        let names: Vec<_> = b.shelf.albums().unwrap().into_iter().map(|a| a.name).collect();
        assert_eq!(names, ["未命名 1", "冬天"]);
    }

    #[test]
    fn filling_thinning_and_ordering_can_be_undone() {
        let (b, [x, y, z, w]) = four();
        let a = b.shelf.new_album(&[x, y], None).unwrap();
        assert_eq!(b.shelf.fill_album(a, &[y, z, w]).unwrap(), 2);
        assert_eq!(b.images(a), [x, y, z, w]);
        assert_eq!(b.shelf.fill_album(a, &[y]).unwrap(), 0);
        assert!(b.shelf.undo().unwrap(), "什麼都沒加的那次不算");
        assert_eq!(b.images(a), [x, y]);
        b.shelf.fill_album(a, &[z, w]).unwrap();
        b.shelf.order_album(a, &[w, x, z, y]).unwrap();
        assert_eq!(b.images(a), [w, x, z, y]);
        b.shelf.thin_album(a, &[x, z]).unwrap();
        assert_eq!(b.images(a), [w, y]);
        b.shelf.undo().unwrap();
        assert_eq!(b.images(a), [w, x, z, y]);

        // 檔案不見的看不到，但排序時不會弄丟，跟著它前面那張走
        fs::rename(b.root.join("圖/c.jpg"), b.root.join("c.jpg")).unwrap();
        b.scan(b.shelf.add(&[b.root.join("圖")], None).unwrap().unwrap());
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
        s(&["左", "右"]).unwrap();
        assert_eq!(b.on(), [Some(a); 2]);
        b.shelf.undo().unwrap();
        assert_eq!((b.on(), b.files()), ([None; 2], was), "兩個螢幕一起復原");

        s(&["左"]).unwrap();
        let left = b.files()[0].clone();
        s(&["右"]).unwrap();
        assert_eq!((b.on(), &b.files()[0]), ([None, Some(a)], &left));
        b.shelf.undo().unwrap();
        assert_eq!(b.on(), [Some(a), None]);

        // 刪掉合輯，桌布留著；復原就接著輪播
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
        let new = b.save("新/夏天/e.jpg", [250, 250, 250]);
        let a = end(Goal::New, &[b.root.join("新")]).unwrap();
        assert_eq!((a.count, a.new, b.images(a.album)), (1, true, vec![b.id("e.jpg")]));
        // 已經在圖庫裡的也放得進去，再放一次就是零張
        let old = [b.root.join("圖/a.jpg"), new];
        assert_eq!(end(Goal::Old(a.album), &old), Some(Filled { album: a.album, count: 1, new: false }));
        assert_eq!(end(Goal::Old(a.album), &old).unwrap().count, 0);
        assert_eq!(b.images(a.album), [b.id("e.jpg"), x]);
        assert_eq!(b.scan(b.shelf.add(&old, None).unwrap().unwrap()).pop().unwrap().filled, None);
    }

    #[test]
    fn rotation_goes_on_by_itself_and_tells_the_window() {
        let (b, all) = four();
        let a = b.shelf.new_album(&all, Some("左")).unwrap();
        b.shelf.plan_album(a, Schedule { every: Every::Hour, shuffle: false, night_dark: false, paused: true }).unwrap();
        let was = b.files();
        let (tx, rx) = channel();
        let heard = Mutex::new(vec![]);
        std::thread::scope(|s| {
            s.spawn(|| b.shelf.reside(false, rx, &|bad| heard.lock().unwrap().push(bad.is_none())));
            let hour = b.shelf.store.album(a).unwrap().turned.unwrap() - jiff::ToSpan::hours(2);
            b.shelf.store.turned(a, &b.shelf.store.round(a).unwrap(), hour).unwrap();
            tx.send(Note::Changed).unwrap();
            std::thread::sleep(Duration::from_millis(300));
            assert_eq!(b.files(), was, "暫停中不換");
            b.shelf.plan_album(a, Schedule { every: Every::Hour, shuffle: false, night_dark: false, paused: false }).unwrap();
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

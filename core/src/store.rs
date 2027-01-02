use crate::{
    Error, Result,
    analyze::{Analysis, Print, TIERS},
    color::{Lab, Swatch},
    display::Focus,
    error::At,
    rotate::{Round, Schedule},
};
use jiff::Timestamp;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
};

#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub id: i64,
    pub path: PathBuf,
    pub folder: Option<i64>,
    pub hash: String,
    pub bytes: u64,
    pub modified: i64,
    pub width: u32,
    pub height: u32,
    pub average: Lab,
    pub palette: Vec<Swatch>,
    pub print: Print,
    pub added: Timestamp,
    pub missing: bool,
    pub used: u32,
    pub used_at: Option<Timestamp>,
    pub focus: Focus,
    pub hidden: bool,
    /// How long a video runs. None for a picture.
    pub seconds: Option<f64>,
}

impl Image {
    pub fn name(&self) -> String {
        self.path.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Folder {
    pub id: i64,
    pub path: PathBuf,
    pub min_width: u32,
    pub online: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Album {
    pub id: i64,
    pub name: String,
    pub schedule: Schedule,
    pub turned: Option<Timestamp>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gone {
    pub album: Album,
    pub images: Vec<i64>,
    pub round: Round,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Target {
    Image(i64),
    Album(i64),
    Span(i64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Taken {
    pub image: Image,
    pub albums: Vec<(i64, i64)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wall {
    pub display: String,
    pub target: Target,
    pub image: i64,
    pub file: PathBuf,
    pub changed: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Skip {
    Removed,
    Narrow,
    Broken,
    Codec,
}

impl Skip {
    fn text(self) -> &'static str {
        match self {
            Skip::Removed => "removed",
            Skip::Narrow => "narrow",
            Skip::Broken => "broken",
            Skip::Codec => "codec",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub bytes: u64,
    pub modified: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub paused: bool,
    pub battery_pause: bool,
    pub follow_spaces: bool,
    pub lock_screen: bool,
    pub check_updates: bool,
    pub gap: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { paused: false, battery_pause: true, follow_spaces: true, lock_screen: true, check_updates: true, gap: 16.0 }
    }
}

pub struct Store {
    db: Mutex<Connection>,
    dir: PathBuf,
}

/// One entry per version of the library, each bringing it to the next.
const SCHEMA: [&str; 3] = ["
CREATE TABLE folder(
  id INTEGER PRIMARY KEY AUTOINCREMENT, path TEXT NOT NULL UNIQUE,
  min_width INTEGER NOT NULL DEFAULT 0, online INTEGER NOT NULL DEFAULT 1);
CREATE TABLE image(
  id INTEGER PRIMARY KEY AUTOINCREMENT, path TEXT NOT NULL UNIQUE,
  folder INTEGER REFERENCES folder(id) ON DELETE CASCADE,
  hash TEXT NOT NULL, bytes INTEGER NOT NULL, modified INTEGER NOT NULL,
  width INTEGER NOT NULL, height INTEGER NOT NULL,
  l REAL NOT NULL, a REAL NOT NULL, b REAL NOT NULL, palette TEXT NOT NULL, print BLOB NOT NULL,
  added INTEGER NOT NULL, missing INTEGER NOT NULL DEFAULT 0,
  used INTEGER NOT NULL DEFAULT 0, used_at INTEGER,
  focus_x REAL NOT NULL DEFAULT 0.5, focus_y REAL NOT NULL DEFAULT 0.5,
  hidden INTEGER NOT NULL DEFAULT 0);
CREATE INDEX image_hash ON image(hash);
CREATE INDEX image_folder ON image(folder);
CREATE TABLE skipped(
  path TEXT PRIMARY KEY, bytes INTEGER NOT NULL, modified INTEGER NOT NULL, why TEXT NOT NULL);
CREATE TABLE album(
  id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, schedule TEXT NOT NULL,
  round TEXT NOT NULL DEFAULT '{\"seen\":[]}', turned INTEGER);
CREATE TABLE album_image(
  album INTEGER NOT NULL REFERENCES album(id) ON DELETE CASCADE,
  image INTEGER NOT NULL REFERENCES image(id) ON DELETE CASCADE,
  pos INTEGER NOT NULL, PRIMARY KEY(album, image)) WITHOUT ROWID;
CREATE TABLE wall(
  display TEXT PRIMARY KEY, target TEXT NOT NULL, image INTEGER NOT NULL,
  file TEXT NOT NULL, changed INTEGER NOT NULL);
CREATE TABLE setting(id INTEGER PRIMARY KEY CHECK(id=1), data TEXT NOT NULL);
CREATE TABLE keep_both(a INTEGER NOT NULL, b INTEGER NOT NULL, PRIMARY KEY(a, b)) WITHOUT ROWID;
", "
CREATE TABLE shown(display TEXT NOT NULL, file TEXT NOT NULL, PRIMARY KEY(display, file)) WITHOUT ROWID;
CREATE TABLE owed(display TEXT PRIMARY KEY, data TEXT NOT NULL);
", "
ALTER TABLE image ADD COLUMN seconds REAL;
"];

const COLUMNS: &str = "id,path,folder,hash,bytes,modified,width,height,l,a,b,palette,print,added,missing,used,used_at,focus_x,focus_y,hidden,seconds";

fn image(r: &Row) -> rusqlite::Result<Image> {
    Ok(Image {
        id: r.get(0)?,
        path: r.get::<_, String>(1)?.into(),
        folder: r.get(2)?,
        hash: r.get(3)?,
        bytes: r.get::<_, i64>(4)? as u64,
        modified: r.get(5)?,
        width: r.get(6)?,
        height: r.get(7)?,
        average: Lab { l: r.get(8)?, a: r.get(9)?, b: r.get(10)? },
        palette: json(&r.get::<_, String>(11)?),
        print: Print::from_bytes(&r.get::<_, Vec<u8>>(12)?),
        added: time(r.get(13)?),
        missing: r.get(14)?,
        used: r.get(15)?,
        used_at: r.get::<_, Option<i64>>(16)?.map(time),
        focus: Focus { x: r.get(17)?, y: r.get(18)? },
        hidden: r.get(19)?,
        seconds: r.get(20)?,
    })
}

fn time(ms: i64) -> Timestamp {
    Timestamp::from_millisecond(ms).unwrap_or(Timestamp::UNIX_EPOCH)
}
fn json<T: serde::de::DeserializeOwned + Default>(s: &str) -> T {
    serde_json::from_str(s).unwrap_or_default()
}
fn places(db: &Connection, image: i64) -> rusqlite::Result<Vec<(i64, i64)>> {
    db.prepare("SELECT album,pos FROM album_image WHERE image=?1")?.query_map([image], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
}
fn append(db: &Connection, album: i64, images: &[i64]) -> rusqlite::Result<usize> {
    let mut n = 0;
    for i in images {
        n += db.execute(
            "INSERT INTO album_image SELECT ?1,?2,COALESCE(MAX(pos),0)+1 FROM album_image WHERE album=?1 ON CONFLICT DO NOTHING",
            [album, *i],
        )?;
    }
    Ok(n)
}
fn replace(db: &Connection, album: i64, images: &[i64]) -> rusqlite::Result<()> {
    db.execute("DELETE FROM album_image WHERE album=?1", [album])?;
    for (n, i) in images.iter().enumerate() {
        db.execute("INSERT INTO album_image SELECT ?1,id,?3 FROM image WHERE id=?2 ON CONFLICT DO NOTHING", [album, *i, n as i64 + 1])?;
    }
    Ok(())
}
fn text(p: &Path) -> Result<&str> {
    p.to_str().ok_or_else(|| Error::NotFound(p.display().to_string()))
}

/// An older Seren can't open the library once it is upgraded, so the old one is kept beside it.
fn back_up(db: &Connection, to: &Path) -> Result<()> {
    let tmp = to.with_extension("tmp");
    if tmp.exists() {
        fs::remove_file(&tmp).at(&tmp)?;
    }
    db.execute("VACUUM INTO ?1", [text(&tmp)?])?;
    fs::rename(&tmp, to).at(to)
}

impl Store {
    pub fn open(dir: &Path) -> Result<Self> {
        fs::create_dir_all(dir).at(dir)?;
        let mut db = Connection::open(dir.join("library.sqlite"))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        db.pragma_update(None, "foreign_keys", true)?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        let version = db.pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0))? as usize;
        if version > SCHEMA.len() {
            return Err(Error::NotFound(format!("這個圖庫是較新版本建立的（{version}）")));
        }
        if version < SCHEMA.len() {
            if version > 0 {
                back_up(&db, &dir.join(format!("library-{version}.sqlite")))?;
            }
            let tx = db.transaction()?;
            for step in &SCHEMA[version..] {
                tx.execute_batch(step)?;
            }
            tx.pragma_update(None, "user_version", SCHEMA.len() as u32)?;
            tx.commit()?;
        }
        let store = Store { db: Mutex::new(db), dir: dir.into() };
        store.retry_codec()?;
        Ok(store)
    }

    pub fn retry_codec(&self) -> Result<()> {
        self.db().execute("DELETE FROM skipped WHERE why='codec'", [])?;
        Ok(())
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn thumb(&self, hash: &str, tier: u32) -> PathBuf {
        self.dir.join("thumbs").join(&hash[..2]).join(format!("{hash}-{tier}.jpg"))
    }

    /// The first frame of a video, which stands in for it wherever a picture is needed.
    pub fn still(&self, hash: &str) -> PathBuf {
        self.dir.join("stills").join(format!("{hash}.jpg"))
    }

    pub fn write_thumbs(&self, hash: &str, a: &Analysis) -> Result<()> {
        for (tier, data) in TIERS.into_iter().zip(&a.thumbs) {
            write(&self.thumb(hash, tier), data)?;
        }
        Ok(())
    }

    pub fn settings(&self) -> Result<Settings> {
        let s: Option<String> = self.db().query_row("SELECT data FROM setting", [], |r| r.get(0)).optional()?;
        Ok(s.map_or_else(Settings::default, |s| json(&s)))
    }

    pub fn set_settings(&self, s: &Settings) -> Result<()> {
        self.db().execute("INSERT OR REPLACE INTO setting VALUES(1,?1)", [serde_json::to_string(s).expect("settings always serialize to JSON")])?;
        Ok(())
    }

    pub fn add_folder(&self, path: &Path, min_width: u32) -> Result<i64> {
        let db = self.db();
        db.execute("INSERT INTO folder(path,min_width) VALUES(?1,?2) ON CONFLICT(path) DO NOTHING", params![text(path)?, min_width])?;
        Ok(db.query_row("SELECT id FROM folder WHERE path=?1", [text(path)?], |r| r.get(0))?)
    }

    pub fn folders(&self) -> Result<Vec<Folder>> {
        let db = self.db();
        let mut q = db.prepare("SELECT id,path,min_width,online FROM folder ORDER BY id")?;
        let rows = q.query_map([], |r| Ok(Folder { id: r.get(0)?, path: r.get::<_, String>(1)?.into(), min_width: r.get(2)?, online: r.get(3)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_online(&self, folder: i64, online: bool) -> Result<()> {
        self.db().execute("UPDATE folder SET online=?2 WHERE id=?1", params![folder, online])?;
        Ok(())
    }

    /// How many pictures each folder has. Missing files don't count, unless the whole folder is gone, then all do.
    pub fn tally(&self) -> Result<HashMap<i64, usize>> {
        let db = self.db();
        let mut q = db.prepare("SELECT f.id,COUNT(*) FROM folder f JOIN image i ON i.folder=f.id AND (i.missing=0 OR f.online=0) GROUP BY f.id")?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as usize)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Narrow pictures already in the library are removed too, except ones in an album or hung. A looser limit needs a rescan to add them back.
    pub fn set_min_width(&self, folder: i64, min_width: u32) -> Result<Vec<Taken>> {
        let mut keep: HashSet<i64> = self.walls()?.into_iter().map(|w| w.image).collect();
        {
            let db = self.db();
            db.execute("UPDATE folder SET min_width=?2 WHERE id=?1", params![folder, min_width])?;
            db.execute("DELETE FROM skipped WHERE why='narrow'", [])?;
            let mut q = db.prepare("SELECT DISTINCT image FROM album_image")?;
            keep.extend(q.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<i64>>>()?);
        }
        let out = |i: &Image| i.folder == Some(folder) && i.width < min_width && !keep.contains(&i.id);
        let taken = self.take(&self.images()?.iter().filter(|i| out(i)).map(|i| i.id).collect::<Vec<_>>(), false)?;
        for Taken { image: i, .. } in &taken {
            self.skip(&i.path, Stamp { bytes: i.bytes, modified: i.modified }, Skip::Narrow)?;
        }
        Ok(taken)
    }

    pub fn remove_folder(&self, folder: i64) -> Result<Vec<Taken>> {
        let ids: Vec<i64> = self.images()?.iter().filter(|i| i.folder == Some(folder)).map(|i| i.id).collect();
        let taken = self.take(&ids, false)?;
        self.db().execute("DELETE FROM folder WHERE id=?1", [folder])?;
        Ok(taken)
    }

    pub fn put_folder(&self, f: &Folder) -> Result<()> {
        self.db().execute("INSERT OR IGNORE INTO folder(id,path,min_width,online) VALUES(?1,?2,?3,?4)", params![f.id, text(&f.path)?, f.min_width, f.online])?;
        Ok(())
    }

    pub fn move_folder(&self, folder: i64, to: &Path) -> Result<()> {
        if self.folders()?.iter().any(|f| f.path == to && f.id != folder) {
            return Err(Error::Listed(to.into()));
        }
        self.db().execute("UPDATE folder SET path=?2 WHERE id=?1", params![folder, text(to)?])?;
        Ok(())
    }

    pub fn images(&self) -> Result<Vec<Image>> {
        let db = self.db();
        let mut q = db.prepare(&format!("SELECT {COLUMNS} FROM image ORDER BY id"))?;
        let rows = q.query_map([], image)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn image(&self, id: i64) -> Result<Image> {
        self.db()
            .query_row(&format!("SELECT {COLUMNS} FROM image WHERE id=?1"), [id], image)
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("圖片 {id}")))
    }

    pub fn find_by_hash(&self, hash: &str) -> Result<Vec<Image>> {
        let db = self.db();
        let mut q = db.prepare(&format!("SELECT {COLUMNS} FROM image WHERE hash=?1 ORDER BY id"))?;
        let rows = q.query_map([hash], image)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn put_image(&self, path: &Path, folder: Option<i64>, hash: &str, s: Stamp, a: &Analysis, now: Timestamp) -> Result<(i64, bool)> {
        let palette = serde_json::to_string(&a.palette).expect("main colors always serialize to JSON");
        let db = self.db();
        let old: Option<i64> = db.query_row("SELECT id FROM image WHERE path=?1", [text(path)?], |r| r.get(0)).optional()?;
        let id = db.query_row(
            "INSERT INTO image(path,folder,hash,bytes,modified,width,height,l,a,b,palette,print,added,seconds)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)
             ON CONFLICT(path) DO UPDATE SET hash=?3,bytes=?4,modified=?5,width=?6,height=?7,l=?8,a=?9,b=?10,palette=?11,print=?12,seconds=?14,missing=0
             RETURNING id",
            params![
                text(path)?, folder, hash, s.bytes as i64, s.modified, a.size.0, a.size.1,
                a.average.l, a.average.a, a.average.b, palette, a.print.to_bytes(), now.as_millisecond(), a.seconds
            ],
            |r| r.get(0),
        )?;
        db.execute("DELETE FROM skipped WHERE path=?1", [text(path)?])?;
        Ok((id, old.is_none()))
    }

    pub fn move_image(&self, i: &Image, to: &Path, folder: Option<i64>, s: Stamp) -> Result<bool> {
        let n = self.db().execute(
            "UPDATE image SET path=?3,folder=?4,bytes=?5,modified=?6,missing=0
             WHERE id=?1 AND path=?2 AND NOT EXISTS(SELECT 1 FROM image WHERE path=?3)",
            params![i.id, text(&i.path)?, text(to)?, folder, s.bytes as i64, s.modified],
        )?;
        Ok(n > 0)
    }

    /// Either everything is changed or nothing is.
    pub fn place(&self, images: &[Image]) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        for i in images {
            tx.execute(
                "UPDATE image SET path=?2,folder=(SELECT id FROM folder WHERE id=?3),bytes=?4,modified=?5,missing=?6 WHERE id=?1",
                params![i.id, text(&i.path)?, i.folder, i.bytes as i64, i.modified, i.missing],
            )?;
        }
        Ok(tx.commit()?)
    }

    pub fn set_missing(&self, ids: &[i64], missing: bool) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        for id in ids {
            tx.execute("UPDATE image SET missing=?2 WHERE id=?1", params![id, missing])?;
        }
        Ok(tx.commit()?)
    }

    pub(crate) fn join_folders(&self, joined: &[(i64, i64)]) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        for (id, folder) in joined {
            tx.execute("UPDATE image SET folder=?2 WHERE id=?1", [id, folder])?;
        }
        Ok(tx.commit()?)
    }

    pub fn set_focus(&self, id: i64, f: Focus) -> Result<()> {
        self.db().execute("UPDATE image SET focus_x=?2,focus_y=?3 WHERE id=?1", params![id, f.x.clamp(0.0, 1.0), f.y.clamp(0.0, 1.0)])?;
        Ok(())
    }

    pub fn set_hidden(&self, id: i64, hidden: bool) -> Result<()> {
        self.db().execute("UPDATE image SET hidden=?2 WHERE id=?1", params![id, hidden])?;
        Ok(())
    }

    pub fn mark_used(&self, id: i64, now: Timestamp) -> Result<()> {
        self.db().execute("UPDATE image SET used=used+1,used_at=?2 WHERE id=?1", params![id, now.as_millisecond()])?;
        Ok(())
    }

    pub fn remove_images(&self, ids: &[i64]) -> Result<Vec<Taken>> {
        self.take(ids, true)
    }

    pub(crate) fn take(&self, ids: &[i64], remember: bool) -> Result<Vec<Taken>> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let mut out = vec![];
        for id in ids {
            let Some(i) = tx.query_row(&format!("SELECT {COLUMNS} FROM image WHERE id=?1"), [id], image).optional()? else { continue };
            let albums = places(&tx, *id)?;
            if remember {
                tx.execute(
                    "INSERT INTO skipped VALUES(?1,?2,?3,'removed') ON CONFLICT(path) DO UPDATE SET why='removed'",
                    params![text(&i.path)?, i.bytes as i64, i.modified],
                )?;
            }
            tx.execute("DELETE FROM image WHERE id=?1", [id])?;
            out.push(Taken { image: i, albums });
        }
        tx.commit()?;
        Ok(out)
    }

    pub fn put_back(&self, taken: &[Taken]) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        for Taken { image: i, albums } in taken {
            let path = text(&i.path)?;
            tx.execute("DELETE FROM skipped WHERE path=?1", [path])?;
            let mut albums = albums.clone();
            if let Some(twin) = tx.query_row("SELECT id FROM image WHERE path=?1 AND id<>?2", params![path, i.id], |r| r.get(0)).optional()? {
                albums.extend(places(&tx, twin)?);
                tx.execute("DELETE FROM image WHERE id=?1", [twin])?;
            }
            tx.execute(
                &format!("INSERT INTO image({COLUMNS}) VALUES(?1,?2,(SELECT id FROM folder WHERE id=?3),?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21) ON CONFLICT(id) DO NOTHING"),
                params![
                    i.id, path, i.folder, i.hash, i.bytes as i64, i.modified, i.width, i.height, i.average.l, i.average.a, i.average.b,
                    serde_json::to_string(&i.palette).expect("main colors always serialize to JSON"), i.print.to_bytes(), i.added.as_millisecond(), i.missing,
                    i.used, i.used_at.map(|t| t.as_millisecond()), i.focus.x, i.focus.y, i.hidden, i.seconds
                ],
            )?;
            for (album, pos) in albums {
                tx.execute("INSERT INTO album_image SELECT id,?2,?3 FROM album WHERE id=?1 ON CONFLICT DO NOTHING", [album, i.id, pos])?;
            }
        }
        Ok(tx.commit()?)
    }

    pub fn skip(&self, path: &Path, s: Stamp, why: Skip) -> Result<()> {
        self.db().execute(
            "INSERT INTO skipped VALUES(?1,?2,?3,?4) ON CONFLICT(path) DO UPDATE SET bytes=?2,modified=?3,why=?4",
            params![text(path)?, s.bytes as i64, s.modified, why.text()],
        )?;
        Ok(())
    }

    pub fn unskip(&self, path: &Path) -> Result<()> {
        self.db().execute("DELETE FROM skipped WHERE path=?1", [text(path)?])?;
        Ok(())
    }

    pub fn skipped(&self) -> Result<Vec<(PathBuf, Stamp, bool)>> {
        let db = self.db();
        let mut q = db.prepare("SELECT path,bytes,modified,why FROM skipped")?;
        let rows = q.query_map([], |r| {
            let s = Stamp { bytes: r.get::<_, i64>(1)? as u64, modified: r.get(2)? };
            Ok((r.get::<_, String>(0)?.into(), s, r.get::<_, String>(3)? == "removed"))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Returns only what was added this time; hand it to `ask_again` to undo.
    pub fn keep_both(&self, ids: &[i64]) -> Result<Vec<(i64, i64)>> {
        let (db, mut new) = (self.db(), vec![]);
        for (n, a) in ids.iter().enumerate() {
            for b in &ids[n + 1..] {
                let (a, b) = (*a.min(b), *a.max(b));
                if db.execute("INSERT OR IGNORE INTO keep_both VALUES(?1,?2)", [a, b])? > 0 {
                    new.push((a, b));
                }
            }
        }
        Ok(new)
    }

    pub fn ask_again(&self, pairs: &[(i64, i64)]) -> Result<()> {
        let db = self.db();
        for (a, b) in pairs {
            db.execute("DELETE FROM keep_both WHERE a=?1 AND b=?2", [a, b])?;
        }
        Ok(())
    }

    pub fn kept(&self) -> Result<Vec<(i64, i64)>> {
        let db = self.db();
        let mut q = db.prepare("SELECT a,b FROM keep_both")?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn create_album(&self, name: &str, images: &[i64]) -> Result<i64> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let plan = serde_json::to_string(&Schedule::default()).expect("a schedule always serializes to JSON");
        tx.execute("INSERT INTO album(name,schedule) VALUES(?1,?2)", params![name, plan])?;
        let id = tx.last_insert_rowid();
        append(&tx, id, images)?;
        tx.commit()?;
        Ok(id)
    }

    pub fn albums(&self) -> Result<Vec<Album>> {
        let db = self.db();
        let mut q = db.prepare("SELECT id,name,schedule,turned FROM album ORDER BY id")?;
        let rows = q.query_map([], |r| {
            Ok(Album { id: r.get(0)?, name: r.get(1)?, schedule: json(&r.get::<_, String>(2)?), turned: r.get::<_, Option<i64>>(3)?.map(time) })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn album(&self, id: i64) -> Result<Album> {
        self.albums()?.into_iter().find(|a| a.id == id).ok_or_else(|| Error::NotFound(format!("合輯 {id}")))
    }

    pub fn rename_album(&self, id: i64, name: &str) -> Result<()> {
        self.db().execute("UPDATE album SET name=?2 WHERE id=?1", params![id, name])?;
        Ok(())
    }

    pub fn set_schedule(&self, id: i64, s: Schedule) -> Result<()> {
        self.db().execute("UPDATE album SET schedule=?2 WHERE id=?1", params![id, serde_json::to_string(&s).expect("a schedule always serializes to JSON")])?;
        Ok(())
    }

    pub fn delete_album(&self, id: i64) -> Result<Gone> {
        let gone = Gone { album: self.album(id)?, images: self.album_images(id)?, round: self.round(id)? };
        self.db().execute("DELETE FROM album WHERE id=?1", [id])?;
        Ok(gone)
    }

    pub fn put_album(&self, g: &Gone) -> Result<()> {
        let (plan, round) = (serde_json::to_string(&g.album.schedule).expect("a schedule always serializes to JSON"), serde_json::to_string(&g.round).expect("a rotation record always serializes to JSON"));
        let mut db = self.db();
        let tx = db.transaction()?;
        tx.execute(
            "INSERT INTO album(id,name,schedule,round,turned) VALUES(?1,?2,?3,?4,?5)",
            params![g.album.id, g.album.name, plan, round, g.album.turned.map(|t| t.as_millisecond())],
        )?;
        replace(&tx, g.album.id, &g.images)?;
        Ok(tx.commit()?)
    }

    pub fn add_to_album(&self, album: i64, images: &[i64]) -> Result<usize> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let n = append(&tx, album, images)?;
        tx.commit()?;
        Ok(n)
    }

    pub fn remove_from_album(&self, album: i64, images: &[i64]) -> Result<()> {
        let db = self.db();
        for i in images {
            db.execute("DELETE FROM album_image WHERE album=?1 AND image=?2", [album, *i])?;
        }
        Ok(())
    }

    pub fn album_images(&self, album: i64) -> Result<Vec<i64>> {
        let db = self.db();
        let mut q = db.prepare("SELECT image FROM album_image WHERE album=?1 ORDER BY pos,image")?;
        let rows = q.query_map([album], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_album_images(&self, album: i64, images: &[i64]) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        replace(&tx, album, images)?;
        Ok(tx.commit()?)
    }

    pub fn reorder_album(&self, album: i64, order: &[i64]) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        for (n, i) in order.iter().enumerate() {
            tx.execute("UPDATE album_image SET pos=?3 WHERE album=?1 AND image=?2", params![album, i, n as i64 + 1])?;
        }
        Ok(tx.commit()?)
    }

    pub fn round(&self, album: i64) -> Result<Round> {
        Ok(json(&self.db().query_row("SELECT round FROM album WHERE id=?1", [album], |r| r.get::<_, String>(0))?))
    }

    pub fn turned(&self, album: i64, round: &Round, now: Timestamp) -> Result<()> {
        let round = serde_json::to_string(round).expect("a rotation record always serializes to JSON");
        self.db().execute("UPDATE album SET round=?2,turned=?3 WHERE id=?1", params![album, round, now.as_millisecond()])?;
        Ok(())
    }

    pub fn walls(&self) -> Result<Vec<Wall>> {
        let db = self.db();
        let mut q = db.prepare("SELECT display,target,image,file,changed FROM wall ORDER BY display")?;
        let rows = q.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get(2)?, r.get::<_, String>(3)?, r.get(4)?))
        })?;
        let mut out = vec![];
        for row in rows {
            let (display, target, image, file, changed) = row?;
            if let Ok(target) = serde_json::from_str(&target) {
                out.push(Wall { display, target, image, file: file.into(), changed: time(changed) });
            }
        }
        Ok(out)
    }

    pub fn wall(&self, display: &str) -> Result<Option<Wall>> {
        Ok(self.walls()?.into_iter().find(|w| w.display == display))
    }

    pub fn set_wall(&self, w: &Wall) -> Result<()> {
        self.db().execute(
            "INSERT OR REPLACE INTO wall VALUES(?1,?2,?3,?4,?5)",
            params![w.display, serde_json::to_string(&w.target).expect("a target always serializes to JSON"), w.image, text(&w.file)?, w.changed.as_millisecond()],
        )?;
        Ok(())
    }

    pub fn clear_wall(&self, display: &str) -> Result<()> {
        self.db().execute("DELETE FROM wall WHERE display=?1", [display])?;
        Ok(())
    }

    /// The one Seren replaced. Other Spaces may still show it, so it must not count as the user's change.
    pub(crate) fn saw(&self, display: &str, file: &Path) -> Result<()> {
        self.db().execute("INSERT OR IGNORE INTO shown VALUES(?1,?2)", params![display, file.to_string_lossy()])?;
        Ok(())
    }
    pub(crate) fn shown(&self, display: &str) -> Result<Vec<PathBuf>> {
        let db = self.db();
        let mut q = db.prepare("SELECT file FROM shown WHERE display=?1")?;
        let rows = q.query_map([display], |r| Ok(r.get::<_, String>(0)?.into()))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub(crate) fn forget_shown(&self, display: &str) -> Result<()> {
        self.db().execute("DELETE FROM shown WHERE display=?1", [display])?;
        Ok(())
    }

    /// Screens that should be put back but haven't been yet.
    pub(crate) fn owe(&self, display: &str, data: &str) -> Result<()> {
        self.db().execute("INSERT OR REPLACE INTO owed VALUES(?1,?2)", [display, data])?;
        Ok(())
    }
    pub(crate) fn owed(&self) -> Result<Vec<String>> {
        let db = self.db();
        let mut q = db.prepare("SELECT data FROM owed")?;
        let rows = q.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub(crate) fn paid(&self, display: &str) -> Result<()> {
        self.db().execute("DELETE FROM owed WHERE display=?1", [display])?;
        Ok(())
    }
}

pub(crate) fn write(path: &Path, data: &[u8]) -> Result<()> {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let dir = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir).at(dir)?;
    let tmp = path.with_extension(format!("tmp{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    fs::write(&tmp, data).at(&tmp)?;
    fs::rename(&tmp, path).at(path)
}

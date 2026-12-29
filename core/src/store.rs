//! 圖庫的資料。只記得檔案在哪裡，不搬動、不改名、不刪除使用者的檔案。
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
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
};

#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub id: i64,
    pub path: PathBuf,
    /// 從哪個資料夾來的。單獨加進來的圖沒有。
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
    /// 檔案不在原來的位置了。
    pub missing: bool,
    pub used: u32,
    pub used_at: Option<Timestamp>,
    pub focus: Focus,
    /// 「這張以後別再出現」：輪播時跳過。
    pub hidden: bool,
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
    /// 只收寬度超過這個像素的圖，0 是全收。
    pub min_width: u32,
    /// 資料夾本身讀得到。外接硬碟沒接上時是 false。
    pub online: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Album {
    pub id: i64,
    pub name: String,
    pub schedule: Schedule,
    /// 上次輪播換圖的時間。
    pub turned: Option<Timestamp>,
}

/// 刪掉的合輯，和復原它需要的東西。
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
    /// 這張圖橫跨所有螢幕，這裡是其中一塊。
    Span(i64),
}

/// 離開圖庫的一張圖，和復原它需要的東西。
#[derive(Clone, Debug, PartialEq)]
pub struct Taken {
    pub image: Image,
    /// (合輯, 在裡面的位置)
    pub albums: Vec<(i64, i64)>,
}

/// 某個螢幕現在該掛什麼。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wall {
    pub display: String,
    pub target: Target,
    pub image: i64,
    /// 真正交給系統的檔案，可能是原圖，也可能是裁好的。
    pub file: PathBuf,
    pub changed: Timestamp,
}

/// 掃描時不收的檔案，記下來下次就不用再讀一遍。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Skip {
    /// 使用者從圖庫移除的。
    Removed,
    Narrow,
    Broken,
    /// 少了解碼的元件。每次啟動會再試一次。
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

/// 掃描時認檔案用的：同樣的路徑、大小、修改時間就不用重讀。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub bytes: u64,
    pub modified: i64,
}

/// 會影響桌布怎麼換的設定。介面自己的（例如縮圖大小）不放這裡。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// 「暫停所有輪播」。
    pub paused: bool,
    /// 用電池時暫停輪播，插上電源後接著換。
    pub battery_pause: bool,
    /// 切換空間時補上同一張。只有 mac 有。
    pub follow_spaces: bool,
    /// 鎖定畫面跟著主螢幕換。只有 Windows 有，mac 本來就會跟著。
    pub lock_screen: bool,
    /// 相鄰兩個螢幕，畫面和畫面之間隔幾公釐（兩邊的邊框加起來）。系統不提供，要由使用者調。
    pub gap: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { paused: false, battery_pause: true, follow_spaces: true, lock_screen: true, gap: 16.0 }
    }
}

pub struct Store {
    db: Mutex<Connection>,
    dir: PathBuf,
}

/// 編號用過就不再用（AUTOINCREMENT）：刪掉的圖可能會復原，螢幕和輪播紀錄也還記得舊編號。
const SCHEMA: &str = "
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
";

const COLUMNS: &str = "id,path,folder,hash,bytes,modified,width,height,l,a,b,palette,print,added,missing,used,used_at,focus_x,focus_y,hidden";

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
    })
}

fn time(ms: i64) -> Timestamp {
    Timestamp::from_millisecond(ms).unwrap_or(Timestamp::UNIX_EPOCH)
}
/// 欄位都是這個程式自己寫的；萬一壞了，用預設值好過打不開圖庫。
fn json<T: serde::de::DeserializeOwned + Default>(s: &str) -> T {
    serde_json::from_str(s).unwrap_or_default()
}
/// 這張圖在哪些合輯的哪個位置。
fn places(db: &Connection, image: i64) -> rusqlite::Result<Vec<(i64, i64)>> {
    db.prepare("SELECT album,pos FROM album_image WHERE image=?1")?.query_map([image], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
}
fn text(p: &Path) -> Result<&str> {
    p.to_str().ok_or_else(|| Error::NotFound(p.display().to_string()))
}

impl Store {
    /// 打開 `dir` 裡的圖庫，沒有就建立。縮圖和裁好的桌布也放在這裡。
    pub fn open(dir: &Path) -> Result<Self> {
        fs::create_dir_all(dir).at(dir)?;
        let mut db = Connection::open(dir.join("library.sqlite"))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        db.pragma_update(None, "foreign_keys", true)?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        let version: i32 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
        match version {
            0 => {
                let tx = db.transaction()?;
                tx.execute_batch(SCHEMA)?;
                tx.pragma_update(None, "user_version", 1)?;
                tx.commit()?;
            }
            1 => {}
            v => return Err(Error::NotFound(format!("這個圖庫是較新版本建立的（{v}）"))),
        }
        let store = Store { db: Mutex::new(db), dir: dir.into() };
        store.retry_codec()?;
        Ok(store)
    }

    /// 剛裝好解碼的元件：之前讀不了的，下次掃描會再試。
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

    /// 縮圖以內容命名，檔案搬家或重複都不用重做。
    pub fn thumb(&self, hash: &str, tier: u32) -> PathBuf {
        self.dir.join("thumbs").join(&hash[..2]).join(format!("{hash}-{tier}.jpg"))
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
        self.db().execute("INSERT OR REPLACE INTO setting VALUES(1,?1)", [serde_json::to_string(s).expect("設定一定能轉成 JSON")])?;
        Ok(())
    }

    // ── 資料夾 ──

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

    /// 改了門檻，之前嫌太窄的要重新考慮。已經在圖庫裡的不動。
    pub fn set_min_width(&self, folder: i64, min_width: u32) -> Result<()> {
        let db = self.db();
        db.execute("UPDATE folder SET min_width=?2 WHERE id=?1", params![folder, min_width])?;
        db.execute("DELETE FROM skipped WHERE why='narrow'", [])?;
        Ok(())
    }

    /// 不再收這個資料夾，它的圖也離開圖庫。檔案不動。回傳離開了幾張。
    pub fn remove_folder(&self, folder: i64) -> Result<usize> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let n = tx.query_row("SELECT COUNT(*) FROM image WHERE folder=?1", [folder], |r| r.get::<_, i64>(0))?;
        tx.execute("DELETE FROM folder WHERE id=?1", [folder])?;
        tx.commit()?;
        Ok(n as usize)
    }

    // ── 圖片 ──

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

    /// 新增；路徑已經在圖庫裡就更新內容，編號、合輯和使用次數都保留。回傳 (編號, 是不是新的)。
    pub fn put_image(&self, path: &Path, folder: Option<i64>, hash: &str, s: Stamp, a: &Analysis, now: Timestamp) -> Result<(i64, bool)> {
        let palette = serde_json::to_string(&a.palette).expect("主色一定能轉成 JSON");
        let db = self.db();
        let old: Option<i64> = db.query_row("SELECT id FROM image WHERE path=?1", [text(path)?], |r| r.get(0)).optional()?;
        let id = db.query_row(
            "INSERT INTO image(path,folder,hash,bytes,modified,width,height,l,a,b,palette,print,added)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
             ON CONFLICT(path) DO UPDATE SET hash=?3,bytes=?4,modified=?5,width=?6,height=?7,l=?8,a=?9,b=?10,palette=?11,print=?12,missing=0
             RETURNING id",
            params![
                text(path)?, folder, hash, s.bytes as i64, s.modified, a.size.0, a.size.1,
                a.average.l, a.average.a, a.average.b, palette, a.print.to_bytes(), now.as_millisecond()
            ],
            |r| r.get(0),
        )?;
        db.execute("DELETE FROM skipped WHERE path=?1", [text(path)?])?;
        Ok((id, old.is_none()))
    }

    /// 檔案搬到 `to` 了，合輯和使用紀錄跟著走。
    /// `to` 已經是圖庫裡的另一張，或這張剛被別人移走時，什麼都不做並回傳 false。
    pub fn move_image(&self, i: &Image, to: &Path, folder: Option<i64>, s: Stamp) -> Result<bool> {
        let n = self.db().execute(
            "UPDATE image SET path=?3,folder=?4,bytes=?5,modified=?6,missing=0
             WHERE id=?1 AND path=?2 AND NOT EXISTS(SELECT 1 FROM image WHERE path=?3)",
            params![i.id, text(&i.path)?, text(to)?, folder, s.bytes as i64, s.modified],
        )?;
        Ok(n > 0)
    }

    pub fn set_missing(&self, ids: &[i64], missing: bool) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        for id in ids {
            tx.execute("UPDATE image SET missing=?2 WHERE id=?1", params![id, missing])?;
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

    /// 真的掛上去之後才算用過。
    pub fn mark_used(&self, id: i64, now: Timestamp) -> Result<()> {
        self.db().execute("UPDATE image SET used=used+1,used_at=?2 WHERE id=?1", params![id, now.as_millisecond()])?;
        Ok(())
    }

    /// 離開圖庫，檔案不動。會記住，下次掃描不會又跑回來。回傳的東西給 `put_back` 復原用。
    pub fn remove_images(&self, ids: &[i64]) -> Result<Vec<Taken>> {
        self.take(ids, true)
    }

    /// `remember` 是掃描時要不要記得別再收。已經不在圖庫裡的略過。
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

    /// 復原 `remove_images`：編號、使用紀錄、在合輯裡的位置都和之前一樣。
    pub fn put_back(&self, taken: &[Taken]) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        for Taken { image: i, albums } in taken {
            let path = text(&i.path)?;
            tx.execute("DELETE FROM skipped WHERE path=?1", [path])?;
            // 這段期間又被掃進來過的話，用原來的那筆取代，它才有紀錄
            let mut albums = albums.clone();
            if let Some(twin) = tx.query_row("SELECT id FROM image WHERE path=?1 AND id<>?2", params![path, i.id], |r| r.get(0)).optional()? {
                albums.extend(places(&tx, twin)?);
                tx.execute("DELETE FROM image WHERE id=?1", [twin])?;
            }
            tx.execute(
                &format!("INSERT INTO image({COLUMNS}) VALUES(?1,?2,(SELECT id FROM folder WHERE id=?3),?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20) ON CONFLICT(id) DO NOTHING"),
                params![
                    i.id, path, i.folder, i.hash, i.bytes as i64, i.modified, i.width, i.height, i.average.l, i.average.a, i.average.b,
                    serde_json::to_string(&i.palette).expect("主色一定能轉成 JSON"), i.print.to_bytes(), i.added.as_millisecond(), i.missing,
                    i.used, i.used_at.map(|t| t.as_millisecond()), i.focus.x, i.focus.y, i.hidden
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

    /// 取消「移除」，下次掃描或加入時就會再收。
    pub fn unskip(&self, path: &Path) -> Result<()> {
        self.db().execute("DELETE FROM skipped WHERE path=?1", [text(path)?])?;
        Ok(())
    }

    /// (路徑, 戳記, 是不是使用者移除的)
    pub fn skipped(&self) -> Result<Vec<(PathBuf, Stamp, bool)>> {
        let db = self.db();
        let mut q = db.prepare("SELECT path,bytes,modified,why FROM skipped")?;
        let rows = q.query_map([], |r| {
            let s = Stamp { bytes: r.get::<_, i64>(1)? as u64, modified: r.get(2)? };
            Ok((r.get::<_, String>(0)?.into(), s, r.get::<_, String>(3)? == "removed"))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// 「兩張都留」：這組以後不再提醒。
    pub fn keep_both(&self, ids: &[i64]) -> Result<()> {
        let db = self.db();
        for (n, a) in ids.iter().enumerate() {
            for b in &ids[n + 1..] {
                db.execute("INSERT OR IGNORE INTO keep_both VALUES(?1,?2)", [a.min(b), a.max(b)])?;
            }
        }
        Ok(())
    }

    pub fn kept(&self) -> Result<Vec<(i64, i64)>> {
        let db = self.db();
        let mut q = db.prepare("SELECT a,b FROM keep_both")?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ── 合輯 ──

    pub fn create_album(&self, name: &str, images: &[i64]) -> Result<i64> {
        let id = {
            let db = self.db();
            let plan = serde_json::to_string(&Schedule::default()).expect("排程一定能轉成 JSON");
            db.execute("INSERT INTO album(name,schedule) VALUES(?1,?2)", params![name, plan])?;
            db.last_insert_rowid()
        };
        self.add_to_album(id, images)?;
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
        self.db().execute("UPDATE album SET schedule=?2 WHERE id=?1", params![id, serde_json::to_string(&s).expect("排程一定能轉成 JSON")])?;
        Ok(())
    }

    /// 圖還在圖庫裡，只是合輯沒了。掛著它的螢幕要先用 `Engine::release` 放開。
    /// 回傳的東西給 `put_album` 復原用。
    pub fn delete_album(&self, id: i64) -> Result<Gone> {
        let gone = Gone { album: self.album(id)?, images: self.album_images(id)?, round: self.round(id)? };
        self.db().execute("DELETE FROM album WHERE id=?1", [id])?;
        Ok(gone)
    }

    /// 復原 `delete_album`，編號和之前一樣。
    pub fn put_album(&self, g: &Gone) -> Result<()> {
        let (plan, round) = (serde_json::to_string(&g.album.schedule).expect("排程一定能轉成 JSON"), serde_json::to_string(&g.round).expect("輪播紀錄一定能轉成 JSON"));
        self.db().execute(
            "INSERT INTO album(id,name,schedule,round,turned) VALUES(?1,?2,?3,?4,?5)",
            params![g.album.id, g.album.name, plan, round, g.album.turned.map(|t| t.as_millisecond())],
        )?;
        self.set_album_images(g.album.id, &g.images)
    }

    /// 接在後面。本來就在的不會重複，回傳真的加進幾張。
    pub fn add_to_album(&self, album: i64, images: &[i64]) -> Result<usize> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let mut n = 0;
        for i in images {
            n += tx.execute(
                "INSERT INTO album_image SELECT ?1,?2,COALESCE(MAX(pos),0)+1 FROM album_image WHERE album=?1 ON CONFLICT DO NOTHING",
                [album, *i],
            )?;
        }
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

    /// 照使用者排的順序。
    pub fn album_images(&self, album: i64) -> Result<Vec<i64>> {
        let db = self.db();
        let mut q = db.prepare("SELECT image FROM album_image WHERE album=?1 ORDER BY pos,image")?;
        let rows = q.query_map([album], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// 合輯裡就是這些圖、這個順序。已經不在圖庫裡的略過。
    pub fn set_album_images(&self, album: i64, images: &[i64]) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        tx.execute("DELETE FROM album_image WHERE album=?1", [album])?;
        for (n, i) in images.iter().enumerate() {
            tx.execute("INSERT INTO album_image SELECT ?1,id,?3 FROM image WHERE id=?2 ON CONFLICT DO NOTHING", [album, *i, n as i64 + 1])?;
        }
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
        let round = serde_json::to_string(round).expect("輪播紀錄一定能轉成 JSON");
        self.db().execute("UPDATE album SET round=?2,turned=?3 WHERE id=?1", params![album, round, now.as_millisecond()])?;
        Ok(())
    }

    // ── 螢幕上掛的 ──

    pub fn walls(&self) -> Result<Vec<Wall>> {
        let db = self.db();
        let mut q = db.prepare("SELECT display,target,image,file,changed FROM wall ORDER BY display")?;
        let rows = q.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get(2)?, r.get::<_, String>(3)?, r.get(4)?))
        })?;
        let mut out = vec![];
        for row in rows {
            let (display, target, image, file, changed) = row?;
            // 看不懂的就當作沒掛，不影響其他螢幕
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
            params![w.display, serde_json::to_string(&w.target).expect("目標一定能轉成 JSON"), w.image, text(&w.file)?, w.changed.as_millisecond()],
        )?;
        Ok(())
    }

    pub fn clear_wall(&self, display: &str) -> Result<()> {
        self.db().execute("DELETE FROM wall WHERE display=?1", [display])?;
        Ok(())
    }
}

/// 先寫暫存檔再改名，中途當掉不會留下半截的檔案。
pub(crate) fn write(path: &Path, data: &[u8]) -> Result<()> {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let dir = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir).at(dir)?;
    let tmp = path.with_extension(format!("tmp{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    fs::write(&tmp, data).at(&tmp)?;
    fs::rename(&tmp, path).at(path)
}

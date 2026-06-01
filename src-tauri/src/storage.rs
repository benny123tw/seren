use crate::wallpaper_application::{DisplayTarget, PlatformResult, WallpaperUsageEntry};
use crate::wallpaper_library::{
    CollectionId, DuplicateGroupId, SerenError, SerenResult, TagKind, WallpaperCollection,
    WallpaperId, WallpaperItem, WallpaperStatus, WallpaperTag,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

pub struct WallpaperRepository {
    connection: Connection,
    data_dir: Option<PathBuf>,
}

impl WallpaperRepository {
    pub fn open(path: impl AsRef<Path>) -> SerenResult<Self> {
        let path = path.as_ref();
        let connection = Connection::open(path).map_err(to_storage_error)?;
        let repository = Self {
            connection,
            data_dir: path.parent().map(Path::to_path_buf),
        };
        repository.migrate()?;
        Ok(repository)
    }

    pub fn open_memory() -> SerenResult<Self> {
        let connection = Connection::open_in_memory().map_err(to_storage_error)?;
        let repository = Self {
            connection,
            data_dir: None,
        };
        repository.migrate()?;
        Ok(repository)
    }

    pub fn thumbnail_path_for_source(&self, source_path: &Path) -> Option<PathBuf> {
        let data_dir = self.data_dir.as_ref()?;
        let stem = source_path
            .file_stem()
            .and_then(|name| name.to_str())
            .map(sanitize_file_stem)
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "wallpaper".into());
        let mut hasher = DefaultHasher::new();
        source_path.hash(&mut hasher);
        let path_hash = hasher.finish();

        Some(
            data_dir
                .join("thumbnails")
                .join(format!("{stem}-{path_hash:016x}.png")),
        )
    }

    pub fn migrate(&self) -> SerenResult<()> {
        self.connection
            .execute_batch(
                "
                PRAGMA foreign_keys = ON;

                CREATE TABLE IF NOT EXISTS wallpapers (
                    id TEXT PRIMARY KEY,
                    status TEXT NOT NULL,
                    source_kind TEXT NOT NULL,
                    source_path TEXT,
                    managed_asset_path TEXT,
                    thumbnail_path TEXT,
                    width INTEGER NOT NULL,
                    height INTEGER NOT NULL,
                    aspect_ratio REAL NOT NULL,
                    dominant_colors_json TEXT NOT NULL,
                    content_hash TEXT NOT NULL,
                    perceptual_hash TEXT,
                    duplicate_group_id TEXT,
                    quality_flags_json TEXT NOT NULL,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL,
                    accepted_at TEXT,
                    rejected_at TEXT,
                    last_applied_at TEXT,
                    use_count INTEGER NOT NULL DEFAULT 0
                );

                CREATE TABLE IF NOT EXISTS duplicate_groups (
                    id TEXT PRIMARY KEY,
                    representative_wallpaper_id TEXT,
                    created_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS tags (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
                    kind TEXT NOT NULL,
                    created_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS collections (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
                    description TEXT,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS wallpaper_tags (
                    wallpaper_id TEXT NOT NULL,
                    tag_id TEXT NOT NULL,
                    PRIMARY KEY (wallpaper_id, tag_id),
                    FOREIGN KEY (wallpaper_id) REFERENCES wallpapers(id) ON DELETE CASCADE,
                    FOREIGN KEY (tag_id) REFERENCES tags(id) ON DELETE CASCADE
                );

                CREATE TABLE IF NOT EXISTS wallpaper_collections (
                    wallpaper_id TEXT NOT NULL,
                    collection_id TEXT NOT NULL,
                    PRIMARY KEY (wallpaper_id, collection_id),
                    FOREIGN KEY (wallpaper_id) REFERENCES wallpapers(id) ON DELETE CASCADE,
                    FOREIGN KEY (collection_id) REFERENCES collections(id) ON DELETE CASCADE
                );

                CREATE TABLE IF NOT EXISTS usage_history (
                    id TEXT PRIMARY KEY,
                    wallpaper_id TEXT NOT NULL,
                    applied_at TEXT NOT NULL,
                    display_target TEXT NOT NULL,
                    platform_result_json TEXT NOT NULL,
                    previous_wallpaper_reference TEXT,
                    FOREIGN KEY (wallpaper_id) REFERENCES wallpapers(id) ON DELETE CASCADE
                );

                CREATE INDEX IF NOT EXISTS idx_wallpapers_status_created
                    ON wallpapers(status, created_at DESC);
                CREATE INDEX IF NOT EXISTS idx_wallpapers_content_hash
                    ON wallpapers(content_hash);
                CREATE INDEX IF NOT EXISTS idx_wallpapers_duplicate_group
                    ON wallpapers(duplicate_group_id);
                CREATE INDEX IF NOT EXISTS idx_usage_history_applied
                    ON usage_history(applied_at DESC);
                ",
            )
            .map_err(to_storage_error)
    }

    pub fn upsert_wallpaper(&self, item: &WallpaperItem) -> SerenResult<()> {
        if let Some(group_id) = &item.duplicate_group_id {
            self.upsert_duplicate_group(group_id, &item.id, &item.created_at)?;
        }

        self.connection
            .execute(
                "
                INSERT INTO wallpapers (
                    id, status, source_kind, source_path, managed_asset_path, thumbnail_path,
                    width, height, aspect_ratio, dominant_colors_json, content_hash,
                    perceptual_hash, duplicate_group_id, quality_flags_json, created_at,
                    updated_at, accepted_at, rejected_at, last_applied_at, use_count
                )
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)
                ON CONFLICT(id) DO UPDATE SET
                    status = excluded.status,
                    source_kind = excluded.source_kind,
                    source_path = excluded.source_path,
                    managed_asset_path = excluded.managed_asset_path,
                    thumbnail_path = excluded.thumbnail_path,
                    width = excluded.width,
                    height = excluded.height,
                    aspect_ratio = excluded.aspect_ratio,
                    dominant_colors_json = excluded.dominant_colors_json,
                    content_hash = excluded.content_hash,
                    perceptual_hash = excluded.perceptual_hash,
                    duplicate_group_id = excluded.duplicate_group_id,
                    quality_flags_json = excluded.quality_flags_json,
                    updated_at = excluded.updated_at,
                    accepted_at = excluded.accepted_at,
                    rejected_at = excluded.rejected_at,
                    last_applied_at = excluded.last_applied_at,
                    use_count = excluded.use_count
                ",
                params![
                    item.id,
                    to_json(&item.status)?,
                    to_json(&item.source_kind)?,
                    path_to_string(&item.source_path),
                    path_to_string(&item.managed_asset_path),
                    path_to_string(&item.thumbnail_path),
                    item.width,
                    item.height,
                    item.aspect_ratio,
                    to_json(&item.dominant_colors)?,
                    item.content_hash,
                    item.perceptual_hash,
                    item.duplicate_group_id,
                    to_json(&item.quality_flags)?,
                    item.created_at,
                    item.updated_at,
                    item.accepted_at,
                    item.rejected_at,
                    item.last_applied_at,
                    item.use_count,
                ],
            )
            .map_err(to_storage_error)?;

        self.replace_wallpaper_tags(&item.id, &item.tags)?;
        self.replace_wallpaper_collections(&item.id, &item.collection_ids)?;
        Ok(())
    }

    pub fn get_wallpaper(&self, id: &str) -> SerenResult<WallpaperItem> {
        self.connection
            .query_row(
                "
                SELECT id, status, source_kind, source_path, managed_asset_path, thumbnail_path,
                    width, height, aspect_ratio, dominant_colors_json, content_hash,
                    perceptual_hash, duplicate_group_id, quality_flags_json, created_at,
                    updated_at, accepted_at, rejected_at, last_applied_at, use_count
                FROM wallpapers
                WHERE id = ?1
                ",
                [id],
                |row| {
                    Ok(WallpaperItem {
                        id: row.get(0)?,
                        status: from_json_string(row.get::<_, String>(1)?)?,
                        source_kind: from_json_string(row.get::<_, String>(2)?)?,
                        source_path: string_to_path(row.get(3)?),
                        managed_asset_path: string_to_path(row.get(4)?),
                        thumbnail_path: string_to_path(row.get(5)?),
                        width: row.get(6)?,
                        height: row.get(7)?,
                        aspect_ratio: row.get(8)?,
                        dominant_colors: from_json_string(row.get::<_, String>(9)?)?,
                        content_hash: row.get(10)?,
                        perceptual_hash: row.get(11)?,
                        duplicate_group_id: row.get(12)?,
                        quality_flags: from_json_string(row.get::<_, String>(13)?)?,
                        created_at: row.get(14)?,
                        updated_at: row.get(15)?,
                        accepted_at: row.get(16)?,
                        rejected_at: row.get(17)?,
                        last_applied_at: row.get(18)?,
                        use_count: row.get(19)?,
                        tags: Vec::new(),
                        collection_ids: Vec::new(),
                    })
                },
            )
            .optional()
            .map_err(to_storage_error)?
            .map(|mut item| {
                item.tags = self.list_wallpaper_tags(&item.id)?;
                item.collection_ids = self.list_wallpaper_collection_ids(&item.id)?;
                Ok::<WallpaperItem, SerenError>(item)
            })
            .transpose()?
            .ok_or_else(|| SerenError::not_found(format!("Wallpaper `{id}` was not found.")))
    }

    pub fn list_wallpapers_by_status(
        &self,
        status: WallpaperStatus,
    ) -> SerenResult<Vec<WallpaperItem>> {
        let status_json = to_json(&status)?;
        let mut statement = self
            .connection
            .prepare(
                "
                SELECT id
                FROM wallpapers
                WHERE status = ?1
                ORDER BY created_at DESC
                ",
            )
            .map_err(to_storage_error)?;
        let ids = statement
            .query_map([status_json], |row| row.get::<_, String>(0))
            .map_err(to_storage_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(to_storage_error)?;

        ids.into_iter().map(|id| self.get_wallpaper(&id)).collect()
    }

    pub fn list_accepted_wallpapers(&self) -> SerenResult<Vec<WallpaperItem>> {
        self.list_wallpapers_by_status(WallpaperStatus::Accepted)
    }

    pub fn known_hashes(&self) -> SerenResult<(Vec<String>, Vec<String>)> {
        let mut statement = self
            .connection
            .prepare(
                "
                SELECT content_hash, perceptual_hash
                FROM wallpapers
                ",
            )
            .map_err(to_storage_error)?;
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
            })
            .map_err(to_storage_error)?;

        let mut content_hashes = Vec::new();
        let mut perceptual_hashes = Vec::new();
        for row in rows {
            let (content_hash, perceptual_hash) = row.map_err(to_storage_error)?;
            content_hashes.push(content_hash);
            if let Some(perceptual_hash) = perceptual_hash {
                perceptual_hashes.push(perceptual_hash);
            }
        }

        Ok((content_hashes, perceptual_hashes))
    }

    pub fn known_source_paths(&self) -> SerenResult<Vec<PathBuf>> {
        let mut statement = self
            .connection
            .prepare(
                "
                SELECT source_path
                FROM wallpapers
                WHERE source_path IS NOT NULL
                ",
            )
            .map_err(to_storage_error)?;
        let rows = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(to_storage_error)?;

        rows.map(|row| row.map(PathBuf::from))
            .collect::<Result<Vec<_>, _>>()
            .map_err(to_storage_error)
    }

    pub fn upsert_tag(&self, tag: &WallpaperTag) -> SerenResult<()> {
        self.connection
            .execute(
                "
                INSERT INTO tags (id, name, kind, created_at)
                VALUES (?1, ?2, ?3, ?4)
                ON CONFLICT(name) DO UPDATE SET kind = excluded.kind
                ",
                params![tag.id, tag.name, to_json(&tag.kind)?, tag.created_at],
            )
            .map_err(to_storage_error)?;
        Ok(())
    }

    pub fn get_tag_by_name(&self, name: &str) -> SerenResult<Option<WallpaperTag>> {
        self.connection
            .query_row(
                "
                SELECT id, name, kind, created_at
                FROM tags
                WHERE name = ?1 COLLATE NOCASE
                ",
                [name],
                |row| {
                    Ok(WallpaperTag {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        kind: from_json_string::<TagKind>(row.get(2)?)?,
                        created_at: row.get(3)?,
                    })
                },
            )
            .optional()
            .map_err(to_storage_error)
    }

    pub fn upsert_collection(&self, collection: &WallpaperCollection) -> SerenResult<()> {
        self.connection
            .execute(
                "
                INSERT INTO collections (id, name, description, created_at, updated_at)
                VALUES (?1, ?2, ?3, ?4, ?5)
                ON CONFLICT(id) DO UPDATE SET
                    name = excluded.name,
                    description = excluded.description,
                    updated_at = excluded.updated_at
                ",
                params![
                    collection.id,
                    collection.name,
                    collection.description,
                    collection.created_at,
                    collection.updated_at,
                ],
            )
            .map_err(to_storage_error)?;
        Ok(())
    }

    pub fn get_collection(&self, id: &str) -> SerenResult<WallpaperCollection> {
        self.connection
            .query_row(
                "
                SELECT id, name, description, created_at, updated_at
                FROM collections
                WHERE id = ?1
                ",
                [id],
                |row| {
                    Ok(WallpaperCollection {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        description: row.get(2)?,
                        created_at: row.get(3)?,
                        updated_at: row.get(4)?,
                    })
                },
            )
            .optional()
            .map_err(to_storage_error)?
            .ok_or_else(|| SerenError::not_found(format!("Collection `{id}` was not found.")))
    }

    pub fn list_collections(&self) -> SerenResult<Vec<WallpaperCollection>> {
        let mut statement = self
            .connection
            .prepare(
                "
                SELECT id, name, description, created_at, updated_at
                FROM collections
                ORDER BY updated_at DESC, name ASC
                ",
            )
            .map_err(to_storage_error)?;

        let rows = statement
            .query_map([], |row| {
                Ok(WallpaperCollection {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    description: row.get(2)?,
                    created_at: row.get(3)?,
                    updated_at: row.get(4)?,
                })
            })
            .map_err(to_storage_error)?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(to_storage_error)
    }

    pub fn delete_collection(&self, id: &str) -> SerenResult<()> {
        self.connection
            .execute("DELETE FROM collections WHERE id = ?1", [id])
            .map_err(to_storage_error)?;
        Ok(())
    }

    pub fn insert_usage_entry(&self, entry: &WallpaperUsageEntry) -> SerenResult<()> {
        self.connection
            .execute(
                "
                INSERT INTO usage_history (
                    id, wallpaper_id, applied_at, display_target, platform_result_json,
                    previous_wallpaper_reference
                )
                VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                ",
                params![
                    entry.id,
                    entry.wallpaper_id,
                    entry.applied_at,
                    to_json(&entry.display_target)?,
                    to_json(&entry.platform_result)?,
                    entry.previous_wallpaper_reference,
                ],
            )
            .map_err(to_storage_error)?;
        Ok(())
    }

    pub fn mark_wallpaper_applied(&self, id: &str, applied_at: &str) -> SerenResult<()> {
        self.connection
            .execute(
                "
                UPDATE wallpapers
                SET last_applied_at = ?2,
                    use_count = use_count + 1,
                    updated_at = ?2
                WHERE id = ?1
                ",
                params![id, applied_at],
            )
            .map_err(to_storage_error)?;
        Ok(())
    }

    pub fn list_usage_history(&self) -> SerenResult<Vec<WallpaperUsageEntry>> {
        let mut statement = self
            .connection
            .prepare(
                "
                SELECT id, wallpaper_id, applied_at, display_target, platform_result_json,
                    previous_wallpaper_reference
                FROM usage_history
                ORDER BY applied_at DESC
                ",
            )
            .map_err(to_storage_error)?;

        let rows = statement
            .query_map([], |row| {
                Ok(WallpaperUsageEntry {
                    id: row.get(0)?,
                    wallpaper_id: row.get(1)?,
                    applied_at: row.get(2)?,
                    display_target: from_json_string::<DisplayTarget>(row.get(3)?)?,
                    platform_result: from_json_string::<PlatformResult>(row.get(4)?)?,
                    previous_wallpaper_reference: row.get(5)?,
                })
            })
            .map_err(to_storage_error)?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(to_storage_error)
    }

    fn upsert_duplicate_group(
        &self,
        id: &DuplicateGroupId,
        representative_wallpaper_id: &WallpaperId,
        created_at: &str,
    ) -> SerenResult<()> {
        self.connection
            .execute(
                "
                INSERT INTO duplicate_groups (id, representative_wallpaper_id, created_at)
                VALUES (?1, ?2, ?3)
                ON CONFLICT(id) DO NOTHING
                ",
                params![id, representative_wallpaper_id, created_at],
            )
            .map_err(to_storage_error)?;
        Ok(())
    }

    fn replace_wallpaper_tags(
        &self,
        wallpaper_id: &WallpaperId,
        tags: &[WallpaperTag],
    ) -> SerenResult<()> {
        self.connection
            .execute(
                "DELETE FROM wallpaper_tags WHERE wallpaper_id = ?1",
                [wallpaper_id],
            )
            .map_err(to_storage_error)?;

        for tag in tags {
            self.upsert_tag(tag)?;
            self.connection
                .execute(
                    "
                    INSERT OR IGNORE INTO wallpaper_tags (wallpaper_id, tag_id)
                    VALUES (?1, ?2)
                    ",
                    params![wallpaper_id, tag.id],
                )
                .map_err(to_storage_error)?;
        }

        Ok(())
    }

    fn replace_wallpaper_collections(
        &self,
        wallpaper_id: &WallpaperId,
        collection_ids: &[CollectionId],
    ) -> SerenResult<()> {
        self.connection
            .execute(
                "DELETE FROM wallpaper_collections WHERE wallpaper_id = ?1",
                [wallpaper_id],
            )
            .map_err(to_storage_error)?;

        for collection_id in collection_ids {
            self.connection
                .execute(
                    "
                    INSERT OR IGNORE INTO wallpaper_collections (wallpaper_id, collection_id)
                    VALUES (?1, ?2)
                    ",
                    params![wallpaper_id, collection_id],
                )
                .map_err(to_storage_error)?;
        }

        Ok(())
    }

    fn list_wallpaper_tags(&self, wallpaper_id: &str) -> SerenResult<Vec<WallpaperTag>> {
        let mut statement = self
            .connection
            .prepare(
                "
                SELECT tags.id, tags.name, tags.kind, tags.created_at
                FROM tags
                INNER JOIN wallpaper_tags ON wallpaper_tags.tag_id = tags.id
                WHERE wallpaper_tags.wallpaper_id = ?1
                ORDER BY tags.name ASC
                ",
            )
            .map_err(to_storage_error)?;

        let rows = statement
            .query_map([wallpaper_id], |row| {
                Ok(WallpaperTag {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    kind: from_json_string::<TagKind>(row.get(2)?)?,
                    created_at: row.get(3)?,
                })
            })
            .map_err(to_storage_error)?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(to_storage_error)
    }

    fn list_wallpaper_collection_ids(&self, wallpaper_id: &str) -> SerenResult<Vec<CollectionId>> {
        let mut statement = self
            .connection
            .prepare(
                "
                SELECT collection_id
                FROM wallpaper_collections
                WHERE wallpaper_id = ?1
                ORDER BY collection_id ASC
                ",
            )
            .map_err(to_storage_error)?;

        let rows = statement
            .query_map([wallpaper_id], |row| row.get::<_, CollectionId>(0))
            .map_err(to_storage_error)?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(to_storage_error)
    }
}

fn to_json<T: Serialize>(value: &T) -> SerenResult<String> {
    serde_json::to_string(value).map_err(|error| SerenError::storage(error.to_string()))
}

fn from_json_string<T: DeserializeOwned>(value: String) -> rusqlite::Result<T> {
    serde_json::from_str(&value).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
    })
}

fn path_to_string(path: &Option<PathBuf>) -> Option<String> {
    path.as_ref().map(|path| path.to_string_lossy().to_string())
}

fn string_to_path(value: Option<String>) -> Option<PathBuf> {
    value.map(PathBuf::from)
}

fn sanitize_file_stem(value: &str) -> String {
    value
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

fn to_storage_error(error: rusqlite::Error) -> SerenError {
    SerenError::storage(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wallpaper_library::{
        DominantColor, QualityFlag, QualityFlagCode, TagKind, WallpaperSourceKind, WallpaperStatus,
    };
    use tempfile::tempdir;

    fn sample_tag() -> WallpaperTag {
        WallpaperTag {
            id: "tag-calm".into(),
            name: "calm".into(),
            kind: TagKind::Atmosphere,
            created_at: "2026-05-30T00:00:00Z".into(),
        }
    }

    fn sample_collection() -> WallpaperCollection {
        WallpaperCollection {
            id: "collection-focus".into(),
            name: "Focus".into(),
            description: Some("Quiet work wallpapers".into()),
            created_at: "2026-05-30T00:00:00Z".into(),
            updated_at: "2026-05-30T00:00:00Z".into(),
        }
    }

    fn sample_wallpaper() -> WallpaperItem {
        WallpaperItem {
            id: "wallpaper-1".into(),
            status: WallpaperStatus::Accepted,
            source_kind: WallpaperSourceKind::CopiedFile,
            source_path: Some(PathBuf::from("/tmp/a.jpg")),
            managed_asset_path: Some(PathBuf::from("/app/assets/a.jpg")),
            thumbnail_path: Some(PathBuf::from("/app/thumbs/a.webp")),
            width: 3840,
            height: 2160,
            aspect_ratio: 16.0 / 9.0,
            dominant_colors: vec![DominantColor {
                hex: "#182018".into(),
                red: 24,
                green: 32,
                blue: 24,
            }],
            content_hash: "sha256:abc".into(),
            perceptual_hash: Some("phash:abc".into()),
            duplicate_group_id: Some("duplicate-1".into()),
            quality_flags: vec![QualityFlag {
                code: QualityFlagCode::Duplicate,
                message: "Looks like an existing wallpaper.".into(),
            }],
            tags: vec![sample_tag()],
            collection_ids: vec!["collection-focus".into()],
            created_at: "2026-05-30T00:00:00Z".into(),
            updated_at: "2026-05-30T00:00:01Z".into(),
            accepted_at: Some("2026-05-30T00:00:02Z".into()),
            rejected_at: None,
            last_applied_at: None,
            use_count: 0,
        }
    }

    #[test]
    fn repository_persists_metadata_after_reopen() {
        let dir = tempdir().expect("tempdir");
        let db_path = dir.path().join("seren.sqlite");
        let collection = sample_collection();
        let wallpaper = sample_wallpaper();

        {
            let repository = WallpaperRepository::open(&db_path).expect("open");
            repository
                .upsert_collection(&collection)
                .expect("save collection");
            repository
                .upsert_wallpaper(&wallpaper)
                .expect("save wallpaper");
        }

        let repository = WallpaperRepository::open(&db_path).expect("reopen");
        assert_eq!(
            repository
                .get_collection("collection-focus")
                .expect("load collection"),
            collection
        );
        assert_eq!(
            repository
                .get_wallpaper("wallpaper-1")
                .expect("load wallpaper"),
            wallpaper
        );
    }

    #[test]
    fn repository_persists_usage_history_newest_first_after_reopen() {
        let dir = tempdir().expect("tempdir");
        let db_path = dir.path().join("seren.sqlite");

        {
            let repository = WallpaperRepository::open(&db_path).expect("open");
            repository
                .upsert_collection(&sample_collection())
                .expect("save collection");
            repository
                .upsert_wallpaper(&sample_wallpaper())
                .expect("save wallpaper");
            repository
                .insert_usage_entry(&WallpaperUsageEntry {
                    id: "usage-a".into(),
                    wallpaper_id: "wallpaper-1".into(),
                    applied_at: "2026-05-30T01:00:00Z".into(),
                    display_target: DisplayTarget::AllDisplays,
                    platform_result: PlatformResult {
                        adapter: "fake".into(),
                        message: "Applied A".into(),
                    },
                    previous_wallpaper_reference: None,
                })
                .expect("save first usage");
            repository
                .insert_usage_entry(&WallpaperUsageEntry {
                    id: "usage-b".into(),
                    wallpaper_id: "wallpaper-1".into(),
                    applied_at: "2026-05-30T02:00:00Z".into(),
                    display_target: DisplayTarget::AllDisplays,
                    platform_result: PlatformResult {
                        adapter: "fake".into(),
                        message: "Applied B".into(),
                    },
                    previous_wallpaper_reference: Some("/old.jpg".into()),
                })
                .expect("save second usage");
        }

        let repository = WallpaperRepository::open(&db_path).expect("reopen");
        let history = repository.list_usage_history().expect("history");
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].id, "usage-b");
        assert_eq!(history[1].id, "usage-a");
        assert_eq!(
            history[0].previous_wallpaper_reference,
            Some("/old.jpg".into())
        );
    }
}

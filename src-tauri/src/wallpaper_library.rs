use crate::image_analysis::{
    analyze_image, generate_thumbnail, ImageAnalysisFailure, ImageAnalysisOptions,
};
use crate::storage::WallpaperRepository;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub type WallpaperId = String;
pub type CollectionId = String;
pub type TagId = String;
pub type DuplicateGroupId = String;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WallpaperStatus {
    Inbox,
    Accepted,
    Rejected,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WallpaperSourceKind {
    CopiedFile,
    WatchedFile,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TagKind {
    Atmosphere,
    Technical,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "kebab-case")]
pub enum QualityFlagCode {
    TooSmall,
    UnsupportedFormat,
    UnreadableFile,
    AspectMismatch,
    Duplicate,
    MissingFile,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QualityFlag {
    pub code: QualityFlagCode,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DominantColor {
    pub hex: String,
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WallpaperItem {
    pub id: WallpaperId,
    pub status: WallpaperStatus,
    pub source_kind: WallpaperSourceKind,
    pub source_path: Option<PathBuf>,
    pub managed_asset_path: Option<PathBuf>,
    pub thumbnail_path: Option<PathBuf>,
    pub width: u32,
    pub height: u32,
    pub aspect_ratio: f32,
    pub dominant_colors: Vec<DominantColor>,
    pub content_hash: String,
    pub perceptual_hash: Option<String>,
    pub duplicate_group_id: Option<DuplicateGroupId>,
    pub quality_flags: Vec<QualityFlag>,
    pub tags: Vec<WallpaperTag>,
    pub collection_ids: Vec<CollectionId>,
    pub created_at: String,
    pub updated_at: String,
    pub accepted_at: Option<String>,
    pub rejected_at: Option<String>,
    pub last_applied_at: Option<String>,
    pub use_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WallpaperCollection {
    pub id: CollectionId,
    pub name: String,
    pub description: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WallpaperTag {
    pub id: TagId,
    pub name: String,
    pub kind: TagKind,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct ImportScanSummary {
    pub discovered: u32,
    pub created: u32,
    pub duplicate: u32,
    pub unsupported: u32,
    pub failed: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ImportSourceRequest {
    pub path: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AcceptWallpaperRequest {
    pub id: WallpaperId,
    pub tags: Vec<String>,
    pub collection_ids: Vec<CollectionId>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RejectWallpaperRequest {
    pub id: WallpaperId,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WallpaperFilter {
    pub tag_names: Vec<String>,
    pub collection_ids: Vec<CollectionId>,
    pub quality_flags: Vec<QualityFlagCode>,
    pub min_aspect_ratio: Option<f32>,
    pub max_aspect_ratio: Option<f32>,
    pub query: Option<String>,
    pub used_after: Option<String>,
    pub used_before: Option<String>,
}

impl Default for WallpaperFilter {
    fn default() -> Self {
        Self {
            tag_names: Vec::new(),
            collection_ids: Vec::new(),
            quality_flags: Vec::new(),
            min_aspect_ratio: None,
            max_aspect_ratio: None,
            query: None,
            used_after: None,
            used_before: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpsertTagsRequest {
    pub names: Vec<String>,
    pub kind: TagKind,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CollectionRequest {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateCollectionRequest {
    pub id: CollectionId,
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SerenErrorCode {
    InvalidPath,
    UnsupportedFormat,
    UnreadableFile,
    NotFound,
    NotInbox,
    NotAccepted,
    PlatformUnsupported,
    PlatformFailure,
    StorageFailure,
    ImageAnalysisFailure,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SerenError {
    pub code: SerenErrorCode,
    pub message: String,
}

impl SerenError {
    pub fn storage(message: impl Into<String>) -> Self {
        Self {
            code: SerenErrorCode::StorageFailure,
            message: message.into(),
        }
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self {
            code: SerenErrorCode::NotFound,
            message: message.into(),
        }
    }
}

pub type SerenResult<T> = Result<T, SerenError>;

pub struct WallpaperLibraryService<'a> {
    repository: &'a WallpaperRepository,
}

impl<'a> WallpaperLibraryService<'a> {
    pub fn new(repository: &'a WallpaperRepository) -> Self {
        Self { repository }
    }

    pub fn add_import_source(&self, path: impl AsRef<Path>) -> SerenResult<ImportScanSummary> {
        let files = collect_files(path.as_ref())?;
        let (known_content, known_perceptual) = self.repository.known_hashes()?;
        let known_paths = self.repository.known_source_paths()?;
        let mut known_content_hashes = known_content.into_iter().collect::<HashSet<_>>();
        let mut known_perceptual_hashes = known_perceptual.into_iter().collect::<HashSet<_>>();
        let mut known_source_paths = known_paths.into_iter().collect::<HashSet<_>>();
        let mut summary = ImportScanSummary {
            discovered: files.len() as u32,
            ..Default::default()
        };

        for file in files {
            let result = analyze_image(
                &file,
                &ImageAnalysisOptions {
                    known_content_hashes: known_content_hashes.clone(),
                    known_perceptual_hashes: known_perceptual_hashes.clone(),
                    thumbnail_path: self.repository.thumbnail_path_for_source(&file),
                    ..Default::default()
                },
            );

            match result {
                Ok(analysis) => {
                    let is_duplicate = analysis
                        .quality_flags
                        .iter()
                        .any(|flag| flag.code == QualityFlagCode::Duplicate);

                    if is_duplicate {
                        summary.duplicate += 1;
                        if !known_source_paths.contains(&file) {
                            let item = wallpaper_item_from_analysis(
                                file,
                                analysis,
                                WallpaperStatus::Inbox,
                                Some(duplicate_group_id_from_hashes(&known_content_hashes)),
                                true,
                            );
                            known_source_paths.insert(
                                item.source_path
                                    .as_ref()
                                    .expect("duplicate item source path")
                                    .clone(),
                            );
                            self.repository.upsert_wallpaper(&item)?;
                        }
                        continue;
                    }

                    let item = wallpaper_item_from_analysis(
                        file,
                        analysis,
                        WallpaperStatus::Inbox,
                        None,
                        false,
                    );

                    known_content_hashes.insert(item.content_hash.clone());
                    if let Some(perceptual_hash) = &item.perceptual_hash {
                        known_perceptual_hashes.insert(perceptual_hash.clone());
                    }
                    known_source_paths.insert(
                        item.source_path
                            .as_ref()
                            .expect("imported item source path")
                            .clone(),
                    );
                    self.repository.upsert_wallpaper(&item)?;
                    summary.created += 1;
                }
                Err(failure) => match failure.flag.code {
                    QualityFlagCode::UnsupportedFormat => summary.unsupported += 1,
                    _ => summary.failed += 1,
                },
            }
        }

        Ok(summary)
    }

    pub fn list_inbox(&self) -> SerenResult<Vec<WallpaperItem>> {
        self.ensure_thumbnails(
            self.repository
                .list_wallpapers_by_status(WallpaperStatus::Inbox)?,
        )
    }

    pub fn list_accepted_wallpapers(&self) -> SerenResult<Vec<WallpaperItem>> {
        self.ensure_thumbnails(self.repository.list_accepted_wallpapers()?)
    }

    pub fn list_wallpapers(&self, filter: WallpaperFilter) -> SerenResult<Vec<WallpaperItem>> {
        let mut wallpapers = self.list_accepted_wallpapers()?;

        if !filter.tag_names.is_empty() {
            let tags = filter
                .tag_names
                .into_iter()
                .map(normalize_tag_name)
                .collect::<HashSet<_>>();
            wallpapers.retain(|item| item.tags.iter().any(|tag| tags.contains(&tag.name)));
        }

        if !filter.collection_ids.is_empty() {
            let collection_ids = filter.collection_ids.into_iter().collect::<HashSet<_>>();
            wallpapers.retain(|item| {
                item.collection_ids
                    .iter()
                    .any(|collection_id| collection_ids.contains(collection_id))
            });
        }

        if !filter.quality_flags.is_empty() {
            let quality_flags = filter.quality_flags.into_iter().collect::<HashSet<_>>();
            wallpapers.retain(|item| {
                item.quality_flags
                    .iter()
                    .any(|flag| quality_flags.contains(&flag.code))
            });
        }

        if let Some(min) = filter.min_aspect_ratio {
            wallpapers.retain(|item| item.aspect_ratio >= min);
        }

        if let Some(max) = filter.max_aspect_ratio {
            wallpapers.retain(|item| item.aspect_ratio <= max);
        }

        if let Some(query) = filter.query {
            let query = query.trim().to_ascii_lowercase();
            if !query.is_empty() {
                wallpapers.retain(|item| {
                    item.source_path
                        .as_ref()
                        .and_then(|path| path.file_name())
                        .and_then(|name| name.to_str())
                        .map(|name| name.to_ascii_lowercase().contains(&query))
                        .unwrap_or(false)
                        || item.tags.iter().any(|tag| tag.name.contains(&query))
                });
            }
        }

        if let Some(after) = filter.used_after {
            wallpapers.retain(|item| {
                item.last_applied_at
                    .as_ref()
                    .map(|last_applied_at| last_applied_at >= &after)
                    .unwrap_or(false)
            });
        }

        if let Some(before) = filter.used_before {
            wallpapers.retain(|item| {
                item.last_applied_at
                    .as_ref()
                    .map(|last_applied_at| last_applied_at <= &before)
                    .unwrap_or(false)
            });
        }

        Ok(wallpapers)
    }

    pub fn accept_wallpaper(
        &self,
        id: &str,
        tags: Vec<String>,
        collection_ids: Vec<CollectionId>,
    ) -> SerenResult<WallpaperItem> {
        let mut item = self.repository.get_wallpaper(id)?;
        if item.status != WallpaperStatus::Inbox {
            return Err(SerenError {
                code: SerenErrorCode::NotInbox,
                message: "Only inbox wallpapers can be accepted.".into(),
            });
        }

        let now = timestamp();
        item.status = WallpaperStatus::Accepted;
        item.tags = tags
            .into_iter()
            .map(|name| normalized_tag(name, &now))
            .collect();
        item.collection_ids = collection_ids;
        item.updated_at = now.clone();
        item.accepted_at = Some(now);
        self.repository.upsert_wallpaper(&item)?;
        self.ensure_thumbnail(self.repository.get_wallpaper(id)?)
    }

    pub fn reject_wallpaper(
        &self,
        id: &str,
        _reason: Option<String>,
    ) -> SerenResult<WallpaperItem> {
        let mut item = self.repository.get_wallpaper(id)?;
        if item.status != WallpaperStatus::Inbox {
            return Err(SerenError {
                code: SerenErrorCode::NotInbox,
                message: "Only inbox wallpapers can be rejected.".into(),
            });
        }

        let now = timestamp();
        item.status = WallpaperStatus::Rejected;
        item.updated_at = now.clone();
        item.rejected_at = Some(now);
        self.repository.upsert_wallpaper(&item)?;
        self.repository.get_wallpaper(id)
    }

    pub fn upsert_tags(&self, names: Vec<String>, kind: TagKind) -> SerenResult<Vec<WallpaperTag>> {
        let now = timestamp();
        let mut tags = Vec::new();
        let mut seen = HashSet::new();

        for name in names {
            let normalized = normalize_tag_name(name);
            if normalized.is_empty() || !seen.insert(normalized.clone()) {
                continue;
            }

            if let Some(existing) = self.repository.get_tag_by_name(&normalized)? {
                tags.push(existing);
                continue;
            }

            let tag = WallpaperTag {
                id: format!("tag-{normalized}"),
                name: normalized,
                kind: kind.clone(),
                created_at: now.clone(),
            };
            self.repository.upsert_tag(&tag)?;
            tags.push(tag);
        }

        Ok(tags)
    }

    pub fn create_collection(
        &self,
        name: String,
        description: Option<String>,
    ) -> SerenResult<WallpaperCollection> {
        let now = timestamp();
        let collection = WallpaperCollection {
            id: collection_id_from_name(&name),
            name,
            description,
            created_at: now.clone(),
            updated_at: now,
        };
        self.repository.upsert_collection(&collection)?;
        Ok(collection)
    }

    pub fn update_collection(
        &self,
        id: String,
        name: String,
        description: Option<String>,
    ) -> SerenResult<WallpaperCollection> {
        let mut collection = self.repository.get_collection(&id)?;
        collection.name = name;
        collection.description = description;
        collection.updated_at = timestamp();
        self.repository.upsert_collection(&collection)?;
        Ok(collection)
    }

    pub fn list_collections(&self) -> SerenResult<Vec<WallpaperCollection>> {
        self.repository.list_collections()
    }

    pub fn delete_collection(&self, id: &str) -> SerenResult<()> {
        self.repository.delete_collection(id)
    }

    fn ensure_thumbnails(&self, wallpapers: Vec<WallpaperItem>) -> SerenResult<Vec<WallpaperItem>> {
        wallpapers
            .into_iter()
            .map(|item| self.ensure_thumbnail(item))
            .collect()
    }

    fn ensure_thumbnail(&self, mut item: WallpaperItem) -> SerenResult<WallpaperItem> {
        if item
            .thumbnail_path
            .as_ref()
            .map(|path| path.exists())
            .unwrap_or(false)
        {
            return Ok(item);
        }

        let Some(source_path) = item.source_path.as_ref() else {
            return Ok(item);
        };
        let Some(thumbnail_path) = self.repository.thumbnail_path_for_source(source_path) else {
            return Ok(item);
        };

        if generate_thumbnail(source_path, &thumbnail_path).is_err() {
            return Ok(item);
        }

        item.thumbnail_path = Some(thumbnail_path);
        item.updated_at = timestamp();
        self.repository.upsert_wallpaper(&item)?;
        self.repository.get_wallpaper(&item.id)
    }
}

fn collect_files(path: &Path) -> SerenResult<Vec<PathBuf>> {
    if path.is_file() {
        return Ok(vec![path.to_path_buf()]);
    }

    if !path.is_dir() {
        return Err(SerenError {
            code: SerenErrorCode::InvalidPath,
            message: format!(
                "Import source `{}` is not a file or folder.",
                path.display()
            ),
        });
    }

    let mut files = Vec::new();
    collect_files_recursive(path, &mut files)?;
    files.sort();
    Ok(files)
}

fn collect_files_recursive(path: &Path, files: &mut Vec<PathBuf>) -> SerenResult<()> {
    for entry in fs::read_dir(path).map_err(|error| SerenError {
        code: SerenErrorCode::InvalidPath,
        message: error.to_string(),
    })? {
        let entry = entry.map_err(|error| SerenError {
            code: SerenErrorCode::InvalidPath,
            message: error.to_string(),
        })?;
        let path = entry.path();
        if path.is_dir() {
            collect_files_recursive(&path, files)?;
        } else if path.is_file() {
            files.push(path);
        }
    }

    Ok(())
}

fn wallpaper_id_from_hash(content_hash: &str) -> String {
    let suffix = content_hash
        .strip_prefix("sha256:")
        .unwrap_or(content_hash)
        .chars()
        .take(16)
        .collect::<String>();
    format!("wallpaper-{suffix}")
}

fn duplicate_wallpaper_id(content_hash: &str, source_path: &Path) -> String {
    let source = source_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("duplicate")
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '-'
            }
        })
        .collect::<String>();
    format!("{}-{source}", wallpaper_id_from_hash(content_hash))
}

fn duplicate_group_id_from_hashes(known_content_hashes: &HashSet<String>) -> DuplicateGroupId {
    let seed = known_content_hashes
        .iter()
        .next()
        .map(|hash| hash.as_str())
        .unwrap_or("unknown");
    format!(
        "duplicate-{}",
        seed.strip_prefix("sha256:")
            .unwrap_or(seed)
            .chars()
            .take(16)
            .collect::<String>()
    )
}

fn wallpaper_item_from_analysis(
    source_path: PathBuf,
    analysis: crate::image_analysis::ImageAnalysis,
    status: WallpaperStatus,
    duplicate_group_id: Option<DuplicateGroupId>,
    duplicate_item: bool,
) -> WallpaperItem {
    let now = timestamp();
    let id = if duplicate_item {
        duplicate_wallpaper_id(&analysis.content_hash, &source_path)
    } else {
        wallpaper_id_from_hash(&analysis.content_hash)
    };

    WallpaperItem {
        id,
        status,
        source_kind: WallpaperSourceKind::WatchedFile,
        source_path: Some(source_path),
        managed_asset_path: None,
        thumbnail_path: analysis.thumbnail_path,
        width: analysis.width,
        height: analysis.height,
        aspect_ratio: analysis.aspect_ratio,
        dominant_colors: analysis.dominant_colors,
        content_hash: analysis.content_hash,
        perceptual_hash: Some(analysis.perceptual_hash),
        duplicate_group_id,
        quality_flags: analysis.quality_flags,
        tags: Vec::new(),
        collection_ids: Vec::new(),
        created_at: now.clone(),
        updated_at: now,
        accepted_at: None,
        rejected_at: None,
        last_applied_at: None,
        use_count: 0,
    }
}

fn timestamp() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default();
    format!("unix:{seconds}")
}

fn normalized_tag(name: String, created_at: &str) -> WallpaperTag {
    let normalized = normalize_tag_name(name);
    WallpaperTag {
        id: format!("tag-{normalized}"),
        name: normalized,
        kind: TagKind::Atmosphere,
        created_at: created_at.to_string(),
    }
}

fn normalize_tag_name(name: String) -> String {
    name.trim().to_ascii_lowercase()
}

fn collection_id_from_name(name: &str) -> String {
    let normalized = name
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_string();
    format!("collection-{normalized}")
}

impl From<ImageAnalysisFailure> for SerenError {
    fn from(value: ImageAnalysisFailure) -> Self {
        Self {
            code: SerenErrorCode::ImageAnalysisFailure,
            message: value.flag.message,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::WallpaperRepository;
    use image::{ImageBuffer, Rgb};
    use std::fs;
    use std::path::Path;
    use tempfile::tempdir;

    fn round_trip<T>(value: &T) -> T
    where
        T: Serialize + for<'de> Deserialize<'de>,
    {
        serde_json::from_str(&serde_json::to_string(value).expect("serialize"))
            .expect("deserialize")
    }

    fn sample_tag() -> WallpaperTag {
        WallpaperTag {
            id: "tag-calm".into(),
            name: "calm".into(),
            kind: TagKind::Atmosphere,
            created_at: "2026-05-30T00:00:00Z".into(),
        }
    }

    fn write_test_image(path: &Path, width: u32, height: u32, color: [u8; 3]) {
        let image = ImageBuffer::from_fn(width, height, |_x, _y| Rgb(color));
        image.save(path).expect("save test image");
    }

    fn write_split_test_image(path: &Path, width: u32, height: u32) {
        let image = ImageBuffer::from_fn(width, height, |x, _y| {
            if x < width / 2 {
                Rgb([24_u8, 48, 36])
            } else {
                Rgb([200_u8, 180, 120])
            }
        });
        image.save(path).expect("save split test image");
    }

    fn sample_wallpaper() -> WallpaperItem {
        WallpaperItem {
            id: "wallpaper-1".into(),
            status: WallpaperStatus::Inbox,
            source_kind: WallpaperSourceKind::WatchedFile,
            source_path: None,
            managed_asset_path: None,
            thumbnail_path: None,
            width: 2400,
            height: 1350,
            aspect_ratio: 16.0 / 9.0,
            dominant_colors: vec![DominantColor {
                hex: "#183024".into(),
                red: 24,
                green: 48,
                blue: 36,
            }],
            content_hash: "sha256:existing".into(),
            perceptual_hash: Some("ahash:existing".into()),
            duplicate_group_id: None,
            quality_flags: Vec::new(),
            tags: Vec::new(),
            collection_ids: Vec::new(),
            created_at: "unix:1".into(),
            updated_at: "unix:1".into(),
            accepted_at: None,
            rejected_at: None,
            last_applied_at: None,
            use_count: 0,
        }
    }

    #[test]
    fn serializes_wallpaper_item_shape() {
        let item = WallpaperItem {
            id: "wallpaper-1".into(),
            status: WallpaperStatus::Inbox,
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
            duplicate_group_id: Some("dup-1".into()),
            quality_flags: vec![QualityFlag {
                code: QualityFlagCode::Duplicate,
                message: "Looks like an existing wallpaper.".into(),
            }],
            tags: vec![sample_tag()],
            collection_ids: vec!["collection-focus".into()],
            created_at: "2026-05-30T00:00:00Z".into(),
            updated_at: "2026-05-30T00:00:01Z".into(),
            accepted_at: None,
            rejected_at: None,
            last_applied_at: None,
            use_count: 0,
        };

        assert_eq!(round_trip(&item), item);
    }

    #[test]
    fn serializes_library_command_shapes() {
        let collection = WallpaperCollection {
            id: "collection-focus".into(),
            name: "Focus".into(),
            description: Some("Quiet work wallpapers".into()),
            created_at: "2026-05-30T00:00:00Z".into(),
            updated_at: "2026-05-30T00:00:00Z".into(),
        };
        let values = serde_json::json!({
            "summary": round_trip(&ImportScanSummary {
                discovered: 5,
                created: 2,
                duplicate: 1,
                unsupported: 1,
                failed: 1,
            }),
            "import": round_trip(&ImportSourceRequest { path: PathBuf::from("/wallpapers") }),
            "accept": round_trip(&AcceptWallpaperRequest {
                id: "wallpaper-1".into(),
                tags: vec!["calm".into()],
                collection_ids: vec!["collection-focus".into()],
            }),
            "reject": round_trip(&RejectWallpaperRequest {
                id: "wallpaper-1".into(),
                reason: Some("too busy".into()),
            }),
            "filter": round_trip(&WallpaperFilter {
                tag_names: vec!["calm".into()],
                collection_ids: vec!["collection-focus".into()],
                quality_flags: vec![QualityFlagCode::TooSmall],
                min_aspect_ratio: Some(1.2),
                max_aspect_ratio: Some(2.0),
                query: Some("forest".into()),
                used_after: Some("2026-05-01T00:00:00Z".into()),
                used_before: Some("2026-05-30T00:00:00Z".into()),
            }),
            "upsert_tags": round_trip(&UpsertTagsRequest {
                names: vec!["Calm".into()],
                kind: TagKind::Atmosphere,
            }),
            "collection": round_trip(&collection),
            "collection_request": round_trip(&CollectionRequest {
                name: "Evening".into(),
                description: None,
            }),
            "update_collection": round_trip(&UpdateCollectionRequest {
                id: collection.id,
                name: "Evening".into(),
                description: Some("Dim and warm".into()),
            }),
        });

        assert!(values.is_object());
    }

    #[test]
    fn serializes_typed_error_codes() {
        let error = SerenError {
            code: SerenErrorCode::NotAccepted,
            message: "Wallpaper must be accepted before application.".into(),
        };

        let json = serde_json::to_value(round_trip(&error)).expect("json");
        assert_eq!(json["code"], "not-accepted");
    }

    #[test]
    fn import_source_scans_mixed_folder_and_keeps_going_after_failures() {
        let dir = tempdir().expect("tempdir");
        let import_dir = dir.path().join("import");
        fs::create_dir(&import_dir).expect("create import dir");
        let first = import_dir.join("a.jpg");
        let second = import_dir.join("b.png");
        let duplicate = import_dir.join("copy-of-a.jpg");
        write_test_image(&first, 2400, 1350, [24, 48, 36]);
        write_split_test_image(&second, 2400, 1350);
        fs::copy(&first, &duplicate).expect("copy duplicate");
        fs::write(import_dir.join("notes.txt"), "not an image").expect("write text");
        fs::write(import_dir.join("broken.jpg"), "not really a jpeg").expect("write broken");

        let repository = WallpaperRepository::open_memory().expect("repo");
        let service = WallpaperLibraryService::new(&repository);
        let summary = service.add_import_source(&import_dir).expect("scan");
        let inbox = service.list_inbox().expect("inbox");

        assert_eq!(
            summary,
            ImportScanSummary {
                discovered: 5,
                created: 2,
                duplicate: 1,
                unsupported: 1,
                failed: 1,
            }
        );
        assert_eq!(inbox.len(), 3);
        assert!(inbox
            .iter()
            .all(|item| item.status == WallpaperStatus::Inbox));
    }

    #[test]
    fn imported_items_are_visible_only_in_inbox_before_acceptance() {
        let dir = tempdir().expect("tempdir");
        let source = dir.path().join("fresh.png");
        write_test_image(&source, 2400, 1350, [24, 48, 36]);

        let repository = WallpaperRepository::open_memory().expect("repo");
        let service = WallpaperLibraryService::new(&repository);
        let summary = service.add_import_source(&source).expect("scan");

        assert_eq!(summary.created, 1);
        assert_eq!(service.list_inbox().expect("inbox").len(), 1);
        assert!(service
            .list_accepted_wallpapers()
            .expect("accepted")
            .is_empty());
    }

    #[test]
    fn import_source_writes_thumbnail_next_to_file_backed_library() {
        let dir = tempdir().expect("tempdir");
        let source = dir.path().join("fresh.png");
        write_test_image(&source, 2400, 1350, [24, 48, 36]);

        let repository = WallpaperRepository::open(dir.path().join("seren.sqlite")).expect("repo");
        let service = WallpaperLibraryService::new(&repository);
        service.add_import_source(&source).expect("scan");

        let item = service.list_inbox().expect("inbox").remove(0);
        let thumbnail_path = item.thumbnail_path.expect("thumbnail path");
        let expected_parent = dir.path().join("thumbnails");

        assert!(thumbnail_path.exists());
        assert_eq!(thumbnail_path.parent(), Some(expected_parent.as_path()));
    }

    #[test]
    fn listing_backfills_missing_thumbnail_for_existing_wallpapers() {
        let dir = tempdir().expect("tempdir");
        let source = dir.path().join("fresh.png");
        write_test_image(&source, 2400, 1350, [24, 48, 36]);

        let repository = WallpaperRepository::open(dir.path().join("seren.sqlite")).expect("repo");
        let mut item = sample_wallpaper();
        item.id = "wallpaper-existing".into();
        item.source_path = Some(source);
        item.thumbnail_path = None;
        repository.upsert_wallpaper(&item).expect("wallpaper");

        let service = WallpaperLibraryService::new(&repository);
        let item = service.list_inbox().expect("inbox").remove(0);
        let thumbnail_path = item.thumbnail_path.expect("thumbnail path");

        assert!(thumbnail_path.exists());
    }

    #[test]
    fn accept_assigns_tags_and_collections() {
        let dir = tempdir().expect("tempdir");
        let source = dir.path().join("fresh.png");
        write_test_image(&source, 2400, 1350, [24, 48, 36]);

        let repository = WallpaperRepository::open_memory().expect("repo");
        repository
            .upsert_collection(&WallpaperCollection {
                id: "collection-focus".into(),
                name: "Focus".into(),
                description: None,
                created_at: "unix:1".into(),
                updated_at: "unix:1".into(),
            })
            .expect("collection");
        let service = WallpaperLibraryService::new(&repository);
        service.add_import_source(&source).expect("scan");
        let imported = service.list_inbox().expect("inbox").remove(0);

        let accepted = service
            .accept_wallpaper(
                &imported.id,
                vec!["Calm".into(), "dark".into()],
                vec!["collection-focus".into()],
            )
            .expect("accept");

        assert_eq!(accepted.status, WallpaperStatus::Accepted);
        assert_eq!(
            accepted
                .tags
                .iter()
                .map(|tag| tag.name.as_str())
                .collect::<Vec<_>>(),
            vec!["calm", "dark"]
        );
        assert_eq!(accepted.collection_ids, vec!["collection-focus"]);
        assert!(accepted.accepted_at.is_some());
        assert!(service.list_inbox().expect("inbox").is_empty());
        assert_eq!(
            service.list_accepted_wallpapers().expect("accepted").len(),
            1
        );
    }

    #[test]
    fn reject_preserves_metadata_and_prevents_unintentional_reimport() {
        let dir = tempdir().expect("tempdir");
        let source = dir.path().join("busy.png");
        write_test_image(&source, 2400, 1350, [24, 48, 36]);

        let repository = WallpaperRepository::open_memory().expect("repo");
        let service = WallpaperLibraryService::new(&repository);
        service.add_import_source(&source).expect("scan");
        let imported = service.list_inbox().expect("inbox").remove(0);

        let rejected = service
            .reject_wallpaper(&imported.id, Some("too busy".into()))
            .expect("reject");
        let second_import = service.add_import_source(&source).expect("rescan");

        assert_eq!(rejected.status, WallpaperStatus::Rejected);
        assert_eq!(rejected.content_hash, imported.content_hash);
        assert!(rejected.rejected_at.is_some());
        assert_eq!(second_import.duplicate, 1);
        assert_eq!(second_import.created, 0);
        assert!(service.list_inbox().expect("inbox").is_empty());
        assert!(service
            .list_accepted_wallpapers()
            .expect("accepted")
            .is_empty());
    }

    #[test]
    fn duplicate_import_receives_group_and_review_flag_without_deleting_files() {
        let dir = tempdir().expect("tempdir");
        let import_dir = dir.path().join("import");
        fs::create_dir(&import_dir).expect("create import dir");
        let original = import_dir.join("a-original.png");
        let duplicate = import_dir.join("copy-of-a.png");
        write_test_image(&original, 2400, 1350, [24, 48, 36]);
        fs::copy(&original, &duplicate).expect("copy duplicate");

        let repository = WallpaperRepository::open_memory().expect("repo");
        let service = WallpaperLibraryService::new(&repository);
        let summary = service.add_import_source(&import_dir).expect("scan");
        let inbox = service.list_inbox().expect("inbox");
        let duplicate_item = inbox
            .iter()
            .find(|item| item.source_path.as_deref() == Some(duplicate.as_path()))
            .expect("duplicate review item");

        assert_eq!(summary.created, 1);
        assert_eq!(summary.duplicate, 1);
        assert!(duplicate.exists());
        assert!(duplicate_item.duplicate_group_id.is_some());
        assert!(duplicate_item
            .quality_flags
            .iter()
            .any(|flag| flag.code == QualityFlagCode::Duplicate));
    }

    #[test]
    fn upsert_tags_reuses_case_insensitive_names() {
        let repository = WallpaperRepository::open_memory().expect("repo");
        let service = WallpaperLibraryService::new(&repository);

        let first = service
            .upsert_tags(vec!["Calm".into()], TagKind::Atmosphere)
            .expect("first tag");
        let second = service
            .upsert_tags(vec!["calm".into()], TagKind::Atmosphere)
            .expect("second tag");

        assert_eq!(first.len(), 1);
        assert_eq!(second.len(), 1);
        assert_eq!(first[0].id, second[0].id);
        assert_eq!(second[0].name, "calm");
        assert_eq!(second[0].kind, TagKind::Atmosphere);
    }

    #[test]
    fn delete_collection_preserves_accepted_wallpapers() {
        let dir = tempdir().expect("tempdir");
        let source = dir.path().join("evening.png");
        write_test_image(&source, 2400, 1350, [24, 48, 36]);

        let repository = WallpaperRepository::open_memory().expect("repo");
        let service = WallpaperLibraryService::new(&repository);
        let collection = service
            .create_collection("Evening".into(), Some("Warm and dim".into()))
            .expect("collection");
        let updated = service
            .update_collection(collection.id.clone(), "Evening".into(), None)
            .expect("update");
        let collections = service.list_collections().expect("collections");
        service.add_import_source(&source).expect("scan");
        let imported = service.list_inbox().expect("inbox").remove(0);
        service
            .accept_wallpaper(&imported.id, vec![], vec![updated.id.clone()])
            .expect("accept");

        assert_eq!(collections.len(), 1);
        assert_eq!(collections[0].id, updated.id);
        service.delete_collection(&updated.id).expect("delete");
        let accepted = service.list_accepted_wallpapers().expect("accepted");

        assert_eq!(accepted.len(), 1);
        assert!(accepted[0].collection_ids.is_empty());
        assert!(source.exists());
    }

    #[test]
    fn filters_accepted_wallpapers_by_tag_and_collection_only() {
        let dir = tempdir().expect("tempdir");
        let focus = dir.path().join("focus.png");
        let evening = dir.path().join("evening.png");
        let inbox = dir.path().join("inbox.png");
        let rejected = dir.path().join("rejected.png");
        write_test_image(&focus, 2400, 1350, [24, 48, 36]);
        write_split_test_image(&evening, 2400, 1350);
        write_test_image(&inbox, 2400, 1350, [40, 70, 50]);
        write_test_image(&rejected, 2400, 1350, [60, 90, 70]);

        let repository = WallpaperRepository::open_memory().expect("repo");
        let service = WallpaperLibraryService::new(&repository);
        let focus_collection = service
            .create_collection("Focus".into(), None)
            .expect("focus collection");
        let evening_collection = service
            .create_collection("Evening".into(), None)
            .expect("evening collection");

        service.add_import_source(&focus).expect("focus scan");
        let focus_item = service.list_inbox().expect("focus inbox").remove(0);
        let focus_id = focus_item.id.clone();
        service
            .accept_wallpaper(
                &focus_item.id,
                vec!["calm".into(), "dark".into()],
                vec![focus_collection.id.clone()],
            )
            .expect("accept focus");

        service.add_import_source(&evening).expect("evening scan");
        let evening_item = service.list_inbox().expect("evening inbox").remove(0);
        service
            .accept_wallpaper(
                &evening_item.id,
                vec!["calm".into()],
                vec![evening_collection.id],
            )
            .expect("accept evening");

        service.add_import_source(&inbox).expect("inbox scan");
        service.add_import_source(&rejected).expect("rejected scan");
        let rejected_item = service
            .list_inbox()
            .expect("review inbox")
            .into_iter()
            .find(|item| item.source_path.as_deref() == Some(rejected.as_path()))
            .expect("rejected candidate");
        service
            .reject_wallpaper(&rejected_item.id, None)
            .expect("reject");

        let results = service
            .list_wallpapers(WallpaperFilter {
                tag_names: vec!["calm".into()],
                collection_ids: vec![focus_collection.id],
                ..Default::default()
            })
            .expect("filtered");

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, focus_id);
        assert_eq!(results[0].status, WallpaperStatus::Accepted);
    }
}

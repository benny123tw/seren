use crate::storage::WallpaperRepository;
use crate::wallpaper_library::{
    SerenError, SerenErrorCode, SerenResult, WallpaperId, WallpaperStatus,
};
use serde::{Deserialize, Serialize};
use std::path::Path;
#[cfg(target_os = "macos")]
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DisplayTarget {
    AllDisplays,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlatformResult {
    pub adapter: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WallpaperUsageEntry {
    pub id: String,
    pub wallpaper_id: WallpaperId,
    pub applied_at: String,
    pub display_target: DisplayTarget,
    pub platform_result: PlatformResult,
    pub previous_wallpaper_reference: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApplyWallpaperRequest {
    pub id: WallpaperId,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UsageHistoryFilter {
    pub wallpaper_id: Option<WallpaperId>,
    pub applied_after: Option<String>,
    pub applied_before: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WallpaperAdapterError {
    pub code: WallpaperAdapterErrorCode,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WallpaperAdapterErrorCode {
    Unsupported,
    Failed,
}

pub trait WallpaperAdapter {
    fn adapter_name(&self) -> &'static str;

    fn apply_all_displays(
        &self,
        wallpaper_path: &Path,
    ) -> Result<PlatformResult, WallpaperAdapterError>;
}

pub struct WallpaperApplicationService<'a, A: WallpaperAdapter> {
    repository: &'a WallpaperRepository,
    adapter: &'a A,
}

impl<'a, A: WallpaperAdapter> WallpaperApplicationService<'a, A> {
    pub fn new(repository: &'a WallpaperRepository, adapter: &'a A) -> Self {
        Self {
            repository,
            adapter,
        }
    }

    pub fn apply_wallpaper(&self, id: &str) -> SerenResult<WallpaperUsageEntry> {
        let item = self.repository.get_wallpaper(id)?;
        if item.status != WallpaperStatus::Accepted {
            return Err(SerenError {
                code: SerenErrorCode::NotAccepted,
                message: "Wallpaper must be accepted before application.".into(),
            });
        }

        let path = item
            .managed_asset_path
            .as_ref()
            .or(item.source_path.as_ref())
            .ok_or_else(|| SerenError {
                code: SerenErrorCode::InvalidPath,
                message: "Wallpaper has no file path to apply.".into(),
            })?;
        let platform_result = self.adapter.apply_all_displays(path).map_err(|error| {
            let code = match error.code {
                WallpaperAdapterErrorCode::Unsupported => SerenErrorCode::PlatformUnsupported,
                WallpaperAdapterErrorCode::Failed => SerenErrorCode::PlatformFailure,
            };
            SerenError {
                code,
                message: error.message,
            }
        })?;
        let applied_at = timestamp();
        let entry = WallpaperUsageEntry {
            id: format!("usage-{}-{applied_at}", item.id),
            wallpaper_id: item.id,
            applied_at: applied_at.clone(),
            display_target: DisplayTarget::AllDisplays,
            platform_result,
            previous_wallpaper_reference: None,
        };

        self.repository.insert_usage_entry(&entry)?;
        self.repository
            .mark_wallpaper_applied(&entry.wallpaper_id, &applied_at)?;
        Ok(entry)
    }

    pub fn list_usage_history(&self) -> SerenResult<Vec<WallpaperUsageEntry>> {
        self.repository.list_usage_history()
    }
}

#[cfg(target_os = "macos")]
pub struct SystemWallpaperAdapter;

#[cfg(target_os = "macos")]
impl WallpaperAdapter for SystemWallpaperAdapter {
    fn adapter_name(&self) -> &'static str {
        "macos"
    }

    fn apply_all_displays(
        &self,
        wallpaper_path: &Path,
    ) -> Result<PlatformResult, WallpaperAdapterError> {
        let path = wallpaper_path
            .canonicalize()
            .map_err(|error| WallpaperAdapterError {
                code: WallpaperAdapterErrorCode::Failed,
                message: format!("Wallpaper path could not be resolved: {error}"),
            })?;
        let script = format!(
            r#"tell application "System Events"
                set picture of every desktop to "{}"
            end tell"#,
            escape_applescript_string(&path.to_string_lossy())
        );
        let output = Command::new("osascript")
            .arg("-e")
            .arg(script)
            .output()
            .map_err(|error| WallpaperAdapterError {
                code: WallpaperAdapterErrorCode::Failed,
                message: format!("Failed to launch osascript: {error}"),
            })?;

        if !output.status.success() {
            let message = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(WallpaperAdapterError {
                code: WallpaperAdapterErrorCode::Failed,
                message: if message.is_empty() {
                    "macOS rejected the wallpaper application request.".into()
                } else {
                    message
                },
            });
        }

        Ok(PlatformResult {
            adapter: self.adapter_name().into(),
            message: "Applied wallpaper to all displays.".into(),
        })
    }
}

#[cfg(target_os = "macos")]
fn escape_applescript_string(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn timestamp() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default();
    format!("unix:{seconds}")
}

#[cfg(not(target_os = "macos"))]
pub struct SystemWallpaperAdapter;

#[cfg(not(target_os = "macos"))]
impl WallpaperAdapter for SystemWallpaperAdapter {
    fn adapter_name(&self) -> &'static str {
        "unsupported"
    }

    fn apply_all_displays(
        &self,
        _wallpaper_path: &Path,
    ) -> Result<PlatformResult, WallpaperAdapterError> {
        Err(WallpaperAdapterError {
            code: WallpaperAdapterErrorCode::Unsupported,
            message: "Wallpaper application is not supported on this platform yet.".into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::WallpaperRepository;
    use crate::wallpaper_library::{
        TagKind, WallpaperFilter, WallpaperItem, WallpaperLibraryService, WallpaperSourceKind,
    };
    use image::{ImageBuffer, Rgb};
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};
    use tempfile::tempdir;

    struct FakeWallpaperAdapter {
        applied_paths: RefCell<Vec<PathBuf>>,
    }

    impl FakeWallpaperAdapter {
        fn new() -> Self {
            Self {
                applied_paths: RefCell::new(Vec::new()),
            }
        }
    }

    impl WallpaperAdapter for FakeWallpaperAdapter {
        fn adapter_name(&self) -> &'static str {
            "fake"
        }

        fn apply_all_displays(
            &self,
            wallpaper_path: &Path,
        ) -> Result<PlatformResult, WallpaperAdapterError> {
            self.applied_paths
                .borrow_mut()
                .push(wallpaper_path.to_path_buf());
            Ok(PlatformResult {
                adapter: self.adapter_name().into(),
                message: "Applied to all displays.".into(),
            })
        }
    }

    struct FailingAdapter {
        error_code: WallpaperAdapterErrorCode,
    }

    impl WallpaperAdapter for FailingAdapter {
        fn adapter_name(&self) -> &'static str {
            "failing"
        }

        fn apply_all_displays(
            &self,
            _wallpaper_path: &Path,
        ) -> Result<PlatformResult, WallpaperAdapterError> {
            Err(WallpaperAdapterError {
                code: self.error_code.clone(),
                message: "adapter failed".into(),
            })
        }
    }

    fn sample_wallpaper(id: &str, status: WallpaperStatus, path: PathBuf) -> WallpaperItem {
        let accepted = status == WallpaperStatus::Accepted;
        WallpaperItem {
            id: id.into(),
            status,
            source_kind: WallpaperSourceKind::WatchedFile,
            source_path: Some(path),
            managed_asset_path: None,
            thumbnail_path: None,
            width: 2400,
            height: 1350,
            aspect_ratio: 16.0 / 9.0,
            dominant_colors: Vec::new(),
            content_hash: format!("sha256:{id}"),
            perceptual_hash: Some(format!("ahash:{id}")),
            duplicate_group_id: None,
            quality_flags: Vec::new(),
            tags: Vec::new(),
            collection_ids: Vec::new(),
            created_at: "unix:1".into(),
            updated_at: "unix:1".into(),
            accepted_at: if accepted {
                Some("unix:2".into())
            } else {
                None
            },
            rejected_at: None,
            last_applied_at: None,
            use_count: 0,
        }
    }

    fn round_trip<T>(value: &T) -> T
    where
        T: Serialize + for<'de> Deserialize<'de>,
    {
        serde_json::from_str(&serde_json::to_string(value).expect("serialize"))
            .expect("deserialize")
    }

    fn write_test_image(path: &Path, width: u32, height: u32, color: [u8; 3]) {
        let image = ImageBuffer::from_pixel(width, height, Rgb(color));
        image.save(path).expect("write test image");
    }

    #[test]
    fn serializes_usage_history_shape() {
        let entry = WallpaperUsageEntry {
            id: "usage-1".into(),
            wallpaper_id: "wallpaper-1".into(),
            applied_at: "2026-05-30T01:00:00Z".into(),
            display_target: DisplayTarget::AllDisplays,
            platform_result: PlatformResult {
                adapter: "fake".into(),
                message: "Applied to all displays.".into(),
            },
            previous_wallpaper_reference: Some("/old/wallpaper.jpg".into()),
        };

        assert_eq!(round_trip(&entry), entry);
    }

    #[test]
    fn serializes_application_command_shapes() {
        let request = ApplyWallpaperRequest {
            id: "wallpaper-1".into(),
        };
        let filter = UsageHistoryFilter {
            wallpaper_id: Some("wallpaper-1".into()),
            applied_after: Some("2026-05-01T00:00:00Z".into()),
            applied_before: Some("2026-05-30T00:00:00Z".into()),
        };

        assert_eq!(round_trip(&request), request);
        assert_eq!(round_trip(&filter), filter);
    }

    #[test]
    fn fake_adapter_keeps_platform_response_neutral() {
        let adapter = FakeWallpaperAdapter::new();
        let result = adapter
            .apply_all_displays(Path::new("/wallpapers/focus.png"))
            .expect("apply");

        assert_eq!(result.adapter, "fake");
        assert_eq!(result.message, "Applied to all displays.");
        assert_eq!(
            adapter.applied_paths.borrow().as_slice(),
            &[PathBuf::from("/wallpapers/focus.png")]
        );
        assert!(!result.message.to_ascii_lowercase().contains("macos"));
    }

    #[test]
    fn unsupported_adapter_returns_stable_error_code() {
        struct UnsupportedAdapter;

        impl WallpaperAdapter for UnsupportedAdapter {
            fn adapter_name(&self) -> &'static str {
                "unsupported"
            }

            fn apply_all_displays(
                &self,
                _wallpaper_path: &Path,
            ) -> Result<PlatformResult, WallpaperAdapterError> {
                Err(WallpaperAdapterError {
                    code: WallpaperAdapterErrorCode::Unsupported,
                    message: "Wallpaper application is not supported on this platform yet.".into(),
                })
            }
        }

        let error = UnsupportedAdapter
            .apply_all_displays(Path::new("/wallpapers/focus.png"))
            .expect_err("unsupported");

        assert_eq!(error.code, WallpaperAdapterErrorCode::Unsupported);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_adapter_reports_missing_file_as_stable_failure() {
        let adapter = SystemWallpaperAdapter;
        let error = adapter
            .apply_all_displays(Path::new("/definitely/missing/wallpaper.png"))
            .expect_err("missing file");

        assert_eq!(error.code, WallpaperAdapterErrorCode::Failed);
    }

    #[test]
    fn apply_accepted_wallpaper_records_history_and_use_count() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("focus.png");
        std::fs::write(&path, "placeholder").expect("write file");
        let repository = WallpaperRepository::open_memory().expect("repo");
        repository
            .upsert_wallpaper(&sample_wallpaper(
                "wallpaper-focus",
                WallpaperStatus::Accepted,
                path.clone(),
            ))
            .expect("wallpaper");
        let adapter = FakeWallpaperAdapter::new();
        let service = WallpaperApplicationService::new(&repository, &adapter);

        let entry = service
            .apply_wallpaper("wallpaper-focus")
            .expect("apply wallpaper");
        let updated = repository
            .get_wallpaper("wallpaper-focus")
            .expect("updated wallpaper");
        let history = service.list_usage_history().expect("history");

        assert_eq!(entry.wallpaper_id, "wallpaper-focus");
        assert_eq!(updated.use_count, 1);
        assert!(updated.last_applied_at.is_some());
        assert_eq!(history.len(), 1);
        assert_eq!(adapter.applied_paths.borrow().as_slice(), &[path]);
    }

    #[test]
    fn local_first_flow_imports_curates_applies_and_lists_history() {
        let dir = tempdir().expect("tempdir");
        let source = dir.path().join("focus.png");
        write_test_image(&source, 2400, 1350, [24, 48, 36]);
        let repository = WallpaperRepository::open_memory().expect("repo");
        let library_service = WallpaperLibraryService::new(&repository);
        let adapter = FakeWallpaperAdapter::new();
        let application_service = WallpaperApplicationService::new(&repository, &adapter);

        let summary = library_service
            .add_import_source(dir.path())
            .expect("import folder");
        let inbox_item = library_service.list_inbox().expect("inbox").remove(0);
        let collection = library_service
            .create_collection("Focus".into(), Some("Quiet work".into()))
            .expect("collection");
        let accepted_item = library_service
            .accept_wallpaper(
                &inbox_item.id,
                vec!["Calm".into()],
                vec![collection.id.clone()],
            )
            .expect("accept");
        let filtered = library_service
            .list_wallpapers(WallpaperFilter {
                tag_names: vec!["calm".into()],
                collection_ids: vec![collection.id],
                ..WallpaperFilter::default()
            })
            .expect("filtered wallpapers");
        let entry = application_service
            .apply_wallpaper(&accepted_item.id)
            .expect("apply wallpaper");
        let history = application_service.list_usage_history().expect("history");
        let updated = repository
            .get_wallpaper(&accepted_item.id)
            .expect("updated wallpaper");
        let calm_tag = library_service
            .upsert_tags(vec!["calm".into()], TagKind::Atmosphere)
            .expect("tag reuse");

        assert_eq!(summary.created, 1);
        assert_eq!(inbox_item.status, WallpaperStatus::Inbox);
        assert_eq!(accepted_item.status, WallpaperStatus::Accepted);
        assert_eq!(accepted_item.tags[0].name, "calm");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].id, accepted_item.id);
        assert_eq!(entry.wallpaper_id, accepted_item.id);
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].wallpaper_id, accepted_item.id);
        assert_eq!(updated.use_count, 1);
        assert!(updated.last_applied_at.is_some());
        assert_eq!(calm_tag[0].id, accepted_item.tags[0].id);
        assert_eq!(adapter.applied_paths.borrow().as_slice(), &[source]);
    }

    #[test]
    fn apply_rejects_non_accepted_wallpaper_without_history() {
        let repository = WallpaperRepository::open_memory().expect("repo");
        repository
            .upsert_wallpaper(&sample_wallpaper(
                "wallpaper-inbox",
                WallpaperStatus::Inbox,
                PathBuf::from("/tmp/inbox.png"),
            ))
            .expect("wallpaper");
        let adapter = FakeWallpaperAdapter::new();
        let service = WallpaperApplicationService::new(&repository, &adapter);

        let error = service
            .apply_wallpaper("wallpaper-inbox")
            .expect_err("not accepted");

        assert_eq!(error.code, SerenErrorCode::NotAccepted);
        assert!(service.list_usage_history().expect("history").is_empty());
        assert_eq!(
            repository
                .get_wallpaper("wallpaper-inbox")
                .unwrap()
                .use_count,
            0
        );
    }

    #[test]
    fn adapter_failure_does_not_record_history_or_increment_use_count() {
        let repository = WallpaperRepository::open_memory().expect("repo");
        repository
            .upsert_wallpaper(&sample_wallpaper(
                "wallpaper-focus",
                WallpaperStatus::Accepted,
                PathBuf::from("/tmp/focus.png"),
            ))
            .expect("wallpaper");
        let adapter = FailingAdapter {
            error_code: WallpaperAdapterErrorCode::Failed,
        };
        let service = WallpaperApplicationService::new(&repository, &adapter);

        let error = service
            .apply_wallpaper("wallpaper-focus")
            .expect_err("adapter failure");

        assert_eq!(error.code, SerenErrorCode::PlatformFailure);
        assert!(service.list_usage_history().expect("history").is_empty());
        assert_eq!(
            repository
                .get_wallpaper("wallpaper-focus")
                .unwrap()
                .use_count,
            0
        );
    }
}

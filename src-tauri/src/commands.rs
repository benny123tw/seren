use crate::app::{health_check, HealthCheck};
use crate::wallpaper_application::{
    ApplyWallpaperRequest, SystemWallpaperAdapter, UsageHistoryFilter, WallpaperApplicationService,
    WallpaperUsageEntry,
};
use crate::wallpaper_library::{
    AcceptWallpaperRequest, CollectionRequest, ImportScanSummary, ImportSourceRequest,
    RejectWallpaperRequest, SerenError, TagKind, UpdateCollectionRequest, UpsertTagsRequest,
    WallpaperCollection, WallpaperFilter, WallpaperItem, WallpaperLibraryService, WallpaperTag,
};
use crate::AppState;
use tauri::State;

#[tauri::command]
pub fn health() -> HealthCheck {
    health_check()
}

#[tauri::command]
pub async fn add_import_source(
    state: State<'_, AppState>,
    request: ImportSourceRequest,
) -> Result<ImportScanSummary, SerenError> {
    let repository = state.repository.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let repository = repository.lock().map_err(lock_error)?;
        WallpaperLibraryService::new(&repository).add_import_source(request.path)
    })
    .await
    .map_err(|error| SerenError::storage(format!("Import task failed: {error}")))?
}

#[tauri::command]
pub fn list_inbox(state: State<'_, AppState>) -> Result<Vec<WallpaperItem>, SerenError> {
    let repository = state.repository.lock().map_err(lock_error)?;
    WallpaperLibraryService::new(&repository).list_inbox()
}

#[tauri::command]
pub fn accept_wallpaper(
    state: State<'_, AppState>,
    request: AcceptWallpaperRequest,
) -> Result<WallpaperItem, SerenError> {
    let repository = state.repository.lock().map_err(lock_error)?;
    WallpaperLibraryService::new(&repository).accept_wallpaper(
        &request.id,
        request.tags,
        request.collection_ids,
    )
}

#[tauri::command]
pub fn reject_wallpaper(
    state: State<'_, AppState>,
    request: RejectWallpaperRequest,
) -> Result<WallpaperItem, SerenError> {
    let repository = state.repository.lock().map_err(lock_error)?;
    WallpaperLibraryService::new(&repository).reject_wallpaper(&request.id, request.reason)
}

#[tauri::command]
pub fn list_wallpapers(
    state: State<'_, AppState>,
    filter: WallpaperFilter,
) -> Result<Vec<WallpaperItem>, SerenError> {
    let repository = state.repository.lock().map_err(lock_error)?;
    WallpaperLibraryService::new(&repository).list_wallpapers(filter)
}

#[tauri::command]
pub fn create_collection(
    state: State<'_, AppState>,
    request: CollectionRequest,
) -> Result<WallpaperCollection, SerenError> {
    let repository = state.repository.lock().map_err(lock_error)?;
    WallpaperLibraryService::new(&repository).create_collection(request.name, request.description)
}

#[tauri::command]
pub fn update_collection(
    state: State<'_, AppState>,
    request: UpdateCollectionRequest,
) -> Result<WallpaperCollection, SerenError> {
    let repository = state.repository.lock().map_err(lock_error)?;
    WallpaperLibraryService::new(&repository).update_collection(
        request.id,
        request.name,
        request.description,
    )
}

#[tauri::command]
pub fn list_collections(
    state: State<'_, AppState>,
) -> Result<Vec<WallpaperCollection>, SerenError> {
    let repository = state.repository.lock().map_err(lock_error)?;
    WallpaperLibraryService::new(&repository).list_collections()
}

#[tauri::command]
pub fn delete_collection(state: State<'_, AppState>, id: String) -> Result<(), SerenError> {
    let repository = state.repository.lock().map_err(lock_error)?;
    WallpaperLibraryService::new(&repository).delete_collection(&id)
}

#[tauri::command]
pub fn upsert_tags(
    state: State<'_, AppState>,
    request: UpsertTagsRequest,
) -> Result<Vec<WallpaperTag>, SerenError> {
    let repository = state.repository.lock().map_err(lock_error)?;
    WallpaperLibraryService::new(&repository).upsert_tags(request.names, request.kind)
}

#[tauri::command]
pub fn apply_wallpaper(
    state: State<'_, AppState>,
    request: ApplyWallpaperRequest,
) -> Result<WallpaperUsageEntry, SerenError> {
    let repository = state.repository.lock().map_err(lock_error)?;
    let adapter = SystemWallpaperAdapter;
    WallpaperApplicationService::new(&repository, &adapter).apply_wallpaper(&request.id)
}

#[tauri::command]
pub fn list_usage_history(
    state: State<'_, AppState>,
    _filter: UsageHistoryFilter,
) -> Result<Vec<WallpaperUsageEntry>, SerenError> {
    let repository = state.repository.lock().map_err(lock_error)?;
    let adapter = SystemWallpaperAdapter;
    WallpaperApplicationService::new(&repository, &adapter).list_usage_history()
}

fn lock_error<T>(_error: std::sync::PoisonError<T>) -> SerenError {
    SerenError::storage("Application state lock was poisoned.")
}

#[allow(dead_code)]
fn _tag_kind_is_part_of_command_contract(kind: TagKind) -> TagKind {
    kind
}

pub mod app;
pub mod commands;
pub mod image_analysis;
pub mod storage;
pub mod wallpaper_application;
pub mod wallpaper_library;

use std::sync::{Arc, Mutex};
use storage::WallpaperRepository;
use tauri::Manager;

pub struct AppState {
    pub repository: Arc<Mutex<WallpaperRepository>>,
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let app_data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&app_data_dir)?;
            let repository = WallpaperRepository::open(app_data_dir.join("seren.sqlite"))
                .map_err(|error| Box::<dyn std::error::Error>::from(error.message))?;
            app.manage(AppState {
                repository: Arc::new(Mutex::new(repository)),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::health,
            commands::add_import_source,
            commands::list_inbox,
            commands::accept_wallpaper,
            commands::reject_wallpaper,
            commands::list_wallpapers,
            commands::create_collection,
            commands::update_collection,
            commands::list_collections,
            commands::delete_collection,
            commands::upsert_tags,
            commands::apply_wallpaper,
            commands::list_usage_history,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run Seren");
}

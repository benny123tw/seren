//! Seren 的核心：圖庫、螢幕、匯入、輪播。不含介面，也不依賴 Tauri。

pub mod analyze;
pub mod color;
pub mod decode;
pub mod desktop;
pub mod display;
pub mod duplicates;
pub mod engine;
mod error;
pub mod events;
pub mod import;
pub mod render;
pub mod resident;
pub mod rotate;
pub mod search;
pub mod store;
pub mod trash;
pub mod watch;
#[cfg(windows)]
mod win;

pub use error::{Error, Result};

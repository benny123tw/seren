//! ⌥⌘S (Ctrl+Alt+S on Windows) opens Seren from anywhere.

use crate::emerge;
use tauri::AppHandle;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

pub fn keys() -> Shortcut {
    let hold = if cfg!(target_os = "macos") { Modifiers::SUPER } else { Modifiers::CONTROL };
    Shortcut::new(Some(hold | Modifiers::ALT), Code::KeyS)
}

pub fn set(app: &AppHandle) -> tauri::Result<()> {
    app.plugin(tauri_plugin_global_shortcut::Builder::new().build())?;
    // The probe turns the keys on itself, only for the moment it tests them
    #[cfg(all(feature = "probe", target_os = "macos"))]
    if std::env::var_os("SEREN_FAKE").is_some() {
        return Ok(());
    }
    // Another app may already have these keys. Seren works without them
    if let Err(e) = listen(app) {
        eprintln!("could not register the shortcut: {e}");
    }
    Ok(())
}

pub fn listen(app: &AppHandle) -> Result<(), tauri_plugin_global_shortcut::Error> {
    app.global_shortcut().on_shortcut(keys(), |app, _, e| {
        if e.state == ShortcutState::Pressed {
            let _ = emerge(app);
        }
    })
}

/// Whether the keys are ours, so the popover only shows them when they work.
#[tauri::command]
pub fn summons(app: AppHandle) -> bool {
    app.global_shortcut().is_registered(keys())
}

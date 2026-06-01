## Why

Seren needs a local-first wallpaper library before daily switching or richer atmosphere features can feel personal. Users need a reliable way to gather, review, organize, and apply wallpapers from files they already own without losing source context or creating duplicates, and the first version must feel visually polished because Seren is a personal atmosphere app rather than a plain utility.

## What Changes

- Add local wallpaper acquisition from user-selected files and folders, with imported items entering an inbox before they become part of the accepted library.
- Add wallpaper metadata indexing for dimensions, aspect ratio, import source, import status, dominant colors, duplicate identity, quality flags, tags, collections, and usage history.
- Add atmosphere-oriented organization through tags and collections so wallpapers can be curated by feeling and purpose rather than only by folder.
- Add manual wallpaper application from the accepted library and record each application in usage history.
- Add duplicate and quality checks that help users decide whether an inbox item is accepted, rejected, or skipped.
- Add a Tauri desktop shell with a Vue 3, Vite, TypeScript, and Tailwind CSS frontend so the wallpaper library can prioritize a refined visual browsing and curation experience while Rust owns performance-sensitive local work.

## Non-Goals

- Daily automatic wallpaper rotation is not included in this change.
- Online wallpaper discovery, API connectors, and source subscriptions are not included in this change.
- AI-generated wallpapers, procedural wallpaper rendering, ambient audio, calendar integration, and weather-aware modes are not included in this change.
- Cross-device sync and cloud storage are not included in this change.

## Capabilities

### New Capabilities

- `wallpaper-library`: Import local wallpapers, review inbox items, accept or reject wallpapers, manage tags and collections, and inspect metadata, duplicate status, quality flags, and usage history.
- `wallpaper-application`: Apply an accepted wallpaper to the desktop manually and persist an application history entry that can support future rollback and rotation behavior.

### Modified Capabilities

(none)

## Impact

- Affected specs: wallpaper-library, wallpaper-application
- Affected code:
  - New: src-tauri/Cargo.toml
  - New: src-tauri/src/main.rs
  - New: src-tauri/src/app.rs
  - New: src-tauri/src/wallpaper_library.rs
  - New: src-tauri/src/wallpaper_application.rs
  - New: src-tauri/src/storage.rs
  - New: src-tauri/src/image_analysis.rs
  - New: src-tauri/src/commands.rs
  - New: src-tauri/tauri.conf.json
  - New: Cargo.toml
  - New: package.json
  - New: src/main.ts
  - New: src/App.vue
  - New: src/style.css
  - New: src/lib/wallpaper-library.ts
  - New: src/lib/wallpaper-application.ts
  - New: src/lib/design/tokens.ts
  - New: src/lib/components/WallpaperInbox.vue
  - New: src/lib/components/WallpaperLibrary.vue
  - New: src/lib/components/WallpaperGrid.vue
  - New: src/lib/components/WallpaperDetail.vue
  - New: src/lib/components/CollectionManager.vue
  - New: src/lib/components/ApplyWallpaperButton.vue
  - New: tests/wallpaper_library.rs
  - New: tests/wallpaper_application.rs
  - Modified: AGENTS.md
  - Removed: none

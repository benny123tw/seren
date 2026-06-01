## 1. Application Foundation

- [x] 1.1 Scaffold the Tauri desktop app to `Use Tauri with a Rust-owned domain core`, `Use Vue 3 and Vite for a design-first frontend shell`, and expose a Vue 3, Vite, TypeScript, and Tailwind CSS frontend shell; verify with `cargo check` for Rust crates and `pnpm run build` for the frontend.
- [x] 1.2 Define shared Rust domain types and typed error codes for `WallpaperItem`, `WallpaperCollection`, `WallpaperTag`, `WallpaperUsageEntry`, `QualityFlag`, scan summaries, filters, and command responses; verify with Rust serialization round-trip tests for every public data shape.

## 2. Storage and Image Analysis

- [x] 2.1 Implement `Persist wallpaper metadata` with SQLite migrations and repository methods that persist metadata in SQLite and assets in app data storage for wallpaper records, tags, collections, relationships, duplicate groups, and usage history; verify with repository tests that data survives database reopen.
- [x] 2.2 Implement image decoding, thumbnail generation, dominant color extraction, content hashing, perceptual hashing, and baseline `too-small`, `unsupported-format`, `unreadable-file`, `aspect-mismatch`, and `duplicate` quality flags; verify with image analysis tests covering valid images, low-resolution images, unsupported files, unreadable files, exact duplicates, and near duplicates.

## 3. Library Lifecycle

- [x] 3.1 Implement `Import local wallpaper sources` by scanning selected files and folders into inbox records while continuing after per-file failures; verify with scanner tests that mixed folders return discovered, created, duplicate, unsupported, and failed counts.
- [x] 3.2 Implement `Maintain explicit inbox review state` and `Treat the inbox as an explicit review state` so new imports remain `inbox` and accepted library queries exclude inbox and rejected items; verify with lifecycle tests that imported items are visible only through inbox APIs before acceptance.
- [x] 3.3 Implement `Accept and reject inbox items` so acceptance assigns tags and collections while rejection preserves metadata that prevents unintentional re-import; verify with transition tests for accepted and rejected records.
- [x] 3.4 Implement `Detect duplicates and quality flags` in the import lifecycle so duplicate records receive a duplicate group and review flag without deleting files automatically; verify with duplicate import tests using repeated and visually similar images.

## 4. Curation Model

- [x] 4.1 Implement `Manage atmosphere tags` with case-insensitive normalization and tag kinds `atmosphere`, `technical`, and `custom`; verify with tests that `Calm` and `calm` resolve to one tag.
- [x] 4.2 Implement `Manage wallpaper collections` with create, update, and delete behavior that never deletes wallpaper files or wallpaper records; verify with collection tests that wallpapers remain accepted after collection deletion.
- [x] 4.3 Implement `Browse and filter accepted wallpapers` by tags, collections, quality flags, aspect ratio, text query, and recency while excluding inbox and rejected records; verify with repository filter tests matching the spec table examples.

## 5. Wallpaper Application

- [x] 5.1 Implement a `WallpaperAdapter` boundary to split acquisition, library, image analysis, and application boundaries while satisfying `Keep application platform boundary stable` for command callers; verify with fake-adapter tests that OS-specific details do not appear in command responses.
- [x] 5.2 Implement macOS support to start with macOS wallpaper application behind a platform adapter and return `platform-unsupported` on unsupported platforms; verify with adapter tests that supported and unsupported platform paths return stable results.
- [x] 5.3 Implement `Apply accepted wallpaper manually`, `Persist usage history`, and `Surface platform application failures` so successful applications create history and increment use count while failed or non-accepted applications do not; verify with command tests using a fake adapter for success, `not-accepted`, and adapter failure cases.

## 6. Frontend Workflow

- [x] 6.1 Implement Tauri command bindings that `Keep the Rust core UI-agnostic` for import, inbox listing, accept, reject, library filtering, tag upsert, collection management, apply, and history; verify with TypeScript type checks and mocked command tests for request and response shapes.
- [x] 6.2 Implement design-system tokens and dependency hygiene to `Pin frontend dependencies and audit supply-chain risk` for Vue 3, Vite, TypeScript, Tailwind CSS, Reka UI or shadcn-vue primitives, TanStack Vue Virtual, VueUse, @lucide/vue, Oxlint, and Oxfmt; verify with lockfile review, `pnpm run build`, `pnpm run lint`, `pnpm run format:check`, and a dependency audit command supported by pnpm.
- [x] 6.3 Implement the inbox, virtualized library grid, wallpaper detail, tag and collection management, apply button, and usage history views to `Protect the image-heavy UI with precomputed thumbnails and batched IPC` so users can complete the local-first management loop without direct database access; verify with frontend component tests or manual Tauri run assertions for import review, curation, application, history display, and non-overlapping responsive layout.

## 7. End-to-End Verification

- [x] 7.1 Add integration coverage for a complete local-first flow: import a folder, review inbox items, accept one wallpaper with atmosphere tags and a collection, filter the accepted library, apply the wallpaper, and view usage history; verify with an automated Rust or Tauri integration test plus `spectra validate add-wallpaper-library-management`.

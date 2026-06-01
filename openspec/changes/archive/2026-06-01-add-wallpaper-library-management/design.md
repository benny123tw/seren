## Context

Seren is a new desktop app whose first product surface is a local-first atmosphere and wallpaper library. The initial implementation establishes a Rust-owned domain core for image scanning, metadata, duplicate detection, quality flags, and wallpaper application, with a Tauri desktop shell exposing typed commands to a Vue frontend UI.

The project currently has no application source, so this change defines the first runtime structure. The design prioritizes local ownership, predictable metadata, a narrow OS integration boundary, and a polished image-library experience so later daily rotation and atmosphere modes can build on curated library state instead of random filesystem shuffle.

## Goals / Non-Goals

**Goals:**

- Provide a local wallpaper acquisition flow for files and folders.
- Keep new images in an inbox until the user accepts or rejects them.
- Persist accepted wallpapers, metadata, atmosphere tags, collections, duplicate identity, quality flags, and usage history in a local store.
- Provide manual wallpaper application for accepted wallpapers.
- Define a platform adapter boundary for desktop wallpaper changes, with macOS support required for the first implementation and room for other operating systems later.
- Keep image analysis and persistence in Rust for performance and consistency.
- Use a design-first Vue frontend stack that supports refined layout, typography, motion, and image-grid performance without moving product logic out of Rust.

**Non-Goals:**

- Daily automatic wallpaper rotation, schedulers, and background daemons.
- Online discovery sources, API connectors, downloads from URLs, or source subscriptions.
- AI-generated or procedural wallpapers.
- Ambient audio, calendar-aware modes, weather-aware modes, cross-device sync, or cloud storage.
- Full theme management outside wallpaper application.

## Decisions

### Use Tauri with a Rust-owned domain core

Seren will use Tauri so Rust owns filesystem scanning, image metadata, hashing, persistence, and OS wallpaper application while the frontend focuses on review and curation workflows. This keeps performance-sensitive work close to native APIs and avoids duplicating domain logic in TypeScript.

Alternative considered: a pure Rust native UI. That would reduce the JavaScript surface, but it would slow down interface iteration for inbox review, tagging, filtering, and library browsing.

### Use Vue 3 and Vite for a design-first frontend shell

The first frontend shell will use Vue 3, Vite, TypeScript, Tailwind CSS, Reka UI or shadcn-vue primitives, TanStack Vue Virtual, VueUse, @lucide/vue, Oxlint, and Oxfmt. Vue matches the user's existing fluency, Vite keeps the Tauri frontend simple, Tailwind supports fast design-token iteration, headless primitives preserve custom visual direction, TanStack Vue Virtual protects wallpaper-grid performance as the library grows, and Oxc tooling keeps the project on the current Vite 8 path.

Alternative considered: Svelte 5. Svelte is a strong fit for polished interfaces, but Vue gives the project faster personal iteration because the user already thinks in Vue.

Alternative considered: React. React has a larger ecosystem, but it adds less personal leverage for this project and is not needed for the local-first library workflow.

### Keep the Rust core UI-agnostic

The Rust domain core will expose typed commands and serializable view data without depending on Vue-specific concepts. Vue owns presentation, local interaction state, and visual composition; Rust owns library truth, image processing, persistence, and platform actions.

Alternative considered: place library state directly in the Vue frontend and call Rust only for filesystem and platform operations. That would make early UI work faster, but it would weaken future daily rotation, background operation, and testability.

### Protect the image-heavy UI with precomputed thumbnails and batched IPC

The frontend will render thumbnail records and view models produced by Rust instead of full-size source images. Grid browsing will use virtualization, and Tauri command calls will return batched data for inbox and library views to avoid chatty IPC.

Alternative considered: lazy-load full files from the frontend. That is simpler in a web-only app, but it risks slow scrolling, high memory use, and inconsistent file access inside the desktop shell.

### Pin frontend dependencies and audit supply-chain risk

The project will use a pnpm lockfile, exact package versions, Oxlint, Oxfmt, Vite's Oxc minifier, and the non-deprecated @lucide/vue package. TanStack dependencies stay limited to the packages actually needed for the app. Dependency updates will be intentional because supply-chain incidents can affect npm packages even when the app is local-first.

Alternative considered: broad semver ranges for faster upgrades. That reduces maintenance friction, but it increases risk for a desktop app that handles local files.

### Persist metadata in SQLite and assets in app data storage

The wallpaper library will store records in SQLite under the app data directory. Imported standalone files will be copied into an app-managed asset directory; watched-folder items will remain referenced by their original path while storing derived thumbnails and metadata locally.

Alternative considered: JSON files. JSON is easier to inspect, but querying by tags, status, quality flags, usage, and duplicate groups becomes brittle as the library grows.

### Treat the inbox as an explicit review state

Newly discovered files become `inbox` items, not accepted wallpapers. Users explicitly accept, reject, or ignore them. This prevents watched folders and drag/drop imports from polluting curated atmosphere collections.

Alternative considered: auto-accept all imports. That is faster at first, but weakens the product premise that Seren is a curated atmosphere library rather than a file shuffle tool.

### Split acquisition, library, image analysis, and application boundaries

The Rust code separates wallpaper acquisition/library behavior from image analysis and OS application. Acquisition owns source scanning and item lifecycle. Image analysis owns dimensions, hashes, colors, and quality flags. Application owns setting a wallpaper and recording usage history through a platform adapter.

Alternative considered: one large command module. That is quicker to scaffold, but it makes future daily rotation and platform support harder to reason about.

### Start with macOS wallpaper application behind a platform adapter

The first platform implementation supports macOS because the development environment is macOS. The public command contract does not expose macOS-specific details, so later Windows/Linux implementations can satisfy the same application behavior.

Alternative considered: implement every platform in v1. Cross-platform behavior matters, but it would expand the first change before the library model is proven.

## Implementation Contract

The implementation exposes a local-first wallpaper library through Tauri commands backed by Rust services and SQLite. The frontend is a Vue 3 and Vite single-page app compiled into the Tauri shell.

**Core data shapes:**

- `WallpaperItem`: id, status (`inbox`, `accepted`, `rejected`), source kind (`copied_file`, `watched_file`), source path when available, managed asset path when copied, thumbnail path, width, height, aspect ratio, dominant colors, content hash, perceptual hash, duplicate group id when detected, quality flags, created timestamp, updated timestamp, accepted timestamp, rejected timestamp, last applied timestamp, use count.
- `WallpaperCollection`: id, name, description, created timestamp, updated timestamp.
- `WallpaperTag`: id, name, kind (`atmosphere`, `technical`, `custom`), created timestamp.
- `WallpaperUsageEntry`: id, wallpaper id, applied timestamp, display target (`all_displays` for this change), platform result, previous wallpaper reference when the platform can provide it.
- `QualityFlag`: code plus message. Required codes are `too-small`, `unsupported-format`, `unreadable-file`, `aspect-mismatch`, and `duplicate`.

**Required Tauri command behavior:**

- `add_import_source(path)`: scans a file or folder path selected by the user and creates inbox items for supported images. The command returns counts for discovered, created, duplicate, unsupported, and failed files.
- `list_inbox()`: returns wallpaper items whose status is `inbox`, newest first.
- `accept_wallpaper(id, tags, collection_ids)`: moves an inbox item to `accepted`, associates provided tags and collections, and returns the updated item.
- `reject_wallpaper(id, reason)`: moves an inbox item to `rejected` and keeps enough metadata to avoid re-importing the same file as new without user intent.
- `list_wallpapers(filter)`: returns accepted wallpapers filtered by tags, collections, quality flags, aspect ratio, text query, and recency when provided.
- `create_collection(name, description)`, `update_collection(id, name, description)`, and `delete_collection(id)`: manage collections without deleting wallpaper files.
- `upsert_tags(names, kind)`: creates missing tags and returns tag records.
- `apply_wallpaper(id)`: applies an accepted wallpaper to all displays through the platform adapter, records a usage entry, increments use count, updates last applied timestamp, and returns the usage entry.
- `list_usage_history(filter)`: returns application history newest first.

**Frontend contract:**

- The frontend stack uses Vue 3, Vite, TypeScript, Tailwind CSS, Reka UI or shadcn-vue primitives, TanStack Vue Virtual, VueUse, @lucide/vue, Oxlint, and Oxfmt.
- The wallpaper grid renders virtualized thumbnail cards using Rust-generated thumbnail paths and metadata view models.
- The frontend does not read the SQLite database or scan the filesystem directly.
- Tauri command bindings define typed request and response shapes for import, inbox, library filters, tag upsert, collection management, wallpaper application, and history.
- Visual system tokens for color, spacing, radius, typography, and motion live in frontend source and are used by the inbox, library, detail, collection, and apply workflows.

**Failure modes:**

- Commands return typed errors with stable codes and human-readable messages.
- Unsupported and unreadable files are recorded as failed scan results; scanning continues for other files.
- Duplicate files are not created as new accepted wallpapers automatically; they are reported in import counts and represented as inbox items with a `duplicate` quality flag only when user review is useful.
- `apply_wallpaper(id)` fails with `not-accepted` if the item is not accepted and `platform-unsupported` if the current OS adapter cannot set wallpapers.
- File deletion outside Seren does not delete metadata immediately. Missing files are flagged on next scan or apply attempt.

**Acceptance criteria:**

- Rust tests cover import scanning for valid images, unsupported files, unreadable files, exact duplicates, near-duplicate grouping, accept/reject transitions, tag and collection assignment, and usage history persistence.
- Platform adapter tests cover command behavior with a fake wallpaper adapter and verify that failed application does not increment use count.
- The Vue frontend can display an inbox, accept/reject items, browse accepted wallpapers through a virtualized grid, manage collections/tags, apply a wallpaper, and see history without directly reading the database.
- Frontend verification includes TypeScript checks, production build, and a manual or automated viewport check that the initial inbox/library/detail workflow has no overlapping text, broken thumbnail layout, or non-virtualized full library rendering.
- `spectra validate add-wallpaper-library-management` passes before implementation begins.

**Scope boundaries:**

- In scope: local files and folders, inbox review, accepted library, tags, collections, quality flags, duplicate detection, manual apply, and history.
- Out of scope: timers, daily rotation, online imports, AI generation, audio, weather, calendar, sync, and multi-display per-monitor assignment beyond applying the same wallpaper to all displays.

## Risks / Trade-offs

- [Risk] Platform wallpaper APIs behave differently across operating systems. → Mitigation: isolate OS-specific calls behind a `WallpaperAdapter` trait and test command behavior with a fake adapter.
- [Risk] Large folder scans can block the UI. → Mitigation: perform scanning in Rust async/background tasks and return progress-ready summaries even if live progress is not part of this change.
- [Risk] Perceptual duplicate detection can produce false positives. → Mitigation: keep duplicate status as a review flag and never delete or reject files automatically.
- [Risk] Watched-folder references can break when files move. → Mitigation: keep stable hashes and flag missing files instead of silently removing library records.
- [Risk] Copying every imported file can consume disk space. → Mitigation: copy only standalone imports into managed storage and reference watched-folder files in place.
- [Risk] A polished web UI can still feel slow in Tauri when the grid renders too many images or makes too many IPC calls. → Mitigation: precompute thumbnails in Rust, virtualize the grid, and batch command responses for inbox and library views.
- [Risk] npm ecosystem supply-chain incidents can affect frontend dependencies. → Mitigation: use a pnpm lockfile, exact package versions, non-deprecated packages, Oxlint/Oxfmt checks, keep TanStack usage limited to virtual scrolling, and review dependency updates before accepting them.

## Migration Plan

There is no existing application data to migrate. The first launch creates the app data directory, SQLite database, managed asset directory, and thumbnail directory. Rollback for this change is deleting the local app data directory and removing the new app source files.

## Open Questions

- The first implementation uses 1920x1080 pixels as the `too-small` threshold until display detection provides a better local threshold.
- Multi-display per-monitor assignment is deferred, but the data model keeps `display target` explicit so later rotation rules do not need to rewrite usage history.

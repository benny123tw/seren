# seren-core

The core of the Seren rewrite: library, import, screens, rotation. It has no interface and does not depend on Tauri. It is a workspace of its own.

```bash
cargo test
```

Two more tests use the real trash and a temporary disk image; they are skipped by default, and `-- --ignored` runs them. After changing the Windows parts, use `./check-windows.sh` to check on a Mac that they compile.

## Modules

| File | What it does |
|---|---|
| `store` | SQLite library and settings. Only records where files are; never moves, renames or deletes the user's files |
| `import` | Scans folders and reads pictures in the background; can pause, resume and stop |
| `watch` | Watches folders and says when to scan again |
| `film` | Videos, macOS only: how long one runs, and its first frame |
| `decode`, `analyze` | Decoding, thumbnails (128/320/640 high), average color, main colors, comparison fingerprint |
| `search`, `duplicates` | Filtering and sorting, finding pictures with similar colors, finding different versions of one picture |
| `display`, `render` | Cropping, spanning several screens by their real millimeters, writing the cropped pictures and the ones for the big picture view |
| `rotate` | When to change, and which picture comes next |
| `engine` | Hanging pictures and albums, span, try-on, undo, trashing, rotation |
| `resident` | The resident loop: changes pictures on time and catches up when the system reports something |
| `desktop`, `events`, `trash`, `login` | The operating system: wallpaper and screens, system notifications, trash, start at login. One version each for macOS and Windows |

## Connecting the interface

- Give `Watch::start` the library's folder (`Store::dir`); activity inside it doesn't count. It doesn't fire at the start, so run `import::run` yourself once, and after that only in its callback, so two never run at once. Call `Watch::set` after adding or removing folders.
- `import::run` blocks the thread, so run it in the background; `Control` lets the interface pause it.
- For a wallpaper that isn't in the library, use `import::look` to get its thumbnail and colors without adding it; `import::count` counts the pictures in a folder.
- A video (`Image::seconds` is set) is read and hung through its first frame, which the library keeps in `stills/`. Get the file to read pixels from with `film::source`; for a picture that is the picture itself. `import::run` takes the videos it is given and never looks for any in folders.
- To know which file a screen is showing, use `Engine::current`; don't ask `Desktop` directly. `Engine::up` says which picture of the library that is on every screen, a try-on included; `app/` plays videos by it.
- The photo wall is in [`app/`](../app/README.md); see `app/src-tauri/src/shelf.rs` for how it connects.
- Staying resident: wrap what `Events::listen` receives in `Note::System`, send it into a channel, and run `resident::run` on another thread. On macOS, `Events` must be created on the main thread. `resident` in `examples/try.rs` shows a setup you can copy.
- After hanging something else, changing a schedule, ending a try-on or changing settings with `Engine::configure`, send one `Note::Changed`.
- The interface must not lock `Engine` on the main thread, or it deadlocks: changing the wallpaper on macOS waits for the main thread while the engine is locked.
- Try-on: `Engine::try_on` can switch as often as you like; finish with `try_back` or `try_keep`. Call `try_recover` once at startup, which changes back if the last run crashed mid try-on. What can't be changed back right then (screen or drive unplugged, the system refuses, the try-on's Space on macOS isn't showing) is recorded in the library and retried on later `signal` calls; `resident::run` also retries when it starts and when idle. If the system can't say which picture was there originally (a solid color, for example), it returns `Error::Original`.
- Undo: use `Store::put_back` for a removal (`put_folder` first for a whole folder), `Engine::untrash` for trash, `Engine::undo` for hanging, and `ask_again` for Keep both (兩張都留).
- When a file has been moved, point to its new location with `import::relink`, and undo with `Store::place`. If a whole folder has moved, call `Store::move_folder` first.
- Change a folder's width limit with `Store::set_min_width`; it returns the pictures it removed, and you need to scan again afterwards. To undo, set the old width back and `put_back` the removed ones.
- A folder that is being read can be removed directly; whatever hasn't been read yet is skipped.
- Start at login uses `Login`; it opens the app with `login::QUIET`, and when the interface sees that it shouldn't show a window.
- After changing a crop position or the screen gap, call `Engine::refit` once so screens currently showing that picture are cropped again.
- Use `Engine::hang_all` for the same picture everywhere and `hang_span` to span. If one screen can't be changed, the others are changed back too.
- On macOS, the new wallpaper can only be read back 0.2 to 0.3 s after changing it (measured 2026-12-29); `Engine` and `resident` already handle this.

## Decided for now

The design doesn't cover these; changing any of them touches only one place:

- Morning is 7 o'clock; evening is from 19 to 6 (`rotate.rs`).
- The pictures on adjacent screens are 16 mm apart (`Settings::gap`). The system doesn't give bezel widths, so the user must be able to adjust it.
- A new album by default changes every morning, goes out of order, and picks only dark pictures in the evening.
- On every wake (每次喚醒電腦) means the computer waking from sleep; the screen merely dimming and lighting up again doesn't count.
- A change missed while on battery is made up once power is plugged in.
- A folder is rescanned only after 1.5 s of quiet; with constant activity, at most every 20 s (`watch.rs`).
- When the hung picture is trashed, the desktop keeps a copy for now, so it doesn't go blank.

## Known limits

- Opening a library from an older version upgrades it, and that version cannot open it afterwards. A copy from before the upgrade stays next to it as `library-<version>.sqlite`.
- Two videos count as duplicates only if the files are identical.
- Duplicate detection doesn't find cropped versions.
- Pictures with a moved focus point and spanned pictures are re-encoded as sRGB, losing some of a wide gamut. Those without a moved focus use the original file and are unaffected.
- Switching Spaces puts back the picture Seren remembers, so while Seren is open, what the user sets in System Settings gets overwritten. `Settings::follow_spaces` turns this off. Changes made while Seren is closed are not overwritten: at startup it checks first and leaves changed screens alone from then on (except those with an album). The exception is a Mac screen changed back to the picture from before Seren hung one: the system only reports the current Space, so there is no telling whether the user changed it or this Space just hasn't been filled in yet, and it is always treated as the latter.
- The Windows display style (fill, center) is shared by all screens; while another screen still shows a Seren picture, undo brings back the picture only, not the style.
- If the original was a dynamic or aerial wallpaper, Undo (復原) can only bring back a still picture.
- If a picture dropped by `Engine::trash` is in an album, the album has one picture fewer. Swapping in the kept one when tidying duplicates is done by `app/`.
- Cropped wallpapers and old thumbnails stay in the library folder; nothing cleans them up yet.
- On macOS, at most about twenty folders are watched at once; the rest are scanned once a minute instead. The system may not report changes made by other computers on a network drive.

## Not yet tried for real

**macOS**
- Two or more screens, real Space switching, real sleep and unplugging the power. The notification wiring was tried with faked notifications, and the reactions with a fake desktop.
- WebP and AVIF originals set directly as wallpaper.

**Windows**: `cargo test` passes on Windows in GitHub Actions (2026-12-31), including real folder watching. The other parts that use system features (wallpaper, screens, lock screen, system decoding, system notifications, start at login, Recycle Bin) are not covered; they are only confirmed to compile. Trying them needs a Windows computer; check these first:
- Changing the wallpaper, the screen list and physical sizes. `cargo run --example try -- <library-dir> screens` only reads.
- With several virtual desktops open, whether it changes the current one or all of them. The docs don't say.
- Lock screen: whether a program not packaged as MSIX can change it.
- HEIC and AVIF rely on system decoding and need extensions installed. Whether orientation and color are right, and whether a missing extension is explained correctly.
- Putting files into the Recycle Bin and taking them back: `cargo test --test library -- --ignored`.
- Whether watching an external drive prevents it from being safely removed.
- Color profiles are ignored for other picture formats, so wide-gamut thumbnails look washed out.

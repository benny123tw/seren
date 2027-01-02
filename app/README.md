# Seren (the rewrite)

The new Tauri + Vue version. It has the photo wall, the big-picture view, try-on, albums, the Desktop page, the Tidy page, settings and the menu bar icon. The library and wallpaper changing are left to [`core/`](../core/README.md). It is its own workspace.

```bash
pnpm install
```

```bash
pnpm app
```

The first build takes a minute or two. This is the real app: on opening it adds each screen's current wallpaper to the new library, **selecting a picture and pressing Enter really changes the wallpaper** (press Undo (復原) or ⌘Z to change it back), and **try-on really changes it too**; press Esc to change it back. **Clicking a picture in the strip on the Desktop page changes it right away**. **Move to Trash (移到垃圾桶) really puts files in the trash**, in the library at once and on the Tidy page after you confirm (press Undo or ⌘Z to put them back). **An album hung on a screen changes pictures on its own**; if you don't want that, press Pause rotation (暫停輪播) on the album page. If the wallpaper was a dynamic or aerial one, only a still picture can be restored. Apart from that, original files are never moved or renamed. If the current wallpaper is in Documents, macOS may first ask whether it can be read.

The library is in `~/Library/Application Support/studio.benny.seren`; set `SEREN_LIBRARY` to put it elsewhere.

## What it does

- Choose a folder (⌘O) or drag one in. Browse while it reads; reading can be paused. Pictures added to or removed from the folder are picked up automatically.
- Search (找圖, ⌘F): color, brightness, which screen it suits, never used, last two months, file name.
- Five sizes (⌘=, ⌘-, pinch), four sort orders.
- Videos (MP4, MOV and M4V, macOS only): drag the files in. A folder never brings its videos in, so phone recordings among the pictures stay out. The wall marks a video with its length. It hangs, rotates, is tried on, copied and trashed like a picture.
- A video on a screen plays behind the desktop icons, over and over and without sound. It pauses while other windows cover the desktop, and on battery if that setting is on, and goes on from there afterwards. Only its first frame shows when one picture spans all screens, on the lock screen, inside Seren, and when Reduce motion is on in System Settings. Quit Seren and the first frame stays as the wallpaper.
- The color strip is the overview, the scrollbar, the filter results and the reading progress. Hover over it to see pictures, click to jump there.
- Arrow keys select a picture, Enter hangs it on the chosen screen, or drag it onto a small screen.
- Big-picture view (看大圖, Space or double-click): where each screen crops it, file information, main colors, pictures with similar colors. ←→ changes picture, Esc returns to the wall.
- Drag the crop box to adjust what is kept; double-click to go back to the center. Each picture remembers one position, shared by all screens; if the picture is on the desktop now, the desktop is re-cropped as soon as you release the mouse.
- Try-on (試看, ⌘T): the main window goes away and a small panel stays at the bottom of the desktop. ←→ changes picture, Enter keeps it, Esc restores the original. Closing the panel or quitting the app also restores it, and after a crash it is restored on the next launch.

- Multiple selection: ⌘ (Ctrl on Windows) or Shift plus click, ⌘A selects all. Then you can start a rotation on the chosen screen (Enter), add to an album (⌘L), or move them to the trash (⌘⌫, Delete on Windows).
- Context menu: right-click a picture on the wall or in the big-picture view, or press "⋯" in the big-picture view. It hangs the picture on any screen or on all of them (⇧Enter), shows the file in Finder (⌘R), copies the picture (⌘C), and moves it to the trash. Right-clicking one of several selected pictures acts on all of them. Opened from the keyboard, it is about what is selected. On macOS the Picture (圖片) menu has these actions too, for the chosen screen or all of them.
- Trashing from the library asks nothing first, because it can be undone, only the latest one. For an earlier one, look in the trash. A picture that is on the desktop stays there. In the big-picture view, the next picture takes its place. Inside an album on Windows, Delete removes the picture from the album, so use the context menu to trash it.
- Albums (合輯, ⌘2; the library is ⌘1): ⌘N makes a new one, or drag files onto the album page. Click the name to change it; the sentence below decides how often it changes, whether it goes in order, whether only dark pictures are picked at night, and which screens it is on. Everything underlined can be clicked.
- Drag pictures within an album to reorder them; ⌫ removes from the album and the picture stays in the library. When an album is deleted, the screen keeps its current picture. Adding, removing, reordering, deleting and starting a rotation can be undone, only the latest one.
- Desktop (桌面, ⌘3): draws each screen at its real size and position, with what is on it now. Click a screen, then a picture in the strip below to hang it. A screen with an album can move on to the next picture.
- Same on all (全部同一張): click a picture and every screen changes together. Span one picture (一張橫跨): first see which part each screen gets and drag to adjust; nothing changes until you press Span (橫跨). Either one is fully reverted by a single undo. Just switching tabs never touches the desktop.
- Screen gap (螢幕間隔): the width skipped when spanning, 16 mm by default. A picture that is spanning is re-cropped to match.
- Top right of the Desktop page: on macOS choose whether to apply to all Spaces, on Windows whether the lock screen changes too.
- Tidy (整理, ⌘4): duplicate pictures, pictures that are too small, files that can't be found. Choosing does not touch files; they are moved to the trash only after you press the button at the bottom right and confirm.
- Duplicates: compared two at a time, ←→ picks which to keep, ↓ keeps both and it never asks again. When a picture has three or more versions, the kept one goes on to be compared with the next. If a discarded one is in an album, it is replaced by the kept one.
- Too small: only those that would be blurry on every connected screen are listed. The frame is the screen where these pictures look best.
- Missing: if files were moved, point it to them; files moved along with them are recognized too, and use counts and albums are kept. A whole folder that is gone, or a drive that is not connected, takes only one line.
- Everything on the Tidy page can be undone. ⌘Z goes back one step at a time; after leaving the page, only the latest thing that actually changed the library or files can be undone.
- Settings (設定, ⌘,): a separate window on macOS, a page in the main window on Windows, also reachable from the "⋯" at the top right.
- Wallpaper folders: removing one only stops listing it; files are untouched and it can be undone. Each folder can take only pictures that are wide enough; ones already in the library that are too narrow are removed too, except those in an album or currently on screen.
- Start at login (登入時啟動): no window pops up after login, only an icon in the menu bar (system tray on Windows), and the Dock icon appears only once the main window is opened. The first time, macOS notifies you that a background item was added. It does not work in the development build started with `pnpm app`.
- Menu bar icon: click it to open a popover showing what is on each screen now, without bringing up the main window. Click a screen and the buttons below act on it: next picture, never show this one again, show it in the library.
- ⌥⌘S (Ctrl+Alt+S on Windows) opens Seren from any app while the icon is there. If another app already has these keys, Windows refuses them, and the popover then does not show them.
- Pause (暫停, in the popover, and also in "⋯" on Windows) stops rotation on all screens together. When you press Resume (繼續), if the album on the chosen screen is paused itself, it is resumed too.
- Never show again (這張以後別再出現): rotation no longer picks it; the picture stays in the library and albums. It can be undone directly until the popover closes; later, press Let it show again (讓它再出現) in the big-picture view.
- Rotation runs only while the app is open. Closing the window only hides it, and pictures keep changing while the icon is there; it stops only with ⌘Q on macOS, or Quit Seren (結束 Seren) in the popover. For an album that picks only dark pictures at night, pressing Next picture (換下一張) yourself switches to a light one if there is no other dark one. A missed change is made up on the next launch. On battery it holds off and catches up when power is connected; videos pause too (用電池時暫停輪播和影片).

## Files

| File | What it does |
|---|---|
| `src/wall.ts`, `src/layout.ts` | The photo wall itself. Bypasses Vue and keeps only the pictures near the viewport |
| `src/shelf.ts` | State shared across the interface |
| `src/albums.ts`, `src/Albums.vue`, `src/Head.vue`, `src/Into.vue` | Albums: available actions, the list, the album page header, the add-to-album popup |
| `src/pictures.ts`, `src/Context.vue` | What can be done to the selected pictures: trash, copy, show in Finder; and the context menu |
| `src/desk.ts`, `src/Desktop.vue`, `src/Reel.vue` | Desktop page: changing wallpaper and undo, the three hanging modes, the picture strip |
| `src/tidy.ts`, `src/Tidy.vue` | Tidy page: what has been chosen, undoing one step at a time, the three tabs |
| `src/settings.ts`, `src/Settings.vue`, `src/Prefs.vue` | Settings: available actions, the groups of settings, the macOS settings window |
| `src/update.ts`, `src-tauri/src/update.rs` | Finding a new version, downloading and installing it. Only Rust talks to the network |
| `src/Tray.vue`, `src-tauri/src/tray.rs` | The menu bar icon and its popover |
| `src/color.ts` | Derives the whole interface's colors from the main screen's wallpaper |
| `src/crop.ts` | The crop math; must match `display::cover` and `display::span` in `core` |
| `src/Detail.vue` | Big-picture view |
| `src/Try.vue`, `src-tauri/src/trial.rs` | The try-on panel, a separate window using the same web page |
| Other `src/*.vue` | Search, console, color strip, small screens |
| `src-tauri/src/shelf.rs` | The layer on top of `core`; does not depend on Tauri, so it can be tested directly |
| `src-tauri/src/albums.rs` | Albums and the resident rotation, likewise |
| `src-tauri/src/tidy.rs` | The Tidy page's queries, trashing and finding files again, likewise |
| `src-tauri/src/film.rs` | Plays videos behind the desktop icons, macOS only |
| `src-tauri/src/prefs.rs` | Settings window, folders, start at login |
| `src-tauri/src/summon.rs` | The global shortcut that opens Seren |
| `src-tauri/src/clip.rs` | Copying a picture to the clipboard |
| `src-tauri/icons/` | Icons. `Seren.icon` is the layered macOS icon, compiled automatically when bundling; it needs Xcode 26, and without it only `icon.icns` is used. Don't regenerate with `tauri icon`: macOS would put the small icons in a gray box. The menu bar uses `menubar.png`, the Windows system tray uses `icon.ico` |
| `src-tauri/src/probe.rs`, `probe/` | For the automated checks; not compiled into release builds. The desktop, trash, clipboard and start at login are all fake |

## Checks

```bash
pnpm test
```

```bash
pnpm lint
```

```bash
pnpm format
```

`pnpm lint` is oxlint and `pnpm format` is oxfmt; the rules and reasons are in `.oxlintrc.json` and `.oxfmtrc.json`. They cover the TypeScript, JavaScript and Vue in `app/`; CSS, HTML and JSON are only formatted, not linted. TypeScript stays on 6 for now: `vue-tsc` 3.4.5 breaks outright with 7 (tried 2026-12-30).

```bash
cd src-tauri && cargo test
```

```bash
./check-windows.sh
```

On every push to `main` and every PR, GitHub Actions runs (`.github/workflows/ci.yml`) `lint`, `format:check`, `build` and `test` here, plus `cargo test` for `core/` and `src-tauri/` on macOS and Windows. `check.sh` and tests marked ignored are not included.

To try the app from any branch, run "Package" (`.github/workflows/package.yml`) from the Actions page and download `seren-macOS` or `seren-Windows` from that run. The run also installs each one and checks that the window opens; the screenshots are in `opened-macOS` and `opened-Windows`.

`check-windows.sh` only checks that the Windows code compiles. `check.sh` opens real windows, walks through each operation and takes screenshots, using a fake desktop, a fake trash and a temporary library; usage is at the top of the file. Before running it, be sure to rebuild as it says: `cargo test` and the like replace the executable with the normal build, which uses the real desktop, trash and start at login.

## Releasing

On `main`, up to date and with the tests passed:

```bash
pnpm release
```

It asks for the next version, writes it to `package.json`, commits `chore: release vX.Y.Z`, tags it and pushes both. Nothing else needs the number. The tag starts "Release" (`.github/workflows/release.yml`), which runs the tests, builds the installers for macOS and Windows, opens each app once, signs the updates and then **publishes the release right away**. The notes come from the `feat`, `fix` and `perf` commits that touch `app/` or `core/`.

If it fails, nothing is published but the tag is already there. Run it again from the Actions page if it was bad luck, otherwise fix it and release the next number.

### The key for updates

An installed Seren reads `latest.json` from the newest release, downloads the file it names and installs it only if it was signed with our key. This has nothing to do with the paid certificates of Apple and Microsoft. The public half of the key is `plugins.updater.pubkey` in `src-tauri/tauri.conf.json`. The private half is only in the repository's secrets and in a backup of the owner:

```bash
pnpm tauri signer generate -w ~/.tauri/seren.key
```

```bash
gh secret set TAURI_SIGNING_PRIVATE_KEY --repo benny123tw/seren < ~/.tauri/seren.key
```

```bash
gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD --repo benny123tw/seren
```

**Keep a copy of the key and its password outside this computer.** If either is lost, no installed Seren can be updated any more, and everyone has to install the next release by hand. The same happens if the key is changed: an installed Seren only trusts the one it came with.

`latest.mjs` writes `latest.json`. It stops the release if a file is missing or a signature does not match, because GitHub cannot say so later: every installed Seren would only refuse the update.

## Installing a release

The installers are not signed with a paid certificate, so both systems may stop the first launch.

- macOS 26 or later on Apple silicon: open the `.dmg` and drag Seren to Applications. If macOS blocks it, go to System Settings, Privacy & Security, and press Open Anyway.
- Windows: run the `.exe`. If Windows says it protected your PC, press More info, then Run anyway. Windows 11 with Smart App Control on can refuse it, with no way to allow a single app.

## Watch out when changing the photo wall

- On macOS the wall must not have a `wheel` listener that can block scrolling (one not marked passive). Tried with simulated gestures on 2026-12-29: with one added, it would not scroll at all. Changing `scrollTop` from code does not reveal this; use the gestures in `check.sh`.
- Don't remove `isolation: isolate` from `.wall`. It still scrolls without it, but WebKit then wraps each picture in its own clip, adding layers.

## Watch out when changing the popover

On macOS, a normal window that receives keyboard input activates the whole app, so the popover is switched to the system's `NSPanel` after it is built (`float` in `tray.rs`). Two other approaches were tried: subclassing the window's original class, which makes AppKit abort as soon as it gives the window the keyboard; and not switching classes, where the popover gets no keyboard input, so neither Esc nor switching apps closes it. `_setPreventsActivation:` is a method Apple does not document. Without it everything looks right, but clicking the popover with the mouse brings up the main window. The `prefs` part of `check.sh` checks this flag.

## Watch out when changing updates

Seren looks for a new version ten seconds after it opens and then once a day, unless that is switched off. It never installs one without a click. `tauri-plugin-updater` does the download, the signature and the replacing.

- On Windows the installer ends the app without `RunEvent::Exit`, so whatever has to happen before quitting also belongs in `on_before_exit` in `update.rs`. Windows may refuse the installer, and then the app goes on, so nothing there may be final.
- macOS opens the app from a read-only place when it is still on the disk image, and sometimes from a hidden copy even when it is in Applications. Nothing can be replaced there, so Seren says so instead of failing after the download. Having Finder move the app out and back from a script did not stop the hidden copy (2027-01-02, macOS 26), so in that case Seren points to the download instead.
- After an update the system opens the app again, without the environment of the old one. A bundle built with the `probe` feature therefore reads a file next to it and does not start without a fake desktop.

`check.sh PICTURES update` updates 0.0.1 to 0.0.2 on macOS, with a server on this Mac and a key made on the spot. It also tries a changed file, an old file announced as new, no connection, a disk image, and an update in the middle of a try-on.

## Watch out when changing how videos play

The wallpaper is always the video's first frame, and the video plays in a window of its own on top of it (`film.rs`). So every failure leaves a picture, and hanging, undo and try-on need to know nothing about videos. The film thread asks `Engine::up` what is on the screens and opens, moves or closes windows until they match.

- The window reaches under the menu bar, and the menu bar lets it through, so the system never counts it as covered. A second, clear window over the part that other windows can cover answers that instead. It leaves out 40 points on every side: maximized windows have round corners, and in the trial on the real desktop on 2027-01-01 the video went on playing under them. 24 points were not enough, 32 were.
- The window appears only once its first frame is ready, and the video before it stays until then. Otherwise black or an older frame would show in between.
- The system says nothing when another app changes the wallpaper, so this is checked every two seconds while there is a video, and has to be true twice before the video goes away.
- The main thread must not wait for the engine, so the film thread works out the changes and hands them over.
- With a fake desktop the windows are far outside every real screen. Keep it that way, or the checks would cover the desktop of whoever runs them.

Measured on 2027-01-01 in such a window, in percent of one processor core, three rounds each: a 4K HEVC video at 60 frames a second takes 5% in Seren and 5 to 6% in the system's decoder, a 1080p H.264 one at 30 takes 2% and 2%, and a paused one under 0.5% in each. On a real 1920x1080 screen, one of macOS's own 4K aerials at 240 frames a second took 5 to 14% in Seren and 6 to 16% in the decoder, in three measurements of 6 seconds. What the system needs to draw it could not be told apart from what else was going on.

## Not done yet

Videos do not play on Windows, and cannot be added there either.

With "Reapply the picture when switching Spaces (切換空間時補上同一張)" off, a video shows for about a second on a Space that has another wallpaper.

If Seren is turned off under Login Items in System Settings, the macOS settings window can't tell and still shows it as on.

"Apply to all Spaces (套用到所有空間)" is on by default: when you switch Spaces, the picture Seren hung is put back. So if you change the wallpaper yourself in System Settings while Seren is open, it is changed back after you switch Spaces; if you don't want that, turn off "Reapply the picture when switching Spaces (切換空間時補上同一張)" in settings. Changes made while Seren is closed are not, unless on macOS you happen to change back to the picture from before Seren hung one.

## Not tried yet

- Windows: `cargo test` passes on GitHub Actions, with a fake desktop and trash. The app has been used on one real PC, on 2027-01-01. The only problem was that the browser's own shortcuts worked in it. They were turned off after that, which has not been checked on a PC.
- Updating a real release, on either system. On macOS an app without a paid certificate has replaced itself in `check.sh`; on Windows only the installer has been run with the arguments of an update, on GitHub Actions.
- What Seren says when macOS runs a hidden copy of it. Only tested with a made-up path, because programs may not make such a copy themselves.
- After an update macOS may ask again for access to folders, because without a paid certificate every version looks like a new app to it.
- Retina displays, and libraries larger than 1,207 pictures.
- Try-on has been run only once on the real desktop (one screen, one picture, Esc to restore), and the wallpaper and system settings returned to how they were. Changing repeatedly, keeping, undo, restoring when the panel closes or the app quits, and hanging directly from the wall have only been tested with the fake desktop.
- Videos have played on the real desktop only twice, both on 2027-01-01. The first time was for 90 seconds (one 1920x1080 screen, two of macOS's own 4K aerials). Hanging, changing and undo, a test window covering the desktop, Seren in full screen and another program changing the wallpaper worked, and the wallpaper and system settings returned to how they were. The edge was left out of the covered check after that. In the second trial, of about 20 seconds, the video stayed paused under real maximized windows. Clicking icons over a video, waking from sleep, battery, several screens, a Retina display and HDR recordings have not been tried. In all other tests the videos play in windows outside the screens, where being covered, battery and Reduce motion are switches.
- Rotation has been tried only once on the real desktop (one screen, a built-in system picture): hanging an album, moving to the next picture when due, undo; the wallpaper and system settings returned to how they were. "When due" was done by moving the last change time two hours earlier, not by actually waiting. Changing after wake, restoring on Space switch and changing while the window is hidden have not been tried on the real desktop.
- Same on all, spanning one picture, the screen gap and the desktop following the crop drag have only been tested with the fake desktop. The span crop was computed on 2026-12-29 from two real screens (built-in Retina and a 27-inch external): both had the same scale, a 16 mm gap and no height difference; but the two screens are too far apart to tell by eye whether the seam lines up. Actually setting it as wallpaper has not been tried.
- Trashing, from the library and the Tidy page: files were only moved to a fake trash. A disconnected drive was simulated by renaming the folder, and the window for choosing a new location is fake too.
- Menu bar icon: tested by sending simulated mouse events to the icon, and confirmed that the system records "clicking the popover does not activate the app". With another app in front and in full screen, measured with a separately written small app: focus is not stolen, and switching apps closes the popover. Clicking elsewhere with a real mouse, and menu bars on several screens, have not been tried.
- The global shortcut: tested by sending the app the event that macOS sends for these keys. Really pressing them, and Windows, have not been tried.
- Copying a picture: a test puts one on the real clipboard and reads it back, but only on GitHub Actions, so that it never replaces what you last copied. Pasting into another app has not been tried.
- The Windows system tray, and opening Seren again after closing the window, are only type-checked.
- Start at login: only confirmed that the written file has the right format and that launching with the same argument pops up no window. Not yet tried by actually logging out and in.
- Really dragging files from Finder into an album: tested with a simulated drop.
- With two or more real screens, whether the try-on panel appears on the right one, and whether it stays in place on Show Desktop.

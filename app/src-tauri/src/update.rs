//! Finds a newer Seren on GitHub, and puts it in place once asked to. Windows only hear how it stands, as a [`Look`].

use crate::{House, Reply, shelf::{Fail, hold}};
use serde::Serialize;
use std::{
    sync::{Mutex, MutexGuard},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Error, Update, UpdaterBuilder, UpdaterExt};

const RELEASES: &str = "https://github.com/benny123tw/seren/releases";
const SECOND: Duration = Duration::from_secs(1);
const HOUR: Duration = Duration::from_secs(60 * 60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    #[default]
    Rest,
    Checking,
    /// How much has come, in percent
    Getting(u8),
    Installing,
}

/// Why this copy of the app cannot be replaced
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
enum Stuck {
    /// Not in the Applications folder yet
    Outside,
    /// A read-only copy that macOS made of the installed app
    Copy,
}

#[derive(Default)]
struct Now {
    step: Step,
    found: Option<Update>,
    checked: Option<SystemTime>,
    trouble: Option<Fail>,
}

#[derive(Default)]
pub struct Updates(Mutex<Now>);

#[derive(Clone, Debug, Serialize)]
pub struct Look {
    version: String,
    found: Option<String>,
    /// Milliseconds since 1970
    checked: Option<u64>,
    step: Step,
    trouble: Option<Fail>,
    stuck: Option<Stuck>,
}

/// A dev build is not installed anywhere, and the checks bring their own releases.
fn able() -> bool {
    #[cfg(all(feature = "probe", target_os = "macos"))]
    if crate::probe::faked() {
        return crate::probe::feed().is_some();
    }
    !tauri::is_dev()
}

fn source(app: &AppHandle) -> Result<UpdaterBuilder, Error> {
    let me = app.clone();
    let b = app
        .updater_builder()
        // A connection that says nothing for this long is dead
        .configure_client(|c| c.connect_timeout(30 * SECOND).read_timeout(30 * SECOND))
        // On Windows the installer ends the app without an exit event. It may also be refused, and then the app goes on
        .on_before_exit(move || {
            if let Ok(h) = &*me.state::<House>() {
                h.shelf.leave();
            }
            icon(&me, false);
        });
    #[cfg(all(feature = "probe", target_os = "macos"))]
    if let Some((url, key)) = crate::probe::feed() {
        return b.pubkey(key).endpoints(vec![url]);
    }
    Ok(b)
}

fn icon(app: &AppHandle, on: bool) {
    let _ = app.tray_by_id(crate::tray::ICON).map(|t| t.set_visible(on));
}

fn now(app: &AppHandle) -> MutexGuard<'_, Now> {
    hold(&app.state::<Updates>().inner().0)
}

fn look(app: &AppHandle) -> Look {
    let n = now(app);
    Look {
        version: app.package_info().version.to_string(),
        found: n.found.as_ref().map(|u| u.version.clone()),
        checked: n.checked.and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64),
        step: n.step,
        trouble: n.trouble.clone(),
        stuck: stuck(),
    }
}

/// Whether there is something the popover can offer to install.
pub fn offered(app: &AppHandle) -> bool {
    now(app).found.is_some() && stuck().is_none()
}

fn change(app: &AppHandle, f: impl FnOnce(&mut Now)) {
    f(&mut now(app));
    let _ = app.emit("update", look(app));
}

/// One thing at a time. False: something else is going on.
fn claim(app: &AppHandle, step: Step) -> bool {
    let mut mine = false;
    change(app, |n| {
        mine = n.step == Step::Rest;
        if mine {
            (n.step, n.trouble) = (step, None);
        }
    });
    mine
}

async fn check(app: &AppHandle, asked: bool) {
    if !able() || !claim(app, Step::Checking) {
        return;
    }
    let found = async { source(app)?.build()?.check().await }.await;
    change(app, |n| {
        n.step = Step::Rest;
        match found {
            Ok(u) => (n.found, n.checked) = (u, Some(SystemTime::now())),
            Err(e) if asked => n.trouble = Some(e.into()),
            // Being offline is normal, and the next try is in an hour
            Err(_) => {}
        }
    });
}

async fn install(app: &AppHandle) {
    let Some(u) = now(app).found.clone() else { return };
    if stuck().is_some() || !claim(app, Step::Getting(0)) {
        return;
    }
    let (mut got, mut said) = (0, 0);
    let done = async {
        let bytes = u
            .download(
                |n, all| {
                    got += n as u64;
                    let p = all.map_or(0, |all| (got * 100 / all.max(1)).min(100) as u8);
                    if p != said {
                        said = p;
                        change(app, |n| n.step = Step::Getting(p));
                    }
                },
                || {},
            )
            .await?;
        change(app, |n| n.step = Step::Installing);
        u.install(bytes)
    }
    .await;
    match done {
        // On Windows this is never reached: the installer opens the app again
        Ok(()) => app.request_restart(),
        Err(e) => {
            icon(app, true);
            change(app, |n| (n.step, n.trouble) = (Step::Rest, Some(e.into())));
        }
    }
}

impl From<Error> for Fail {
    fn from(e: Error) -> Self {
        let (code, message) = match &e {
            Error::Reqwest(_) | Error::Network(_) | Error::ReleaseNotFound => ("offline", "連不上 GitHub，等一下再試".into()),
            Error::Minisign(_) | Error::Base64(_) | Error::SignatureUtf8(_) | Error::MissingSignedVersion | Error::SignedVersionMismatch { .. } => {
                ("signature", "下載的檔案簽名不對，沒有安裝".into())
            }
            _ => ("update", format!("沒有更新成功，{e}")),
        };
        Fail { code, message }
    }
}

/// macOS runs the app where nothing can be written when it is opened from a disk image, and sometimes a hidden copy of a
/// downloaded one, even from the Applications folder. Updating would fail at the last step.
#[cfg(target_os = "macos")]
fn stuck() -> Option<Stuck> {
    use std::{ffi::CString, mem::MaybeUninit, os::unix::ffi::OsStrExt, path::Path};
    let exe = std::env::current_exe().ok()?;
    let path = CString::new(exe.as_os_str().as_bytes()).ok()?;
    let mut fs = MaybeUninit::<libc::statfs>::uninit();
    let fs = unsafe { (libc::statfs(path.as_ptr(), fs.as_mut_ptr()) == 0).then(|| fs.assume_init()) }?;
    let sealed = fs.f_flags & libc::MNT_RDONLY as u32 != 0;
    sealed.then(|| why(&exe, Path::new("/Applications/Seren.app").exists()))
}
#[cfg(not(target_os = "macos"))]
fn stuck() -> Option<Stuck> {
    None
}

/// Moving it to the Applications folder helps, unless it is there already.
#[cfg(any(target_os = "macos", test))]
fn why(exe: &std::path::Path, there: bool) -> Stuck {
    if there && exe.components().any(|c| c.as_os_str() == "AppTranslocation") { Stuck::Copy } else { Stuck::Outside }
}

fn due(checked: Option<SystemTime>, now: SystemTime) -> bool {
    // A clock that was set back must not stop the checks
    checked.is_none_or(|t| now.duration_since(t).map_or(true, |d| d >= DAY))
}

/// The app stays open for days, so checking when it opens is not enough.
pub fn start(app: &AppHandle) {
    app.manage(Updates::default());
    let app = app.clone();
    std::thread::spawn(move || {
        let mut nap = 10 * SECOND;
        loop {
            std::thread::sleep(nap);
            nap = HOUR;
            // A library that does not open may be just what the new version mends
            let on = app.state::<House>().as_ref().ok().and_then(|h| h.shelf.settings().ok()).is_none_or(|s| s.check_updates);
            if on && due(now(&app).checked, SystemTime::now()) {
                tauri::async_runtime::block_on(check(&app, false));
            }
        }
    });
}

#[tauri::command(async)]
pub fn update_look(app: AppHandle) -> Option<Look> {
    able().then(|| look(&app))
}

#[tauri::command]
pub async fn update_check(app: AppHandle) {
    check(&app, true).await;
}

#[tauri::command]
pub async fn update_install(app: AppHandle) {
    install(&app).await;
}

#[tauri::command(async)]
pub fn update_notes(app: AppHandle) -> Reply<()> {
    let Some(v) = now(&app).found.as_ref().map(|u| u.version.clone()) else { return Ok(()) };
    tauri_plugin_opener::open_url(format!("{RELEASES}/tag/v{v}"), None::<&str>).map_err(|e| Fail { code: "io", message: e.to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_checks_once_a_day_and_survives_a_clock_set_back() {
        let t = UNIX_EPOCH + 100 * DAY;
        assert!(due(None, t));
        assert!(!due(Some(t), t + 23 * HOUR));
        assert!(due(Some(t), t + DAY));
        assert!(due(Some(t), t - HOUR));
    }

    #[test]
    fn a_read_only_copy_of_the_installed_app_is_told_apart() {
        let copy = std::path::Path::new("/private/var/folders/zz/T/AppTranslocation/1F2E/d/Seren.app/Contents/MacOS/Seren");
        assert_eq!(why(copy, true), Stuck::Copy);
        assert_eq!(why(copy, false), Stuck::Outside, "opened from the downloads folder");
        assert_eq!(why("/Volumes/Seren/Seren.app/Contents/MacOS/Seren".as_ref(), true), Stuck::Outside);
    }

    #[test]
    fn a_wrong_signature_does_not_look_like_a_lost_connection() {
        let of = |e: Error| Fail::from(e).code;
        assert_eq!(of(Error::MissingSignedVersion), "signature");
        assert_eq!(of(Error::SignedVersionMismatch { signed: "0.1.0".into(), announced: "9.0.0".into() }), "signature");
        assert_eq!(of(Error::Network("404".into())), "offline");
        assert_eq!(of(Error::ReleaseNotFound), "offline");
    }
}

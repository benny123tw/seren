#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use seren_core::{
    display::Focus,
    events::{Event, Events, on_battery},
    login::QUIET,
    resident::Note,
    search::{Filter, Sort},
    store::Settings,
    watch::Watch,
};
use albums::{Album, Goal, Plan};
use serde::Serialize;
use shelf::{Can, Change, Desk, Detail, Fail, Fit, Found, Guess, Job, Place, Screen, Shelf, Tile};
use tidy::{Pile, Tidy, Tossed, What};
use std::{
    cell::RefCell,
    path::PathBuf,
    sync::{Arc, mpsc::{Receiver, Sender, channel}},
};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewWindow, WebviewWindowBuilder, WindowEvent, http, webview::PageLoadEvent};
#[cfg(target_os = "macos")]
use tauri::ActivationPolicy;

mod albums;
mod clip;
#[cfg(target_os = "macos")]
mod film;
#[cfg(target_os = "macos")]
mod menu;
mod prefs;
#[cfg(all(feature = "probe", target_os = "macos"))]
mod probe;
mod shelf;
mod summon;
mod tidy;
mod tray;
mod trial;
mod update;

struct Home {
    shelf: Arc<Shelf>,
    jobs: Sender<Job>,
    watch: Watch,
    notes: Notes,
}

/// What happens outside goes to everyone who acts on it: rotation, and the videos on macOS.
#[derive(Clone)]
struct Notes(Vec<Sender<Note>>);

impl Notes {
    fn send(&self, n: Note) {
        self.0.iter().for_each(|s| _ = s.send(n));
    }
}

impl Home {
    fn changed(&self) {
        self.notes.send(Note::Changed);
    }
    fn rescan(&self) -> Reply<()> {
        self.watch.set(self.shelf.folders()?.into_iter().map(|f| f.path).collect());
        let _ = self.jobs.send(Job::default());
        Ok(())
    }
}

type House = Result<Home, Fail>;
type Reply<T> = Result<T, Fail>;

fn at<'a>(h: &'a State<House>) -> Reply<&'a Home> {
    h.as_ref().map_err(Clone::clone)
}

/// With more than one window, a change made in one means the others have to reload.
fn tell(w: &WebviewWindow) {
    if w.webview_windows().len() > 1 {
        let _ = w.emit("shelf", w.label());
    }
}

#[derive(Serialize)]
struct Open {
    tiles: Vec<Tile>,
    folders: Vec<Place>,
}

// All marked async so they run on other threads. The main thread stays free for the system; see `Shelf::engine`.

#[tauri::command(async)]
fn open(h: State<House>) -> Reply<Open> {
    let s = &at(&h)?.shelf;
    Ok(Open { tiles: s.tiles(), folders: s.places()? })
}

#[tauri::command(async)]
fn find(h: State<House>, filter: Filter, sort: Sort) -> Reply<Found> {
    Ok(at(&h)?.shelf.find(&filter, sort))
}

#[tauri::command(async)]
fn screens(h: State<House>) -> Reply<Vec<Screen>> {
    Ok(at(&h)?.shelf.screens()?)
}

#[tauri::command(async)]
fn fits(h: State<House>, image: i64) -> Reply<Vec<Fit>> {
    Ok(at(&h)?.shelf.fits(image)?)
}

#[tauri::command(async)]
fn hang(w: WebviewWindow, h: State<House>, display: String, image: i64) -> Reply<bool> {
    let h = at(&h)?;
    let changed = h.shelf.hang(&display, image)?;
    h.changed();
    tell(&w);
    Ok(changed)
}

#[tauri::command(async)]
fn hang_all(w: WebviewWindow, h: State<House>, image: i64, span: Option<Focus>) -> Reply<bool> {
    let h = at(&h)?;
    let done = h.shelf.hang_all(image, span);
    h.changed();
    tell(&w);
    Ok(done?)
}

#[tauri::command(async)]
fn next(w: WebviewWindow, h: State<House>, display: String) -> Reply<()> {
    let h = at(&h)?;
    h.shelf.next(&display)?;
    h.changed();
    tell(&w);
    Ok(())
}

#[tauri::command(async)]
fn settings(h: State<House>) -> Reply<Settings> {
    Ok(at(&h)?.shelf.settings()?)
}

#[tauri::command(async)]
fn configure(w: WebviewWindow, h: State<House>, settings: Change) -> Reply<()> {
    let h = at(&h)?;
    let done = h.shelf.configure(settings);
    h.changed();
    tell(&w);
    Ok(done?)
}

#[tauri::command(async)]
fn undo(w: WebviewWindow, h: State<House>) -> Reply<bool> {
    let h = at(&h)?;
    let was = h.shelf.folders()?;
    let done = h.shelf.undo();
    h.changed();
    if h.shelf.folders()? != was {
        h.rescan()?;
    }
    tell(&w);
    Ok(done?)
}

#[tauri::command(async)]
fn tidy(h: State<House>) -> Reply<Tidy> {
    Ok(at(&h)?.shelf.tidy()?)
}

#[tauri::command(async)]
fn keep_both(w: WebviewWindow, h: State<House>, images: Vec<i64>) -> Reply<()> {
    at(&h)?.shelf.keep_both(&images)?;
    tell(&w);
    Ok(())
}

#[tauri::command(async)]
fn toss(w: WebviewWindow, h: State<House>, piles: Vec<Pile>) -> Reply<Tossed> {
    let h = at(&h)?;
    let done = h.shelf.toss(&piles);
    h.changed();
    tell(&w);
    Ok(done?)
}

#[tauri::command(async)]
fn relink(w: WebviewWindow, h: State<House>, what: What, to: PathBuf) -> Reply<usize> {
    let h = at(&h)?;
    let n = h.shelf.relink(what, &to)?;
    h.rescan()?;
    tell(&w);
    Ok(n)
}

#[tauri::command(async)]
fn forget(w: WebviewWindow, h: State<House>, what: What) -> Reply<usize> {
    let h = at(&h)?;
    let n = h.shelf.forget(what)?;
    h.rescan()?;
    tell(&w);
    Ok(n)
}

#[tauri::command(async)]
fn album_all(h: State<House>) -> Reply<Vec<Album>> {
    Ok(at(&h)?.shelf.albums()?)
}

#[tauri::command(async)]
fn album_new(w: WebviewWindow, h: State<House>, images: Vec<i64>, display: Option<String>) -> Reply<i64> {
    let h = at(&h)?;
    let id = h.shelf.new_album(&images, display.as_deref())?;
    h.changed();
    tell(&w);
    Ok(id)
}

#[tauri::command(async)]
fn album_name(w: WebviewWindow, h: State<House>, album: i64, name: String) -> Reply<bool> {
    let settled = at(&h)?.shelf.name_album(album, &name)?;
    tell(&w);
    Ok(settled)
}

#[tauri::command(async)]
fn album_plan(w: WebviewWindow, h: State<House>, album: i64, plan: Plan) -> Reply<bool> {
    let h = at(&h)?;
    let settled = h.shelf.plan_album(album, plan)?;
    h.changed();
    tell(&w);
    Ok(settled)
}

#[tauri::command(async)]
fn album_add(w: WebviewWindow, h: State<House>, album: i64, images: Vec<i64>) -> Reply<usize> {
    let h = at(&h)?;
    let n = h.shelf.fill_album(album, &images)?;
    h.changed();
    tell(&w);
    Ok(n)
}

#[tauri::command(async)]
fn album_remove(w: WebviewWindow, h: State<House>, album: i64, images: Vec<i64>) -> Reply<()> {
    at(&h)?.shelf.thin_album(album, &images)?;
    tell(&w);
    Ok(())
}

#[tauri::command(async)]
fn album_order(w: WebviewWindow, h: State<House>, album: i64, order: Vec<i64>) -> Reply<()> {
    at(&h)?.shelf.order_album(album, &order)?;
    tell(&w);
    Ok(())
}

#[tauri::command(async)]
fn album_delete(w: WebviewWindow, h: State<House>, album: i64) -> Reply<()> {
    let h = at(&h)?;
    let done = h.shelf.drop_album(album);
    h.changed();
    tell(&w);
    Ok(done?)
}

#[tauri::command(async)]
fn album_spin(w: WebviewWindow, h: State<House>, album: i64, displays: Vec<String>) -> Reply<()> {
    let h = at(&h)?;
    let done = h.shelf.spin_album(album, &displays);
    h.changed();
    tell(&w);
    Ok(done?)
}

#[tauri::command(async)]
fn detail(h: State<House>, image: i64) -> Reply<Detail> {
    Ok(at(&h)?.shelf.detail(image)?)
}

#[tauri::command(async)]
fn focus(h: State<House>, image: i64, at: Focus) -> Reply<()> {
    let h = self::at(&h)?;
    h.shelf.focus(image, at)?;
    h.changed();
    Ok(())
}

#[tauri::command(async)]
fn reveal(h: State<House>, image: i64) -> Reply<()> {
    let path = at(&h)?.shelf.path(image)?;
    tauri_plugin_opener::reveal_item_in_dir(path).map_err(|e| Fail { code: "io", message: e.to_string() })
}

#[tauri::command(async)]
fn copy(h: State<House>, image: i64) -> Reply<()> {
    clip::put(at(&h)?.shelf.pixels(image)?)
}

#[tauri::command(async)]
fn guess(h: State<House>) -> Reply<Vec<Guess>> {
    Ok(at(&h)?.shelf.guess()?)
}

#[tauri::command(async)]
fn add(h: State<House>, paths: Vec<PathBuf>, goal: Option<Goal>) -> Reply<bool> {
    let h = at(&h)?;
    let Some(job) = h.shelf.add(&paths, goal)? else { return Ok(false) };
    h.watch.set(h.shelf.folders()?.into_iter().map(|f| f.path).collect());
    let _ = h.jobs.send(job);
    Ok(true)
}

#[tauri::command(async)]
fn pause(h: State<House>, on: bool) -> Reply<()> {
    at(&h)?.shelf.pause(on);
    Ok(())
}

fn desk() -> Desk {
    #[cfg(all(feature = "probe", target_os = "macos"))]
    if let Some(fake) = probe::desk() {
        return fake;
    }
    #[cfg(target_os = "macos")]
    return Box::new(seren_core::desktop::Mac);
    #[cfg(windows)]
    return Box::new(seren_core::desktop::Win);
}

fn bin() -> Can {
    #[cfg(all(feature = "probe", target_os = "macos"))]
    if let Some(fake) = probe::bin() {
        return fake;
    }
    Box::new(seren_core::trash::System)
}

fn house(app: &AppHandle) -> House {
    let dir = match std::env::var_os("SEREN_LIBRARY") {
        Some(d) => d.into(),
        None => app.path().app_data_dir().map_err(|e| Fail { code: "io", message: e.to_string() })?,
    };
    let shelf = Arc::new(Shelf::open(&dir, desk(), bin())?);
    let ((jobs, todo), (notes, heard), (films, seen)) = (channel(), channel(), channel());
    let (tell, me, again) = (app.clone(), shelf.clone(), jobs.clone());
    let turned = films.clone();
    std::thread::spawn(move || {
        let _ = me.recover();
        #[cfg(target_os = "macos")]
        {
            let (app, shelf) = (tell.clone(), me.clone());
            std::thread::spawn(move || film::run(&app, &shelf, seen));
        }
        #[cfg(windows)]
        drop(seen);
        let (app, shelf) = (tell.clone(), me.clone());
        std::thread::spawn(move || reside(&app, &shelf, heard, turned));
        let _ = again.send(me.first().unwrap_or_default());
        drop(again);
        me.work(todo, &|scan| _ = tell.emit("scan", scan));
    });
    let stir = jobs.clone();
    let watch = Watch::start(&dir, shelf.folders()?.into_iter().map(|f| f.path).collect(), move || _ = stir.send(Job::default()));
    Ok(Home { shelf, jobs, watch, notes: Notes(vec![notes, films]) })
}

fn reside(app: &AppHandle, shelf: &Shelf, heard: Receiver<Note>, films: Sender<Note>) {
    let said = RefCell::new(None::<String>);
    shelf.reside(on_battery(), heard, &|bad| {
        let _ = app.emit("desk", ());
        let _ = films.send(Note::Changed);
        let now = bad.as_ref().map(|b| b.message.clone());
        if said.replace(now.clone()) != now && bad.is_some() {
            let _ = app.emit("trouble", bad);
        }
    });
}

fn listen(app: &AppHandle) {
    let app = app.clone();
    let notes = app.state::<House>().as_ref().ok().map(|h| h.notes.clone());
    let on = move |e: Event| {
        if let Some(n) = &notes {
            n.send(Note::System(e));
        }
        if !matches!(e, Event::Battery(_)) {
            let _ = app.emit("desk", ());
        }
    };
    #[cfg(target_os = "macos")]
    let ears = Events::listen(objc2::MainThreadMarker::new().expect("setup runs on the main thread"), on);
    #[cfg(windows)]
    let ears = Events::listen(on);
    std::mem::forget(ears);
}

/// Closing the window only hides it; the app stays in the menu bar (system tray on Windows) so rotation goes on.
fn linger(w: &WebviewWindow) {
    let me = w.clone();
    w.on_window_event(move |e| {
        if let WindowEvent::CloseRequested { api, .. } = e {
            api.prevent_close();
            let w = me.clone();
            std::thread::spawn(move || trial::tuck(&w));
        }
    });
}

/// Opened at login, there is only the menu bar icon; the Dock icon comes with the main window. Not during a try-on: it would cover the desktop.
fn emerge(app: &AppHandle) -> tauri::Result<()> {
    if app.try_state::<trial::Trial>().is_some_and(|t| t.on()) {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    app.set_activation_policy(ActivationPolicy::Regular)?;
    let Some(w) = app.get_webview_window("main") else { return Ok(()) };
    w.unminimize().and_then(|_| w.show()).and_then(|_| w.set_focus())
}

fn main() {
    #[cfg(all(feature = "probe", target_os = "macos"))]
    probe::dress();
    let quiet = std::env::args().any(|a| a == QUIET);
    let app = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let app = app.activate_ignoring_other_apps(!quiet);
    #[cfg(windows)]
    let app = app.plugin(tauri_plugin_single_instance::init(|app, args, _| {
        if !args.iter().any(|a| a == QUIET) {
            let _ = emerge(app);
        }
    }));
    let app = app
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .register_asynchronous_uri_scheme_protocol("thumb", |ctx, req, reply| {
            let app = ctx.app_handle().clone();
            tauri::async_runtime::spawn_blocking(move || {
                let body = app.state::<House>().as_ref().ok().and_then(|h| h.shelf.thumb(req.uri().path()));
                let r = http::Response::builder();
                reply.respond(match body {
                    Some(b) => r.header("Content-Type", "image/jpeg").header("Cache-Control", "max-age=31536000, immutable").body(b),
                    None => r.status(404).body(vec![]),
                }
                .expect("the headers are all fixed"));
            });
        })
        .setup(move |app| {
            let app = app.handle();
            app.manage(house(app));
            app.manage(trial::Trial::default());
            update::start(app);
            listen(app);
            #[cfg(target_os = "macos")]
            menu::set(app)?;
            tray::set(app)?;
            summon::set(app)?;
            let window = WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?
                .focused(!quiet)
                // Or Ctrl+P prints the page and F5 reloads it on Windows. The app's own keys still reach the page
                .browser_accelerator_keys(false)
                .on_page_load(move |w, p| {
                    if p.event() == PageLoadEvent::Finished && !quiet {
                        let _ = w.show();
                    }
                });
            #[cfg(all(feature = "probe", target_os = "macos"))]
            let window = probe::script(window);
            linger(&window.build()?);
            Ok(())
        });
    #[cfg(not(all(feature = "probe", target_os = "macos")))]
    let app = app.invoke_handler(tauri::generate_handler![
        open, find, screens, fits, hang, hang_all, next, settings, configure, undo, detail, focus, reveal, copy, guess, add, pause,
        album_all, album_new, album_name, album_plan, album_add, album_remove, album_order, album_delete, album_spin,
        tidy, keep_both, toss, relink, forget,
        prefs::folders, prefs::narrow, prefs::login_on, prefs::login_set, prefs::prefs,
        update::update_look, update::update_check, update::update_install, update::update_notes,
        tray::tray_ready, tray::glance, tray::halt, tray::ban, tray::unban, tray::see, tray::leave, summon::summons,
        trial::try_start, trial::try_info, trial::try_ready, trial::try_show, trial::try_end
    ]);
    #[cfg(all(feature = "probe", target_os = "macos"))]
    let app = app.invoke_handler(tauri::generate_handler![
        open, find, screens, fits, hang, hang_all, next, settings, configure, undo, detail, focus, reveal, copy, guess, add, pause,
        album_all, album_new, album_name, album_plan, album_add, album_remove, album_order, album_delete, album_spin,
        tidy, keep_both, toss, relink, forget,
        prefs::folders, prefs::narrow, prefs::login_on, prefs::login_set, prefs::prefs,
        update::update_look, update::update_check, update::update_install, update::update_notes,
        tray::tray_ready, tray::glance, tray::halt, tray::ban, tray::unban, tray::see, tray::leave, summon::summons,
        trial::try_start, trial::try_info, trial::try_ready, trial::try_show, trial::try_end,
        probe::snapshot, probe::fling, probe::track, probe::say, probe::quit, probe::full, probe::terminate, probe::reopen, probe::size, probe::press, probe::windows, probe::poke, probe::stance, probe::chord, probe::arm, probe::strike,
        probe::reels, probe::reel_shot, probe::cover, probe::calm, probe::power, probe::outside
    ]);
    #[cfg_attr(not(target_os = "macos"), expect(unused_mut))]
    let mut app = app.build(tauri::generate_context!()).expect("failed to start");
    #[cfg(target_os = "macos")]
    if quiet {
        app.set_activation_policy(ActivationPolicy::Accessory);
    }
    app.run(|app, e| {
        #[cfg(target_os = "macos")]
        if let RunEvent::Reopen { .. } = e {
            let _ = emerge(app);
        }
        if let RunEvent::Exit = e
            && let Ok(h) = &*app.state::<House>()
        {
            h.shelf.leave();
        }
    });
}

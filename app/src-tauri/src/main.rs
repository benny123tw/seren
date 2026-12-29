//! Seren 的桌面 app。這裡只有接線，圖庫的事在 `shelf`，規則在 `seren-core`。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use seren_core::{
    display::Focus,
    events::{Event, Events, on_battery},
    resident::Note,
    rotate::Schedule,
    search::{Filter, Sort},
    store::Folder,
    watch::Watch,
};
use albums::{Album, Goal};
use serde::Serialize;
use shelf::{Desk, Detail, Fail, Fit, Found, Guess, Job, Screen, Shelf, Tile};
use std::{
    cell::RefCell,
    path::PathBuf,
    sync::{Arc, mpsc::{Receiver, Sender, channel}},
};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewWindowBuilder, http, webview::PageLoadEvent};
#[cfg(target_os = "macos")]
use tauri::{WebviewWindow, WindowEvent};

mod albums;
#[cfg(target_os = "macos")]
mod menu;
#[cfg(all(feature = "probe", target_os = "macos"))]
mod probe;
mod shelf;
mod trial;

struct Home {
    shelf: Arc<Shelf>,
    jobs: Sender<Job>,
    watch: Watch,
    /// 給常駐的輪播。
    notes: Sender<Note>,
}

impl Home {
    /// 掛了別的、改了排程，輪播要重算下次什麼時候換。
    fn changed(&self) {
        let _ = self.notes.send(Note::Changed);
    }
}

/// 圖庫打不開時，視窗還是要開起來說明原因。
type House = Result<Home, Fail>;
type Reply<T> = Result<T, Fail>;

fn at<'a>(h: &'a State<House>) -> Reply<&'a Home> {
    h.as_ref().map_err(Clone::clone)
}

#[derive(Serialize)]
struct Open {
    tiles: Vec<Tile>,
    folders: Vec<Folder>,
}

// 全部標成 async，在別的執行緒跑。主執行緒要留給系統，見 `Shelf::engine`。

#[tauri::command(async)]
fn open(h: State<House>) -> Reply<Open> {
    let s = &at(&h)?.shelf;
    Ok(Open { tiles: s.tiles(), folders: s.folders()? })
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
fn hang(h: State<House>, display: String, image: i64) -> Reply<()> {
    let h = at(&h)?;
    h.shelf.hang(&display, image)?;
    h.changed();
    Ok(())
}

#[tauri::command(async)]
fn undo(h: State<House>) -> Reply<bool> {
    let h = at(&h)?;
    let done = h.shelf.undo();
    h.changed();
    Ok(done?)
}

#[tauri::command(async)]
fn album_all(h: State<House>) -> Reply<Vec<Album>> {
    Ok(at(&h)?.shelf.albums()?)
}

/// 開一個新合輯。給了螢幕就馬上在那裡輪播。
#[tauri::command(async)]
fn album_new(h: State<House>, images: Vec<i64>, display: Option<String>) -> Reply<i64> {
    let h = at(&h)?;
    let id = h.shelf.new_album(&images, display.as_deref())?;
    h.changed();
    Ok(id)
}

#[tauri::command(async)]
fn album_name(h: State<House>, album: i64, name: String) -> Reply<()> {
    Ok(at(&h)?.shelf.name_album(album, &name)?)
}

#[tauri::command(async)]
fn album_plan(h: State<House>, album: i64, plan: Schedule) -> Reply<()> {
    let h = at(&h)?;
    h.shelf.plan_album(album, plan)?;
    h.changed();
    Ok(())
}

#[tauri::command(async)]
fn album_add(h: State<House>, album: i64, images: Vec<i64>) -> Reply<usize> {
    let h = at(&h)?;
    let n = h.shelf.fill_album(album, &images)?;
    h.changed(); // 本來是空的話，現在有圖可以換了
    Ok(n)
}

#[tauri::command(async)]
fn album_remove(h: State<House>, album: i64, images: Vec<i64>) -> Reply<()> {
    Ok(at(&h)?.shelf.thin_album(album, &images)?)
}

#[tauri::command(async)]
fn album_order(h: State<House>, album: i64, order: Vec<i64>) -> Reply<()> {
    Ok(at(&h)?.shelf.order_album(album, &order)?)
}

#[tauri::command(async)]
fn album_delete(h: State<House>, album: i64) -> Reply<()> {
    let h = at(&h)?;
    let done = h.shelf.drop_album(album);
    h.changed();
    Ok(done?)
}

/// 就掛在這些螢幕上，一個都沒有就是先不掛。
#[tauri::command(async)]
fn album_spin(h: State<House>, album: i64, displays: Vec<String>) -> Reply<()> {
    let h = at(&h)?;
    let done = h.shelf.spin_album(album, &displays);
    h.changed();
    Ok(done?)
}

#[tauri::command(async)]
fn detail(h: State<House>, image: i64) -> Reply<Detail> {
    Ok(at(&h)?.shelf.detail(image)?)
}

#[tauri::command(async)]
fn focus(h: State<House>, image: i64, at: Focus) -> Reply<()> {
    Ok(self::at(&h)?.shelf.focus(image, at)?)
}

/// 在 Finder 或檔案總管裡指出這個檔案。
#[tauri::command(async)]
fn reveal(h: State<House>, image: i64) -> Reply<()> {
    let path = at(&h)?.shelf.path(image)?;
    tauri_plugin_opener::reveal_item_in_dir(path).map_err(|e| Fail { code: "io", message: e.to_string() })
}

#[tauri::command(async)]
fn guess(h: State<House>) -> Reply<Vec<Guess>> {
    Ok(at(&h)?.shelf.guess()?)
}

/// 回傳 false 表示這些都不是圖，也不是資料夾。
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

fn house(app: &AppHandle) -> House {
    let dir = match std::env::var_os("SEREN_LIBRARY") {
        Some(d) => d.into(),
        None => app.path().app_data_dir().map_err(|e| Fail { code: "io", message: e.to_string() })?,
    };
    let shelf = Arc::new(Shelf::open(&dir, desk())?);
    let ((jobs, todo), (notes, heard)) = (channel(), channel());
    let (tell, me, again) = (app.clone(), shelf.clone(), jobs.clone());
    std::thread::spawn(move || {
        // 問桌布要等主執行緒有空，所以在這裡問，不在開啟的時候
        let _ = me.recover();
        // 上次試看到一半的先換回來，才開始輪播
        let (app, shelf) = (tell.clone(), me.clone());
        std::thread::spawn(move || reside(&app, &shelf, heard));
        let _ = again.send(me.first().unwrap_or_default());
        drop(again);
        me.work(todo, &|scan| _ = tell.emit("scan", scan));
    });
    let stir = jobs.clone();
    let watch = Watch::start(shelf.folders()?.into_iter().map(|f| f.path).collect(), move || _ = stir.send(Job::default()));
    Ok(Home { shelf, jobs, watch, notes })
}

/// 常駐的輪播，和 app 一起結束。
fn reside(app: &AppHandle, shelf: &Shelf, heard: Receiver<Note>) {
    let said = RefCell::new(None::<String>);
    shelf.reside(on_battery(), heard, &|bad| {
        let _ = app.emit("desk", ());
        // 換不了的話每分鐘會再試，同樣的原因只說一次
        let now = bad.as_ref().map(|b| b.message.clone());
        if said.replace(now.clone()) != now && bad.is_some() {
            let _ = app.emit("trouble", bad);
        }
    });
}

/// 桌布可能變了，請介面再問一次。
fn listen(app: &AppHandle) {
    let app = app.clone();
    let notes = app.state::<House>().as_ref().ok().map(|h| h.notes.clone());
    let on = move |e: Event| {
        if let Some(n) = &notes {
            let _ = n.send(Note::System(e));
        }
        if !matches!(e, Event::Battery(_)) {
            let _ = app.emit("desk", ());
        }
    };
    #[cfg(target_os = "macos")]
    let ears = Events::listen(objc2::MainThreadMarker::new().expect("setup 在主執行緒跑"), on);
    #[cfg(windows)]
    let ears = Events::listen(on);
    std::mem::forget(ears); // 聽到 app 結束
}

/// mac 上關掉視窗只是收起來，輪播才會繼續。點 Dock 圖示再打開，⌘Q 才是結束。
#[cfg(target_os = "macos")]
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

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol("thumb", |ctx, req, reply| {
            let app = ctx.app_handle().clone();
            tauri::async_runtime::spawn_blocking(move || {
                let body = app.state::<House>().as_ref().ok().and_then(|h| h.shelf.thumb(req.uri().path()));
                let r = http::Response::builder();
                reply.respond(match body {
                    // 檔名就是內容的指紋，內容不會變
                    Some(b) => r.header("Content-Type", "image/jpeg").header("Cache-Control", "max-age=31536000, immutable").body(b),
                    None => r.status(404).body(vec![]),
                }
                .expect("標頭都是固定的"));
            });
        })
        .setup(|app| {
            let app = app.handle();
            app.manage(house(app));
            app.manage(trial::Trial::default());
            listen(app);
            #[cfg(target_os = "macos")]
            menu::set(app)?;
            let window = WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?
                // 畫好才出現，不會先閃一塊白的
                .on_page_load(|w, p| {
                    if p.event() == PageLoadEvent::Finished {
                        let _ = w.show();
                    }
                });
            #[cfg(all(feature = "probe", target_os = "macos"))]
            let window = probe::script(window);
            let window = window.build()?;
            #[cfg(target_os = "macos")]
            linger(&window);
            #[cfg(not(target_os = "macos"))]
            let _ = window;
            Ok(())
        });
    #[cfg(not(all(feature = "probe", target_os = "macos")))]
    let app = app.invoke_handler(tauri::generate_handler![
        open, find, screens, fits, hang, undo, detail, focus, reveal, guess, add, pause,
        album_all, album_new, album_name, album_plan, album_add, album_remove, album_order, album_delete, album_spin,
        trial::try_start, trial::try_info, trial::try_ready, trial::try_show, trial::try_end
    ]);
    #[cfg(all(feature = "probe", target_os = "macos"))]
    let app = app.invoke_handler(tauri::generate_handler![
        open, find, screens, fits, hang, undo, detail, focus, reveal, guess, add, pause,
        album_all, album_new, album_name, album_plan, album_add, album_remove, album_order, album_delete, album_spin,
        trial::try_start, trial::try_info, trial::try_ready, trial::try_show, trial::try_end,
        probe::snapshot, probe::fling, probe::track, probe::say, probe::quit, probe::full, probe::terminate, probe::reopen, probe::size
    ]);
    app.build(tauri::generate_context!()).expect("開不起來").run(|app, e| {
        #[cfg(target_os = "macos")]
        if let RunEvent::Reopen { .. } = e
            && !app.state::<trial::Trial>().on()
            && let Some(w) = app.get_webview_window("main")
        {
            let _ = w.show().and_then(|_| w.set_focus());
        }
        // 試看到一半就結束的話，換回原本的桌布
        if let RunEvent::Exit = e
            && let Ok(h) = &*app.state::<House>()
        {
            h.shelf.leave();
        }
    });
}

//! A small tool for trying the core by hand. Only `hang` and `lag` really change the wallpaper, and change it back a few seconds later.
//!
//!   cargo run --release --example try -- <library-dir> screens
//!   cargo run --release --example try -- <library-dir> import <picture-dir>...
//!   cargo run --release --example try -- <library-dir> list | dups
//!   cargo run --release --example try -- <library-dir> span <image-id> <output-dir>
//!   cargo run --release --example try -- <library-dir> hang <image-id>
//!   cargo run --release --example try -- <library-dir> lag <image-file>
//!   cargo run --release --example try -- <library-dir> events [seconds]     listen for system notifications and only print them
//!   cargo run --release --example try -- <library-dir> resident [seconds]   run the resident loop; changes the wallpaper only if the library has something hung
use seren_core::{Result, duplicates, import, search, store::Store};
use std::{path::{Path, PathBuf}, sync::atomic::{AtomicUsize, Ordering}, time::Instant};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [lib, cmd, rest @ ..] = &args[..] else { panic!("see the top of the file for usage") };
    let store = Store::open(Path::new(lib))?;
    match cmd.as_str() {
        "import" => {
            for d in rest {
                store.add_folder(&PathBuf::from(d).canonicalize().unwrap(), 0)?;
            }
            let (start, n) = (Instant::now(), AtomicUsize::new(0));
            let sum = import::run(&store, &[], &Default::default(), &Default::default(), &|e| match e {
                import::Event::Failed { path, message, .. } => println!("cannot read {}: {message}", path.display()),
                import::Event::Found(k) => println!("{k} pictures to read"),
                _ => _ = n.fetch_add(1, Ordering::Relaxed),
            })?;
            let (s, n) = (start.elapsed().as_secs_f64(), n.into_inner());
            println!("{n} pictures, {s:.2} s, {:.0} per second\n{sum:?}", n as f64 / s);
        }
        "list" => {
            let all = store.images()?;
            for i in search::search(&all, &Default::default(), search::Sort::Light, jiff::Timestamp::now()) {
                let p: Vec<String> = i.palette.iter().map(|s| format!("{} {:.0}%", s.color.hex(), s.share * 100.0)).collect();
                println!("{:4} {:>5}×{:<5} {} {:?}  {}  [{}]", i.id, i.width, i.height, i.average.hex(), i.average.tone(), i.name(), p.join(", "));
            }
        }
        "dups" => {
            let (all, start) = (store.images()?, Instant::now());
            let g = duplicates::find(&all, &store.kept()?);
            println!("{} pictures, {} groups, {:.0} ms", all.len(), g.len(), start.elapsed().as_secs_f64() * 1000.0);
            for g in g.iter().take(20) {
                println!("  {}", g.images.iter().map(|id| all.iter().find(|i| i.id == *id).unwrap().name()).collect::<Vec<_>>().join(" = "));
            }
        }
        "screens" | "span" | "hang" | "events" => real(&store, cmd, rest)?,
        #[cfg(target_os = "macos")]
        "lag" => lag(&rest[0])?,
        #[cfg(target_os = "macos")]
        "resident" => resident(&store, rest.first().map_or(5.0, |s| s.parse().unwrap())),
        _ => panic!("see the top of the file for usage"),
    }
    Ok(())
}

fn real(store: &Store, cmd: &str, rest: &[String]) -> Result<()> {
    use seren_core::{desktop::Desktop, display, render};
    #[cfg(target_os = "macos")]
    let desk = seren_core::desktop::Mac;
    #[cfg(windows)]
    let desk = seren_core::desktop::Win;
    let all = desk.displays()?;
    if cmd == "screens" {
        for d in &all {
            println!("{d:#?}\ncurrent wallpaper: {:?}", desk.current(&d.id));
        }
        return Ok(());
    }
    if cmd == "events" {
        listen(rest.first().map_or(1.0, |s| s.parse().unwrap()));
        return Ok(());
    }
    let i = store.image(rest[0].parse().unwrap())?;
    if cmd == "hang" {
        let (mut e, d) = (seren_core::engine::Engine::new(store), &all[0]);
        println!("screen {}, originally {:?}", d.name, desk.current(&d.id));
        e.try_on(&desk, &d.id, i.id)?;
        std::thread::sleep(std::time::Duration::from_secs(5));
        println!("after hanging: {:?}", desk.current(&d.id));
        e.try_back(&desk)?;
        std::thread::sleep(std::time::Duration::from_secs(1));
        println!("after changing back: {:?}", desk.current(&d.id));
        return Ok(());
    }
    let mut all = all;
    if let [d] = &all[..] {
        let mut b = d.clone();
        b.id = "fake portrait display".into();
        b.main = false;
        b.frame = display::Rect { x: d.frame.x + d.frame.w, y: d.frame.y - 400.0, w: 1440.0, h: 2560.0 };
        (b.px, b.mm) = ((1440, 2560), (597.0, 336.0));
        all.push(b);
    }
    let plan = display::span((i.width, i.height), &all, 16.0, i.focus);
    let crops: Vec<_> = plan.pieces.iter().map(|p| (p.crop, p.px)).collect();
    let start = Instant::now();
    let files = render::pieces(&seren_core::film::source(store, &i.path, &i.hash)?, &i.hash, &crops, Path::new(&rest[1]))?;
    println!("scaled up {:.2}x, {:.0} ms", plan.scale, start.elapsed().as_secs_f64() * 1000.0);
    for (p, f) in plan.pieces.iter().zip(files) {
        println!("{p:?}\n  → {}", f.display());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn listen(secs: f64) {
    use objc2_app_kit::{NSApplication, NSWorkspace, NSWorkspaceActiveSpaceDidChangeNotification, NSWorkspaceDidWakeNotification};
    use objc2_core_foundation::{CFRunLoop, kCFRunLoopDefaultMode};
    use objc2_foundation::{NSNotificationCenter, NSString};
    use seren_core::events::{Events, on_battery};
    // Screen changes only arrive once there is an NSApplication; Tauri already has one
    let main = objc2::MainThreadMarker::new().unwrap();
    NSApplication::sharedApplication(main).finishLaunching();
    let start = Instant::now();
    let say = move |e| println!("{:7.2} s {e:?}", start.elapsed().as_secs_f64());
    let ears = Events::listen(main, say);
    println!("on battery: {}", on_battery());
    let wait = |s| CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, s, false);
    wait(0.3);
    println!("posting three fake notifications to check they arrive:");
    let fake = || unsafe {
        let work = NSWorkspace::sharedWorkspace().notificationCenter();
        work.postNotificationName_object(NSWorkspaceDidWakeNotification, None);
        work.postNotificationName_object(NSWorkspaceActiveSpaceDidChangeNotification, None);
        let name = NSString::from_str("NSApplicationDidChangeScreenParametersNotification");
        NSNotificationCenter::defaultCenter().postNotificationName_object(&name, None);
    };
    fake();
    println!("now listening for real ones:");
    while start.elapsed().as_secs_f64() < secs {
        wait(0.5);
    }
    drop(ears);
    println!("stopped; posting again should do nothing:");
    fake();
}

#[cfg(windows)]
fn listen(secs: f64) {
    use seren_core::events::{Events, on_battery};
    let start = Instant::now();
    let _ears = Events::listen(move |e| println!("{:7.2} s {e:?}", start.elapsed().as_secs_f64())).expect("could not open the window");
    println!("on battery: {}", on_battery());
    std::thread::sleep(std::time::Duration::from_secs_f64(secs));
}

#[cfg(target_os = "macos")]
fn lag(file: &str) -> Result<()> {
    use objc2_core_foundation::{CFRunLoop, kCFRunLoopDefaultMode};
    use seren_core::desktop::{Desktop, Mac};
    let desk = Mac;
    let (d, new) = (&desk.displays()?[0].id, PathBuf::from(file));
    let old = desk.current(d).expect("cannot read the original wallpaper, not risking it");
    assert!(old.is_file() && new.is_file() && old != new, "only runs if the original can be put back");
    let wait = |want: &PathBuf| {
        let start = Instant::now();
        for (how, limit) in [("just waiting", 1.5), ("handling system notifications", 3.0)] {
            while start.elapsed().as_secs_f64() < limit {
                if desk.current(d).as_ref() == Some(want) {
                    return println!("  {how}: read the new one after {:.0} ms", start.elapsed().as_secs_f64() * 1000.0);
                }
                if limit > 2.0 {
                    CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, 0.01, false);
                } else {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            }
        }
        println!("  new one not read within 3 s, still {:?}", desk.current(d));
    };
    println!("hanging {}", new.display());
    let set = desk.set(d, &new);
    if set.is_ok() {
        wait(&new);
    }
    println!("changing back to {}", old.display());
    desk.set(d, &old)?;
    wait(&old);
    set
}

#[cfg(target_os = "macos")]
fn resident(store: &Store, secs: f64) {
    use objc2_core_foundation::{CFRunLoop, kCFRunLoopDefaultMode};
    use seren_core::{desktop::Mac, engine::Engine, events::{Events, on_battery}, resident::{self, Note}};
    let main = objc2::MainThreadMarker::new().unwrap();
    objc2_app_kit::NSApplication::sharedApplication(main).finishLaunching();
    let ((tx, rx), start) = (std::sync::mpsc::channel(), Instant::now());
    let tell = tx.clone();
    let _ears = Events::listen(main, move |e| {
        println!("{:7.2} s heard {e:?}", start.elapsed().as_secs_f64());
        let _ = tell.send(Note::System(e));
    });
    let engine = std::sync::Mutex::new(Engine::new(store));
    std::thread::scope(|s| {
        let (engine, say) = (&engine, move |r| println!("{:7.2} s {r:?}", start.elapsed().as_secs_f64()));
        let work = s.spawn(move || resident::run(engine, &Mac, on_battery(), rx, &Default::default(), &say));
        while start.elapsed().as_secs_f64() < secs {
            CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, 0.2, false);
        }
        tx.send(Note::Stop).unwrap();
        while !work.is_finished() {
            CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, 0.05, false);
        }
    });
    println!("stopped");
}

use crate::{
    decode::is_image,
    import::{Own, wanted},
};
use notify::{Event, EventKind, RecursiveMode, Watcher, event::{MetadataKind, ModifyKind}};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{RecvTimeoutError, Sender, channel},
    time::{Duration, Instant, SystemTime},
};

const QUIET: Duration = Duration::from_millis(1500);
const MOST: Duration = Duration::from_secs(20);
/// How often to check the folders are still there. The system doesn't always say when a drive is plugged or unplugged.
const LOOK: Duration = Duration::from_secs(5);
/// Folders the system won't watch (too many, or the disk doesn't support it) are scanned this often instead.
const BLIND: Duration = Duration::from_secs(60);

enum Say {
    Folders(Vec<PathBuf>),
    Seen(Event),
    Stop,
}

pub struct Watch(Sender<Say>);

struct Root {
    path: PathBuf,
    /// The location with symlinks resolved, which is what the system reports.
    real: PathBuf,
    /// Whether what is there now is the same one. A swapped drive, or one replugged, invalidates the old watch.
    mark: Option<Mark>,
    blind: Option<Instant>,
}
type Mark = (Option<SystemTime>, u64, u64);

impl Watch {
    /// `own` is the library's own folder; activity inside it doesn't count.
    pub fn start(own: &Path, folders: Vec<PathBuf>, mut on: impl FnMut() + Send + 'static) -> Self {
        let (tx, rx) = channel();
        let tell = tx.clone();
        let own = Own::at(own);
        std::thread::spawn(move || {
            let handler = move |e: notify::Result<Event>| {
                let _ = tell.send(Say::Seen(e.unwrap_or_default()));
            };
            let mut sys = notify::recommended_watcher(handler).ok();
            let mut roots: Vec<Root> = folders.into_iter().map(Root::new).collect();
            roots.iter_mut().for_each(|r| _ = r.look(&mut sys));
            let (mut look, mut stir) = (Instant::now() + LOOK, None::<(Instant, Instant)>);
            loop {
                let ring = stir.map(|(first, last)| (last + QUIET).min(first + MOST));
                let wait = ring.map_or(look, |r| r.min(look)).saturating_duration_since(Instant::now());
                let mut moved = match rx.recv_timeout(wait) {
                    Ok(Say::Folders(new)) => {
                        for mut r in roots.extract_if(.., |r| !new.contains(&r.path)) {
                            r.leave(&mut sys);
                        }
                        for p in new {
                            if !roots.iter().any(|r| r.path == p) {
                                let mut r = Root::new(p);
                                r.look(&mut sys);
                                roots.push(r);
                            }
                        }
                        false
                    }
                    Ok(Say::Seen(e)) => matters(&e, &roots, &own),
                    Ok(Say::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                    Err(RecvTimeoutError::Timeout) => false,
                };
                let now = Instant::now();
                if now >= look {
                    look = now + LOOK;
                    for r in &mut roots {
                        moved |= r.look(&mut sys);
                    }
                }
                if moved {
                    stir = Some((stir.map_or(now, |s| s.0), now));
                }
                if stir.is_some_and(|(first, last)| now >= (last + QUIET).min(first + MOST)) {
                    stir = None;
                    on();
                }
            }
        });
        Watch(tx)
    }

    pub fn set(&self, folders: Vec<PathBuf>) {
        let _ = self.0.send(Say::Folders(folders));
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.0.send(Say::Stop);
    }
}

impl Root {
    fn new(path: PathBuf) -> Self {
        Root { real: path.clone(), path, mark: None, blind: None }
    }

    fn look(&mut self, sys: &mut Option<impl Watcher>) -> bool {
        let mark = mark(&self.path);
        if mark == self.mark && self.blind.is_none_or(|b| b.elapsed() < BLIND) {
            return false;
        }
        self.leave(sys);
        if mark.is_some() {
            self.real = self.path.canonicalize().unwrap_or_else(|_| self.path.clone());
            let ok = sys.as_mut().is_some_and(|w| w.watch(&self.path, RecursiveMode::Recursive).is_ok());
            self.blind = (!ok).then(Instant::now);
        }
        self.mark = mark;
        true
    }

    fn leave(&mut self, sys: &mut Option<impl Watcher>) {
        if let (Some(w), true) = (sys, self.mark.is_some() && self.blind.is_none()) {
            let _ = w.unwatch(&self.path);
        }
        self.blind = None;
    }
}

fn mark(p: &Path) -> Option<Mark> {
    let m = fs::metadata(p).ok().filter(|m| m.is_dir())?;
    #[cfg(unix)]
    let id = { use std::os::unix::fs::MetadataExt; (m.dev(), m.ino()) };
    #[cfg(not(unix))]
    let id = (0, 0);
    Some((m.created().ok(), id.0, id.1))
}

fn matters(e: &Event, roots: &[Root], own: &Own) -> bool {
    if matches!(e.kind, EventKind::Access(_) | EventKind::Modify(ModifyKind::Metadata(MetadataKind::AccessTime | MetadataKind::Extended))) {
        return false;
    }
    e.need_rescan() || e.paths.is_empty() || e.paths.iter().any(|p| {
        if own.has(p) {
            return false;
        }
        let inside = roots.iter().find_map(|r| p.strip_prefix(&r.real).or_else(|_| p.strip_prefix(&r.path)).ok());
        inside.is_none_or(|i| i.components().all(|c| wanted(c.as_os_str().as_ref()))) && (is_image(p) || !p.is_file())
    })
}

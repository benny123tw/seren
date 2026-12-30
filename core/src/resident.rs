use crate::{
    Result,
    desktop::Desktop,
    engine::{Change, Engine, Signal},
    events::Event,
};
use jiff::{Timestamp, ZonedDateTime};
use std::{
    sync::{Mutex, mpsc::{Receiver, RecvTimeoutError}},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    System(Event),
    Changed,
    Stop,
}

/// How long to wait after a system notification before acting. They often come in bursts, and the system needs to finish first.
#[derive(Clone, Copy, Debug)]
pub struct Pace {
    pub space: Duration,
    pub displays: Duration,
    pub woke: Duration,
    /// After waking, external screens may show up slowly; ones that appear within this time count as part of this wake.
    pub late: Duration,
    pub retry: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        let ms = Duration::from_millis;
        Pace { space: ms(500), displays: ms(1000), woke: ms(2000), late: ms(30_000), retry: ms(60_000) }
    }
}

const CHECK: Duration = Duration::from_secs(600);

pub fn run(engine: &Mutex<Engine>, desk: &dyn Desktop, battery: bool, notes: Receiver<Note>, pace: &Pace, on: &dyn Fn(Result<Vec<Change>>)) {
    let mut battery = battery;
    let start = Instant::now();
    let settle = || engine.lock().unwrap_or_else(|e| e.into_inner()).settle(desk);
    let _ = settle();
    let _ = engine.lock().unwrap_or_else(|e| e.into_inner()).yield_changed(desk);
    let (mut displays, mut space, mut wake) = (None::<Instant>, None::<Instant>, None::<Instant>);
    let mut woke: Option<(Timestamp, Instant)> = None;
    let (mut tick, mut held) = (start, false);
    loop {
        let mut said = vec![];
        let wait = {
            let mut e = engine.lock().unwrap_or_else(|e| e.into_inner());
            let hold = e.settings.paused || battery && e.settings.battery_pause;
            if std::mem::replace(&mut held, hold) && !hold {
                tick = Instant::now();
                wake = woke.map(|_| tick);
            }
            let ring = |bell: &mut Option<Instant>| bell.take_if(|t| *t <= Instant::now()).is_some();
            let mut todo = vec![];
            if ring(&mut displays) {
                todo.push(Signal::Displays);
                if let Some((_, at)) = woke && at.elapsed() < pace.late {
                    wake = Some(Instant::now());
                }
            }
            if ring(&mut space) && e.settings.follow_spaces {
                todo.push(Signal::Space);
            }
            if ring(&mut wake) && let Some((at, _)) = woke {
                todo.push(Signal::Woke(at));
            }
            let next = |e: &Engine| if hold { None } else { e.next(desk, &ZonedDateTime::now()).ok().flatten() };
            if tick <= Instant::now() && next(&e).is_some_and(|t| t <= Timestamp::now()) {
                todo.push(Signal::Tick);
            }
            said.extend(todo.into_iter().map(|s| e.signal(desk, s, hold, &ZonedDateTime::now())));
            let (now, next) = (Instant::now(), next(&e));
            if !said.is_empty() && next.is_some_and(|t| t <= Timestamp::now()) {
                tick = now + pace.retry;
            }
            let turn = next.map(|t| (now + Duration::try_from(t.duration_since(Timestamp::now())).unwrap_or_default()).max(tick));
            [displays, space, wake, turn].into_iter().flatten().min().map_or(CHECK, |t| t.saturating_duration_since(now).min(CHECK))
        };
        for r in said {
            if !r.as_ref().is_ok_and(Vec::is_empty) {
                on(r);
            }
        }
        let soon = |d: Duration| Some(Instant::now() + d);
        match notes.recv_timeout(wait) {
            Ok(Note::System(Event::Displays)) => displays = soon(pace.displays),
            Ok(Note::System(Event::Space)) => space = soon(pace.space),
            Ok(Note::System(Event::Woke)) => {
                wake = soon(pace.woke);
                woke = Some((Timestamp::now(), Instant::now()));
            }
            Ok(Note::System(Event::Battery(b))) => battery = b,
            Ok(Note::Changed) => tick = Instant::now(),
            Ok(Note::Stop) | Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => _ = settle(),
        }
    }
}

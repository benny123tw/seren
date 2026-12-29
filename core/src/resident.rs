//! 常駐：關掉視窗後還在跑的那個迴圈。到時間換下一張、系統有動靜就補上。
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
    /// 介面掛了別的、改了排程或設定、結束試看，要重新算下次什麼時候換。
    Changed,
    Stop,
}

/// 系統通知後要等多久才動手。動靜常常連續來好幾個，也要等系統自己先忙完。
#[derive(Clone, Copy, Debug)]
pub struct Pace {
    pub space: Duration,
    pub displays: Duration,
    pub woke: Duration,
    /// 醒來後，外接螢幕可能慢慢才出現；這段時間內出現的也算在這次喚醒裡。
    pub late: Duration,
    /// 沒換成的話，隔多久再試。
    pub retry: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        let ms = Duration::from_millis;
        Pace { space: ms(500), displays: ms(1000), woke: ms(2000), late: ms(30_000), retry: ms(60_000) }
    }
}

/// 時區或時鐘可能被改，最久隔這麼久重算一次。
const CHECK: Duration = Duration::from_secs(600);

/// 一直跑到收到 `Note::Stop` 或另一頭關掉。會擋住執行緒，請放在背景。
///
/// `on` 收到換了什麼、或為什麼換不了；沒換就不叫。叫的時候沒有鎖著 `engine`。
/// 介面不要在主執行緒上鎖 `engine`：這裡鎖著它的時候，可能正在等主執行緒換桌布。
pub fn run(engine: &Mutex<Engine>, desk: &dyn Desktop, battery: bool, notes: Receiver<Note>, pace: &Pace, on: &dyn Fn(Result<Vec<Change>>)) {
    let mut battery = battery;
    let start = Instant::now();
    // 剛啟動時不補桌布：沒在跑的這段時間，使用者可能自己在系統設定換過。錯過的輪播會補換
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
                // 暫停的時候錯過的，現在補換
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
                tick = now + pace.retry; // 剛試過還是沒換成，例如合輯空了，不要一直試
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
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

//! 輪播：什麼時候該換、下一張是哪張。時間和亂數都由外面給，所以測得到。
use jiff::{Span, Timestamp, ToSpan, ZonedDateTime};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Every {
    #[default]
    Morning,
    Hour,
    Wake,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Schedule {
    pub every: Every,
    /// 不照順序。
    pub shuffle: bool,
    /// 晚上只挑暗的。
    pub night_dark: bool,
    pub paused: bool,
}

impl Default for Schedule {
    fn default() -> Self {
        Schedule { every: Every::Morning, shuffle: true, night_dark: true, paused: false }
    }
}

/// 「早上」是幾點換、「晚上」是幾點到幾點。設計稿沒有寫，先用這組。
pub const MORNING: i8 = 7;
const NIGHT: (i8, i8) = (19, 6);

pub fn is_night(now: &ZonedDateTime) -> bool {
    now.hour() >= NIGHT.0 || now.hour() < NIGHT.1
}

impl Schedule {
    /// 現在該不該換。睡過好幾次也只補換一次。`woke` 是最近一次喚醒的時間，
    /// 同一次喚醒問幾遍都只會換一次。
    pub fn due(&self, last: Option<Timestamp>, now: &ZonedDateTime, woke: Option<Timestamp>) -> bool {
        if self.paused {
            return false;
        }
        let Some(last) = last else { return true };
        match self.every {
            Every::Wake => woke.is_some_and(|w| last < w || last > now.timestamp()),
            // 時鐘被往回調時，上次時間會在未來；當作該換，不然可能卡很久
            Every::Hour => last > now.timestamp() || now.timestamp() >= last + 1.hour(),
            Every::Morning => last > now.timestamp() || latest_morning(now).is_some_and(|m| last < m),
        }
    }

    /// 下次換圖的時間，給計時器用。喚醒才換的沒有固定時間。
    pub fn next(&self, last: Option<Timestamp>, now: &ZonedDateTime) -> Option<Timestamp> {
        if self.paused {
            return None;
        }
        if self.due(last, now, None) {
            return Some(now.timestamp());
        }
        match self.every {
            Every::Wake => None,
            Every::Hour => Some(last? + 1.hour()),
            Every::Morning => [0, 1].into_iter().filter_map(|d| morning(now, d.days())).find(|m| *m > now.timestamp()),
        }
    }
}

/// 用當地日期算，換日光節約時間那天也還是早上那個鐘點。
fn morning(now: &ZonedDateTime, days: Span) -> Option<Timestamp> {
    let day = now.date().checked_add(days).ok()?;
    Some(day.at(MORNING, 0, 0, 0).to_zoned_datetime(now.time_zone().clone()).ok()?.timestamp())
}

fn latest_morning(now: &ZonedDateTime) -> Option<Timestamp> {
    [0, -1].into_iter().filter_map(|d| morning(now, d.days())).find(|m| *m <= now.timestamp())
}

/// 這一輪已經出現過的圖。整個合輯輪完才會重複。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Round {
    pub seen: Vec<i64>,
}

impl Round {
    /// 從 `album` 抽 `n` 張，盡量都不一樣。`showing` 是現在掛著的，換一輪時避開它，不然會像沒換。
    /// `album` 可以只是合輯的一部分（例如晚上只有暗的），其他圖的紀錄會留著。
    pub fn draw(&mut self, n: usize, album: &[i64], showing: &[i64], shuffle: bool, rng: &mut fastrand::Rng) -> Vec<i64> {
        let mut out: Vec<i64> = vec![];
        while out.len() < n && !album.is_empty() {
            let fresh = |seen: &[i64], avoid: bool| -> Vec<i64> {
                album.iter().copied().filter(|id| !(seen.contains(id) || out.contains(id) || avoid && showing.contains(id))).collect()
            };
            let mut pool = fresh(&self.seen, true);
            if pool.is_empty() {
                // 只清掉這次可以挑的：晚上只看得到暗的，不該讓亮的也重新來過
                self.seen.retain(|id| !album.contains(id));
                pool = fresh(&[], true);
            }
            if pool.is_empty() {
                pool = fresh(&[], false);
            }
            if pool.is_empty() {
                pool = album.to_vec(); // 圖比螢幕少，只好重複
            }
            let id = pool[if shuffle { rng.usize(..pool.len()) } else { 0 }];
            out.push(id);
            if !self.seen.contains(&id) {
                self.seen.push(id);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> ZonedDateTime {
        s.parse().unwrap()
    }
    fn plan(every: Every) -> Schedule {
        Schedule { every, ..Default::default() }
    }

    #[test]
    fn morning_fires_once_a_day_and_catches_up_after_sleep() {
        let p = plan(Every::Morning);
        let last = |s| Some(at(s).timestamp());
        assert!(!p.due(last("2026-12-28T07:00:05[Asia/Taipei]"), &at("2026-12-28T23:00[Asia/Taipei]"), last("2026-12-28T07:00:00[Asia/Taipei]")));
        assert!(!p.due(last("2026-12-28T07:00:05[Asia/Taipei]"), &at("2026-12-29T06:59[Asia/Taipei]"), None));
        assert!(p.due(last("2026-12-28T07:00:05[Asia/Taipei]"), &at("2026-12-29T07:00[Asia/Taipei]"), None));
        // 睡了三天，中午打開：換一次就好
        let noon = at("2026-12-31T12:00[Asia/Taipei]");
        assert!(p.due(last("2026-12-28T07:00:05[Asia/Taipei]"), &noon, last("2026-12-28T07:00:00[Asia/Taipei]")));
        assert!(!p.due(Some(noon.timestamp()), &at("2026-12-31T12:01[Asia/Taipei]"), last("2026-12-28T07:00:00[Asia/Taipei]")));
        assert_eq!(p.next(Some(noon.timestamp()), &noon), last("2027-01-01T07:00[Asia/Taipei]"));
        // 凌晨換過，當天早上還是要換
        assert!(p.due(last("2026-12-29T01:00[Asia/Taipei]"), &at("2026-12-29T07:30[Asia/Taipei]"), None));
    }

    #[test]
    fn morning_keeps_local_time_across_dst() {
        let p = plan(Every::Morning);
        let last = Some(at("2026-03-07T07:00:01[America/New_York]").timestamp());
        assert_eq!(p.next(last, &at("2026-03-07T20:00[America/New_York]")), Some(at("2026-03-08T07:00[America/New_York]").timestamp()));
    }

    #[test]
    fn hourly_wake_pause_and_a_clock_set_backwards() {
        let now = at("2026-12-28T10:00[Asia/Taipei]");
        let ago = |m: i64| Some(now.timestamp() - m.minutes());
        assert!(!plan(Every::Hour).due(ago(59), &now, ago(0)));
        assert!(plan(Every::Hour).due(ago(60), &now, None));
        assert_eq!(plan(Every::Hour).next(ago(20), &now), Some(now.timestamp() + 40.minutes()));
        assert!(plan(Every::Hour).due(ago(-500), &now, None), "上次時間在未來，不能卡住");
        assert!(!plan(Every::Wake).due(ago(6000), &now, None));
        assert!(plan(Every::Wake).due(ago(1), &now, ago(0)));
        assert!(!plan(Every::Wake).due(ago(1), &now, ago(5)), "這次喚醒已經換過了");
        assert_eq!(plan(Every::Wake).next(ago(1), &now), None);
        let paused = Schedule { paused: true, ..plan(Every::Hour) };
        assert!(!paused.due(None, &now, ago(0)) && paused.next(None, &now).is_none());
    }

    #[test]
    fn night_wraps_midnight() {
        for (h, n) in [("19:00", true), ("23:59", true), ("05:59", true), ("06:00", false), ("18:59", false)] {
            assert_eq!(is_night(&at(&format!("2026-12-28T{h}[Asia/Taipei]"))), n, "{h}");
        }
    }

    #[test]
    fn shuffle_shows_everything_before_repeating() {
        let album: Vec<i64> = (1..=20).collect();
        for seed in 0..50 {
            let (mut r, mut rng, mut showing) = (Round::default(), fastrand::Rng::with_seed(seed), vec![]);
            let mut hist: Vec<i64> = vec![];
            for _ in 0..60 {
                let next = r.draw(1, &album, &showing, true, &mut rng);
                assert_ne!(next, showing, "換了等於沒換");
                hist.extend(&next);
                showing = next;
            }
            for round in hist.chunks(20) {
                let mut s = round.to_vec();
                s.sort();
                assert_eq!(s, album, "一輪之內要每張剛好一次");
            }
        }
    }

    #[test]
    fn ordered_follows_the_list_even_after_edits() {
        let (mut r, mut rng) = (Round::default(), fastrand::Rng::with_seed(1));
        let mut go = |album: &[i64], showing: &[i64]| r.draw(1, album, showing, false, &mut rng)[0];
        assert_eq!(go(&[1, 2, 3], &[]), 1);
        assert_eq!(go(&[1, 2, 3], &[1]), 2);
        assert_eq!(go(&[1, 9, 2, 3], &[2]), 9, "中途插進來的這一輪就會輪到");
        assert_eq!(go(&[1, 9, 3], &[9]), 3, "刪掉的不會再出現");
        assert_eq!(go(&[1, 9, 3], &[3]), 1);
    }

    #[test]
    fn several_displays_get_different_pictures_until_there_are_too_few() {
        let mut rng = fastrand::Rng::with_seed(3);
        let mut got = Round::default().draw(3, &[1, 2, 3], &[1, 2, 3], true, &mut rng);
        got.sort();
        assert_eq!(got, [1, 2, 3]);
        assert_eq!(Round::default().draw(3, &[7], &[7], true, &mut rng), [7, 7, 7]);
        assert!(Round::default().draw(2, &[], &[], true, &mut rng).is_empty());
    }
}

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
    pub shuffle: bool,
    pub night_dark: bool,
    pub paused: bool,
}

impl Default for Schedule {
    fn default() -> Self {
        Schedule { every: Every::Morning, shuffle: true, night_dark: true, paused: false }
    }
}

pub const MORNING: i8 = 7;
const NIGHT: (i8, i8) = (19, 6);

pub fn is_night(now: &ZonedDateTime) -> bool {
    now.hour() >= NIGHT.0 || now.hour() < NIGHT.1
}

impl Schedule {
    pub fn due(&self, last: Option<Timestamp>, now: &ZonedDateTime, woke: Option<Timestamp>) -> bool {
        if self.paused {
            return false;
        }
        let Some(last) = last else { return true };
        match self.every {
            Every::Wake => woke.is_some_and(|w| last < w || last > now.timestamp()),
            Every::Hour => last > now.timestamp() || now.timestamp() >= last + 1.hour(),
            Every::Morning => last > now.timestamp() || latest_morning(now).is_some_and(|m| last < m),
        }
    }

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

fn morning(now: &ZonedDateTime, days: Span) -> Option<Timestamp> {
    let day = now.date().checked_add(days).ok()?;
    Some(day.at(MORNING, 0, 0, 0).to_zoned_datetime(now.time_zone().clone()).ok()?.timestamp())
}

fn latest_morning(now: &ZonedDateTime) -> Option<Timestamp> {
    [0, -1].into_iter().filter_map(|d| morning(now, d.days())).find(|m| *m <= now.timestamp())
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Round {
    pub seen: Vec<i64>,
}

impl Round {
    pub fn draw(&mut self, n: usize, album: &[i64], showing: &[i64], shuffle: bool, rng: &mut fastrand::Rng) -> Vec<i64> {
        let mut out: Vec<i64> = vec![];
        while out.len() < n && !album.is_empty() {
            let fresh = |seen: &[i64], avoid: bool| -> Vec<i64> {
                album.iter().copied().filter(|id| !(seen.contains(id) || out.contains(id) || avoid && showing.contains(id))).collect()
            };
            let mut pool = fresh(&self.seen, true);
            if pool.is_empty() {
                self.seen.retain(|id| !album.contains(id));
                pool = fresh(&[], true);
            }
            if pool.is_empty() {
                pool = fresh(&[], false);
            }
            if pool.is_empty() {
                pool = album.to_vec();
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
        let noon = at("2026-12-31T12:00[Asia/Taipei]");
        assert!(p.due(last("2026-12-28T07:00:05[Asia/Taipei]"), &noon, last("2026-12-28T07:00:00[Asia/Taipei]")));
        assert!(!p.due(Some(noon.timestamp()), &at("2026-12-31T12:01[Asia/Taipei]"), last("2026-12-28T07:00:00[Asia/Taipei]")));
        assert_eq!(p.next(Some(noon.timestamp()), &noon), last("2027-01-01T07:00[Asia/Taipei]"));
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
        assert!(plan(Every::Hour).due(ago(-500), &now, None), "a last time in the future must not stall it");
        assert!(!plan(Every::Wake).due(ago(6000), &now, None));
        assert!(plan(Every::Wake).due(ago(1), &now, ago(0)));
        assert!(!plan(Every::Wake).due(ago(1), &now, ago(5)), "already changed on this wake");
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
                assert_ne!(next, showing, "a change that changes nothing");
                hist.extend(&next);
                showing = next;
            }
            for round in hist.chunks(20) {
                let mut s = round.to_vec();
                s.sort();
                assert_eq!(s, album, "each picture exactly once per round");
            }
        }
    }

    #[test]
    fn ordered_follows_the_list_even_after_edits() {
        let (mut r, mut rng) = (Round::default(), fastrand::Rng::with_seed(1));
        let mut go = |album: &[i64], showing: &[i64]| r.draw(1, album, showing, false, &mut rng)[0];
        assert_eq!(go(&[1, 2, 3], &[]), 1);
        assert_eq!(go(&[1, 2, 3], &[1]), 2);
        assert_eq!(go(&[1, 9, 2, 3], &[2]), 9, "one added midway gets its turn this round");
        assert_eq!(go(&[1, 9, 3], &[9]), 3, "a deleted one does not show up again");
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

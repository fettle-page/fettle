//! Blue screens and sudden shutdowns, counted from what the System event log says about them.
//!
//! After a crash or a power cut Windows logs a Kernel-Power 41 at the next start, and after a blue
//! screen usually an event 1001 as well. The source (sources/events.rs) reads the two; the counting
//! is here, apart from Windows, so it can be tested anywhere.

use fettle_facts::Crashes;
use serde::{Deserialize, Serialize};

/// How far back the scan looks.
pub const WINDOW_DAYS: i64 = 30;

/// A 41 and a 1001 this close together, in seconds, are about the same crash.
const SAME_CRASH: i64 = 10 * 60;

const DAY: i64 = 86400;

/// The stop code some PCs log when the power button is held down: a shutdown, with no blue screen.
const POWER_BUTTON_HELD: u32 = 0x1c8;

/// The only two events the scan reads, by ID.
pub const KERNEL_POWER: u32 = 41;
pub const BUGCHECK_REPORT: u32 = 1001;

/// What the source returns.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct CrashLog {
    /// When the log's oldest event was written (Unix seconds); None when the log is empty.
    pub oldest: Option<i64>,
    pub events: Vec<CrashEvent>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct CrashEvent {
    pub id: u32,
    /// Unix seconds.
    pub time: i64,
    /// The same moment as a date on this PC's clock (YYYY-MM-DD).
    pub day: String,
    /// Event 41's stop code: 0 when Windows didn't stop by itself, and for a 1001.
    pub bugcheck: u32,
}

/// Every 41 counts once: as a blue screen with a stop code or a 1001 near it, as a sudden shutdown
/// otherwise. A 1001 counts only when no 41 is near it and it isn't the late report of a stop code.
pub fn crashes(log: &CrashLog, now: i64) -> Crashes {
    let recent = |id: u32| log.events.iter().filter(move |e| e.id == id && (now - WINDOW_DAYS * DAY..=now).contains(&e.time)).collect::<Vec<_>>();
    let (starts, reports) = (recent(KERNEL_POWER), recent(BUGCHECK_REPORT));
    let near = |a: &CrashEvent, others: &[&CrashEvent]| others.iter().any(|b| (a.time - b.time).abs() <= SAME_CRASH);

    let (blue, sudden): (Vec<&CrashEvent>, Vec<&CrashEvent>) = starts.iter().copied().partition(|e| e.bugcheck != POWER_BUTTON_HELD && (e.bugcheck != 0 || near(e, &reports)));
    let mut unpaired: Vec<&CrashEvent> = reports.iter().copied().filter(|e| !near(e, &starts)).collect();
    // Writing the dump can take a while, so the report can come late: the first one after a stop code
    // that has none yet is about that same crash.
    unpaired.sort_by_key(|e| e.time);
    let mut reported: Vec<i64> = Vec::new();
    unpaired.retain(|report| {
        let before = starts.iter().filter(|s| s.time < report.time).max_by_key(|s| s.time);
        let late = before.filter(|s| s.bugcheck != 0 && report.time - s.time <= DAY && !near(s, &reports) && !reported.contains(&s.time));
        reported.extend(late.map(|s| s.time));
        late.is_none()
    });
    let last = blue.iter().chain(&sudden).chain(&unpaired).max_by_key(|e| e.time);
    Crashes {
        blue_screens: (blue.len() + unpaired.len()) as u32,
        unexpected_shutdowns: sudden.len() as u32,
        last: last.map(|e| e.day.clone()),
        days: log.oldest.map_or(0, |oldest| ((now - oldest) / DAY).clamp(0, WINDOW_DAYS) as u32),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_791_800_000;
    const MINUTE: i64 = 60;

    /// Events as (id, time, stop code), with a log older than the window. Each day is its time, so a
    /// test can see which event `last` came from.
    fn count(events: &[(u32, i64, u32)]) -> (u32, u32, Option<i64>) {
        let events = events.iter().map(|&(id, time, bugcheck)| CrashEvent { id, time, day: time.to_string(), bugcheck }).collect();
        let c = crashes(&CrashLog { oldest: Some(NOW - 90 * DAY), events }, NOW);
        assert_eq!(c.days, 30);
        (c.blue_screens, c.unexpected_shutdowns, c.last.map(|d| d.parse().unwrap()))
    }

    #[test]
    fn no_events_means_no_crashes() {
        assert_eq!(count(&[]), (0, 0, None));
    }

    #[test]
    fn a_stop_code_or_a_report_nearby_makes_a_blue_screen() {
        let t = NOW - 5 * DAY;
        assert_eq!(count(&[(41, t, 0x9f)]), (1, 0, Some(t)));
        assert_eq!(count(&[(41, t, 0), (1001, t + 10 * MINUTE, 0)]), (1, 0, Some(t)));
        assert_eq!(count(&[(1001, t - 10 * MINUTE, 0), (41, t, 0)]), (1, 0, Some(t)));
        assert_eq!(count(&[(41, t, 0x9f), (1001, t + MINUTE, 0)]), (1, 0, Some(t)), "both signs, one crash");
        assert_eq!(count(&[(41, t, 0)]), (0, 1, Some(t)));
    }

    #[test]
    fn a_report_with_nothing_near_it_is_a_blue_screen_of_its_own() {
        let t = NOW - 5 * DAY;
        assert_eq!(count(&[(1001, t, 0)]), (1, 0, Some(t)));
        let later = t + 10 * MINUTE + 1;
        assert_eq!(count(&[(41, t, 0), (1001, later, 0)]), (1, 1, Some(later)));
    }

    #[test]
    fn a_late_report_belongs_to_the_blue_screen_before_it() {
        let t = NOW - 5 * DAY;
        let late = t + 11 * MINUTE;
        assert_eq!(count(&[(41, t, 0x9f), (1001, late, 0)]), (1, 0, Some(t)));
        // Already reported: the second one is another crash.
        assert_eq!(count(&[(41, t, 0x9f), (1001, t + 30, 0), (1001, late, 0)]), (2, 0, Some(late)));
        // Two reports after one blue screen can't both be about it.
        assert_eq!(count(&[(41, t, 0x9f), (1001, late, 0), (1001, late + 60 * MINUTE, 0)]), (2, 0, Some(late + 60 * MINUTE)));
        // Another start in between, or more than a day: not the same crash.
        assert_eq!(count(&[(41, t, 0x9f), (41, t + 60 * MINUTE, 0), (1001, t + 120 * MINUTE, 0)]), (2, 1, Some(t + 120 * MINUTE)));
        assert_eq!(count(&[(41, t, 0x9f), (1001, t + DAY + 1, 0)]), (2, 0, Some(t + DAY + 1)));
    }

    // Some PCs log a stop code when the power button is held down; no blue screen was shown.
    #[test]
    fn holding_the_power_button_is_a_sudden_shutdown() {
        let t = NOW - 5 * DAY;
        assert_eq!(count(&[(41, t, 0x1c8)]), (0, 1, Some(t)));
        assert_eq!(count(&[(41, t, 0x1c8), (1001, t + 30, 0)]), (0, 1, Some(t)));
        assert_eq!(count(&[(41, t, 0x1c8), (1001, t + 11 * MINUTE, 0)]), (0, 1, Some(t)));
    }

    #[test]
    fn several_crashes_in_a_row_are_each_counted_once() {
        let t = NOW - 2 * DAY;
        // A PC that keeps restarting: three blue screens in eight minutes, each logged twice, in any order.
        let mut events = vec![(41, t, 0x1e), (1001, t + 30, 0), (41, t + 4 * MINUTE, 0x1e), (1001, t + 4 * MINUTE + 30, 0), (41, t + 8 * MINUTE, 0), (1001, t + 8 * MINUTE + 30, 0)];
        assert_eq!(count(&events), (3, 0, Some(t + 8 * MINUTE)));
        events.reverse();
        assert_eq!(count(&events), (3, 0, Some(t + 8 * MINUTE)));
        // Power that comes and goes: each cut counts.
        assert_eq!(count(&[(41, t, 0), (41, t + MINUTE, 0), (41, t + 2 * MINUTE, 0)]), (0, 3, Some(t + 2 * MINUTE)));
        // A second report of one crash adds nothing.
        assert_eq!(count(&[(41, t, 0x1e), (1001, t + 30, 0), (1001, t + 90, 0)]), (1, 0, Some(t)));
    }

    #[test]
    fn only_the_last_30_days_and_the_two_events_count() {
        let edge = NOW - 30 * DAY;
        assert_eq!(count(&[(41, edge, 0), (41, edge - 1, 0), (1001, edge - DAY, 0)]), (0, 1, Some(edge)));
        // A clock once set wrong leaves events from the future.
        assert_eq!(count(&[(41, NOW + DAY, 0x1e), (42, NOW - DAY, 0)]), (0, 0, None));
    }

    #[test]
    fn the_days_covered_come_from_the_oldest_event() {
        let days = |oldest: Option<i64>| crashes(&CrashLog { oldest, events: vec![] }, NOW).days;
        assert_eq!(days(Some(NOW - 5 * DAY - 3600)), 5);
        assert_eq!(days(Some(NOW - 43 * DAY)), 30);
        assert_eq!((days(Some(NOW - 3600)), days(Some(NOW + DAY)), days(None)), (0, 0, 0));
    }
}

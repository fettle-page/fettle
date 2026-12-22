// The short rule files, side by side: battery, memory, startup, graphics, devices, crashes and network.

use super::common::{Action, couldnt_check, line, plural, section_problem};
use crate::thresholds::{BATTERY_ACT_SOON, BATTERY_KEEP_AN_EYE, CRASH_LOG_ENOUGH_DAYS, CRASHES_KEEP_AN_EYE, DRIVER_AGE_INFO_MONTHS, SLOW_CABLE_MBPS, STARTUP_ITEMS_KEEP_AN_EYE};
use crate::{Level, Line, Param, SectionId, SectionVerdict, fmt};
use fettle_facts::{Battery, CheckStatus, Crashes, DeviceProblem, Devices, Graphics, Memory, NetAdapter, NetKind, Network, Section, Startup};

/// `None` when there's no battery (desktops), so the receipt has no battery section at all.
pub fn battery_rules(s: Option<&Section<Battery>>) -> Option<SectionVerdict> {
    let s = s.filter(|s| s.check.status != CheckStatus::NotPresent)?;
    if let Some(problem) = section_problem(SectionId::Battery, Some(&s.check)) {
        return Some(SectionVerdict { section: SectionId::Battery, lines: vec![problem] });
    }
    let design = s.data.as_ref().and_then(|d| d.design_capacity_mwh).unwrap_or(0);
    let full = s.data.as_ref().and_then(|d| d.full_charge_capacity_mwh);
    // A full-charge reading of 0 is broken firmware, not a dead battery.
    let Some(full) = full.filter(|f| *f > 0 && design > 0) else {
        return Some(SectionVerdict { section: SectionId::Battery, lines: vec![line("battery", Level::CouldntCheck, "battery.unknown", &[], Action::Default)] });
    };
    let ratio = f64::from(full) / f64::from(design);
    // New batteries can report more than their design capacity; never show more than 100%.
    // Round down, so 79.5% never displays as "80%" next to a keep-an-eye verdict.
    let pct = ((ratio * 100.0).floor() as i64).min(100);
    let level = if ratio < BATTERY_ACT_SOON {
        Level::ActSoon
    } else if ratio < BATTERY_KEEP_AN_EYE {
        Level::KeepAnEye
    } else {
        Level::Fine
    };
    let key = if level == Level::Fine { "battery.fine" } else { "battery.worn" };
    Some(SectionVerdict { section: SectionId::Battery, lines: vec![line("battery", level, key, &[("pct", Param::Int(pct))], Action::Default)] })
}

// The "probably running below its rated speed" guess waits for a test on a machine with XMP/EXPO
// off: WMI's Speed field didn't behave as assumed.
pub fn memory_rules(s: Option<&Section<Memory>>, laptop: bool) -> SectionVerdict {
    let problem = section_problem(SectionId::Memory, s.map(|s| &s.check));
    let data = s.and_then(|s| s.data.as_ref());
    let modules = data.map(|d| d.modules.as_slice()).unwrap_or(&[]);
    if problem.is_some() || modules.is_empty() {
        return SectionVerdict { section: SectionId::Memory, lines: couldnt_check(SectionId::Memory, problem) };
    }
    let bytes: f64 = modules.iter().map(|m| m.capacity_bytes.unwrap_or(0) as f64).sum();
    let gb = (bytes / 2f64.powi(30)).round() as i64;
    let mut lines = vec![line("memory", Level::Fine, "memory.fine", &[("gb", Param::Int(gb)), ("sticks", Param::Int(modules.len() as i64))], Action::Default)];
    // LPDDR is soldered to the board: there's no second stick to add. Nor is there on many laptops
    // whose firmware counts slots that aren't there (an ASUS X541UJ said 4 for soldered memory plus
    // one slot, and its soldered memory reads as an ordinary stick), so laptops get no tip.
    let soldered = data.is_some_and(Memory::soldered);
    if modules.len() == 1 && !soldered && !laptop && data.and_then(|d| d.slots_total).unwrap_or(0) >= 2 {
        lines.push(line("memory-channels", Level::Info, "memory.single_channel", &[], Action::Default));
    }
    SectionVerdict { section: SectionId::Memory, lines }
}

pub fn startup_rules(s: Option<&Section<Startup>>) -> SectionVerdict {
    let problem = section_problem(SectionId::Startup, s.map(|s| &s.check));
    let Some(data) = s.and_then(|s| s.data.as_ref()).filter(|_| problem.is_none()) else {
        return SectionVerdict { section: SectionId::Startup, lines: couldnt_check(SectionId::Startup, problem) };
    };
    // Items disabled in Task Manager don't start, so they don't count.
    let count = data.items.iter().filter(|i| i.enabled != Some(false)).count();
    let l = if count == 0 {
        line("startup", Level::Fine, "startup.none", &[], Action::Default)
    } else if count > STARTUP_ITEMS_KEEP_AN_EYE {
        line("startup", Level::KeepAnEye, "startup.many", &[("count", Param::Int(count as i64))], Action::Default)
    } else {
        line("startup", Level::Fine, &plural("startup.fine", count as u64), &[("count", Param::Int(count as i64))], Action::Default)
    };
    SectionVerdict { section: SectionId::Startup, lines: vec![l] }
}

pub fn graphics_rules(s: Option<&Section<Graphics>>, now_ms: i64) -> SectionVerdict {
    let problem = section_problem(SectionId::Graphics, s.map(|s| &s.check));
    let Some(data) = s.and_then(|s| s.data.as_ref()).filter(|_| problem.is_none()) else {
        return SectionVerdict { section: SectionId::Graphics, lines: couldnt_check(SectionId::Graphics, problem) };
    };
    let cutoff_day = fmt::utc_day(fmt::months_earlier(now_ms, DRIVER_AGE_INFO_MONTHS));
    let mut lines = Vec::new();
    for (i, gpu) in data.adapters.iter().enumerate() {
        if gpu.software == Some(true) {
            continue; // e.g. Microsoft Basic Render Driver
        }
        let name: Param = gpu.name.clone().unwrap_or_else(|| "?".into()).into();
        // Dates are YYYY-MM-DD, so comparing strings compares days.
        match gpu.driver_date.as_deref().filter(|d| !d.is_empty() && *d < cutoff_day.as_str()) {
            Some(date) => lines.push(line(format!("gpu-{i}"), Level::Info, "graphics.old_driver", &[("name", name), ("date", date.into())], Action::Default)),
            None => lines.push(line(format!("gpu-{i}"), Level::Fine, "graphics.fine", &[("name", name)], Action::Default)),
        }
    }
    SectionVerdict { section: SectionId::Graphics, lines }
}

/// One line for all the problems Windows reports: the receipt's details list each one.
pub fn devices_rules(s: &Section<Devices>) -> SectionVerdict {
    let problem = section_problem(SectionId::Devices, Some(&s.check));
    let Some(data) = s.data.as_ref().filter(|_| problem.is_none()) else {
        return SectionVerdict { section: SectionId::Devices, lines: couldnt_check(SectionId::Devices, problem) };
    };
    let (restarts, problems): (Vec<&DeviceProblem>, Vec<&DeviceProblem>) = data.items.iter().partition(|d| d.needs_restart());
    // A restart is the quicker fix, so it comes first in the next step.
    let action = if restarts.is_empty() { "devices.problem.action" } else { "devices.problem_restart.action" };
    let l = match (problems.as_slice(), restarts.as_slice()) {
        ([], []) => line("devices", Level::Fine, "devices.fine", &[], Action::Default),
        ([], [one]) => match one.shown_name() {
            Some(name) => line("devices", Level::Info, "devices.restart", &[("name", name.into())], Action::Default),
            None => line("devices", Level::Info, "devices.restart_unnamed", &[], Action::Default),
        },
        ([], _) => line("devices", Level::Info, "devices.restart_some", &[], Action::Default),
        ([one], _) => match one.shown_name() {
            Some(name) => line("devices", Level::KeepAnEye, "devices.problem", &[("name", name.into())], Action::Key(action)),
            None => line("devices", Level::KeepAnEye, unnamed_problem(one), &[], Action::Key(action)),
        },
        // Two identical devices share a row, so this counts problems and not devices.
        (many, _) => line("devices", Level::KeepAnEye, "devices.problems", &[("count", Param::Int(many.len() as i64))], Action::Key(action)),
    };
    SectionVerdict { section: SectionId::Devices, lines: vec![l] }
}

/// The kinds of device whose name is left out of a report because people choose it.
fn unnamed_problem(d: &DeviceProblem) -> &'static str {
    match d.class.as_deref().unwrap_or("").to_ascii_lowercase().as_str() {
        "wpd" => "devices.problem_phone",
        "bluetooth" => "devices.problem_bluetooth",
        "printer" | "printqueue" => "devices.problem_printer",
        _ => "devices.problem_unnamed",
    }
}

pub fn crashes_rules(s: &Section<Crashes>) -> SectionVerdict {
    let problem = section_problem(SectionId::Crashes, Some(&s.check));
    let Some(data) = s.data.as_ref().filter(|_| problem.is_none()) else {
        return SectionVerdict { section: SectionId::Crashes, lines: couldnt_check(SectionId::Crashes, problem) };
    };
    let (blue, sudden) = (data.blue_screens, data.unexpected_shutdowns);
    let total = blue.saturating_add(sudden);
    let l = if total == 0 {
        let (level, key) = match data.days {
            0 => (Level::Info, "crashes.none_under_a_day"),
            1 => (Level::Info, "crashes.none_one_day"),
            d if d < CRASH_LOG_ENOUGH_DAYS => (Level::Info, "crashes.none_few_days"),
            _ => (Level::Fine, "crashes.none"),
        };
        let days = [("days", Param::Int(data.days.into()))];
        line("crashes", level, key, if data.days > 1 { &days } else { &[] }, Action::Default)
    } else if total < CRASHES_KEEP_AN_EYE {
        let key = if blue > 0 { "crashes.one_blue" } else { "crashes.one_sudden" };
        match data.last.as_deref().filter(|d| !d.is_empty()) {
            Some(last) => line("crashes", Level::Info, key, &[("last", last.into())], Action::Default),
            None => line("crashes", Level::Info, &format!("{key}_undated"), &[], Action::Default),
        }
    } else {
        let key = match (blue, sudden) {
            (_, 0) => "crashes.blue",
            (0, _) => "crashes.sudden",
            (1, 1) => "crashes.both_one_each",
            (1, _) => "crashes.both_one_blue",
            (_, 1) => "crashes.both_one_sudden",
            _ => "crashes.both",
        };
        // Whole days, rounded down: a log of "1 day" can hold a crash from 40 hours ago.
        let days = ("days", Param::Int(data.days.max(2).into()));
        let params: Vec<(&str, Param)> = [("blue", blue), ("sudden", sudden)].into_iter().filter(|(_, n)| *n > 1).map(|(k, n)| (k, Param::Int(n.into()))).chain([days]).collect();
        // Someone who holds the power button to turn the PC off has shutdowns like these and no fault.
        let action = if blue == 0 { "crashes.sudden.action" } else { "crashes.blue.action" };
        line("crashes", Level::KeepAnEye, key, &params, Action::Key(action))
    };
    SectionVerdict { section: SectionId::Crashes, lines: vec![l] }
}

/// A line for each adapter in use. Never a warning, and the summary leaves this section out.
pub fn network_rules(s: &Section<Network>) -> SectionVerdict {
    let problem = section_problem(SectionId::Network, Some(&s.check));
    let Some(data) = s.data.as_ref().filter(|_| problem.is_none()) else {
        return SectionVerdict { section: SectionId::Network, lines: couldnt_check(SectionId::Network, problem) };
    };
    let lines = if data.adapters.is_empty() {
        vec![line("network", Level::Info, "network.none", &[], Action::Default)]
    } else {
        data.adapters.iter().enumerate().map(|(i, a)| adapter_line(format!("net-{i}"), a)).collect()
    };
    SectionVerdict { section: SectionId::Network, lines }
}

fn adapter_line(id: String, a: &NetAdapter) -> Line {
    let mbps = a.link_mbps.filter(|m| *m > 0);
    if let Some(slow) = mbps.filter(|m| a.kind == Some(NetKind::Ethernet) && *m <= SLOW_CABLE_MBPS) {
        return line(id, Level::Info, "network.slow_cable", &[("mbps", Param::Int(slow.into()))], Action::Key("network.slow_cable.action"));
    }
    let Some(name) = a.name.as_deref().filter(|n| !n.trim().is_empty()) else {
        return line(id, Level::Fine, "network.unnamed", &[], Action::Default);
    };
    let key = match a.kind {
        Some(NetKind::Ethernet) => "network.cable",
        Some(NetKind::Wifi) => "network.wifi",
        Some(NetKind::Other) | None => "network.other",
    };
    match mbps {
        Some(mbps) => line(id, Level::Fine, key, &[("name", name.into()), ("mbps", Param::Int(mbps.into()))], Action::Default),
        None => line(id, Level::Fine, &format!("{key}_no_speed"), &[("name", name.into())], Action::Default),
    }
}

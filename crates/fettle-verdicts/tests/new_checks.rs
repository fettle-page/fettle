//! The checks added in 1.2: devices with a problem, blue screens and sudden shutdowns, the network
//! adapter. Older reports don't have them, so a missing section says nothing at all.

use fettle_facts::Facts;
use fettle_verdicts::{Level, Line, Locale, Receipt, SectionId, evaluate, fmt, render};
use serde_json::{Value, json};

fn ok(data: Value) -> Value {
    json!({ "check": { "status": "ok" }, "data": data })
}

/// A PC where everything older than 1.2 is fine, with `extra` sections added.
fn judge(extra: Value) -> Receipt {
    let mut facts = json!({
        "storage": ok(json!({ "disks": [{ "model": "Example SSD 1TB", "bus": "nvme", "media": "ssd", "nvme": { "percentage_used": 3, "critical_warning": 0 } }] })),
        "memory": ok(json!({ "modules": [{ "capacity_bytes": 17179869184u64 }] })),
        "windows": ok(json!({ "product": "Windows 11 Pro", "edition_id": "Professional", "build": 26200, "display_version": "25H2" })),
        "startup": ok(json!({ "items": [] })),
        "graphics": ok(json!({ "adapters": [{ "name": "GPU", "driver_date": "2026-09-01" }] })),
    });
    facts.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    let facts: Facts = serde_json::from_value(facts).expect("facts");
    evaluate(&facts, fmt::parse_rfc3339("2026-12-22T10:00:00Z").unwrap(), true)
}

fn section(r: &Receipt, id: SectionId) -> Vec<Line> {
    r.sections.iter().find(|s| s.section == id).map(|s| s.lines.clone()).unwrap_or_default()
}

/// The only line of a section: its level, English headline and English next step.
fn only(r: &Receipt, id: SectionId) -> (Level, String, Option<String>) {
    let lines = section(r, id);
    assert_eq!(lines.len(), 1, "{lines:?}");
    said(&lines[0])
}
fn said(l: &Line) -> (Level, String, Option<String>) {
    (l.level, render(&l.headline, Locale::En), l.action.as_ref().map(|a| render(a, Locale::En)))
}

fn devices(items: Value) -> (Level, String, Option<String>) {
    only(&judge(json!({ "devices": ok(json!({ "items": items })) })), SectionId::Devices)
}
fn crashes(blue: u32, sudden: u32, last: Option<&str>, days: u32) -> (Level, String, Option<String>) {
    let data = json!({ "blue_screens": blue, "unexpected_shutdowns": sudden, "last": last, "days": days });
    only(&judge(json!({ "crashes": ok(data) })), SectionId::Crashes)
}
fn network(adapters: Value) -> Receipt {
    judge(json!({ "network": ok(json!({ "adapters": adapters })) }))
}

#[test]
fn an_older_report_has_none_of_the_new_sections() {
    let r = judge(json!({}));
    assert_eq!(r.sections.iter().map(|s| s.section).collect::<Vec<_>>(), [SectionId::Storage, SectionId::Memory, SectionId::Windows, SectionId::Startup, SectionId::Graphics]);
    assert_eq!(r.summary.key, "summary.fine");
}

#[test]
fn the_new_sections_come_after_graphics() {
    let r = judge(json!({ "network": ok(json!({})), "crashes": ok(json!({ "days": 30 })), "devices": ok(json!({})) }));
    let order: Vec<_> = r.sections.iter().map(|s| s.section).collect();
    assert_eq!(order[order.len() - 4..], [SectionId::Graphics, SectionId::Devices, SectionId::Crashes, SectionId::Network]);
    assert_eq!(r.summary.key, "summary.fine");
}

#[test]
fn a_section_that_failed_makes_the_summary_partial_but_the_network_never_does() {
    let failed = json!({ "check": { "status": "failed", "code": "timed_out" } });
    for (key, id) in [("devices", SectionId::Devices), ("crashes", SectionId::Crashes)] {
        let r = judge(json!({ key: failed }));
        assert_eq!(only(&r, id).0, Level::CouldntCheck, "{key}");
        assert_eq!(r.summary.key, "summary.fine_partial", "{key}");
    }
    let r = judge(json!({ "network": failed }));
    assert_eq!(only(&r, SectionId::Network).0, Level::CouldntCheck);
    assert_eq!(r.summary.key, "summary.fine");
    // Nor does a working connection make up for everything else that couldn't be read.
    let fine = ok(json!({ "adapters": [{ "name": "Test NIC", "kind": "ethernet", "link_mbps": 1000 }] }));
    let facts: Facts = serde_json::from_value(json!({ "network": fine })).unwrap();
    assert_eq!(evaluate(&facts, 0, false).summary.key, "summary.partial");
}

#[test]
fn a_section_read_without_data_says_it_couldnt_check() {
    let empty = json!({ "check": { "status": "ok" } });
    let r = judge(json!({ "devices": empty, "crashes": empty, "network": empty }));
    for id in [SectionId::Devices, SectionId::Crashes, SectionId::Network] {
        assert_eq!(only(&r, id).0, Level::CouldntCheck, "{id:?}");
    }
}

#[test]
fn no_device_problems_is_fine() {
    assert_eq!(devices(json!([])), (Level::Fine, "Every device is working as Windows expects.".into(), None));
}

#[test]
fn one_device_problem_names_the_device() {
    let (level, headline, action) = devices(json!([{ "name": "PCI Simple Communications Controller", "code": 28 }]));
    assert_eq!((level, headline.as_str()), (Level::KeepAnEye, "Windows has a problem with PCI Simple Communications Controller."));
    assert_eq!(action.as_deref(), Some("Look for a driver in Windows Update, under Optional updates. If there isn't one, try the website of whoever made the PC or the device."));
}

#[test]
fn a_device_without_a_name_is_named_by_its_kind() {
    let headline = |class: Value| devices(json!([{ "class": class, "code": 10 }])).1;
    assert_eq!(headline(json!("WPD")), "Windows has a problem with a phone or camera.");
    assert_eq!(headline(json!("bluetooth")), "Windows has a problem with a Bluetooth device.");
    assert_eq!(headline(json!("PrintQueue")), "Windows has a problem with a printer.");
    assert_eq!(headline(json!("HIDClass")), "Windows has a problem with a device.");
    assert_eq!(headline(Value::Null), "Windows has a problem with a device.");
}

#[test]
fn several_device_problems_are_counted_as_problems_not_devices() {
    let (level, headline, action) = devices(json!([{ "name": "A", "code": 28 }, { "name": "B", "code": 43 }, { "class": "WPD", "code": 10 }]));
    assert_eq!((level, headline.as_str()), (Level::KeepAnEye, "Windows reports 3 different problems with devices."));
    assert!(action.is_some());
}

#[test]
fn a_device_that_only_needs_a_restart_is_a_note() {
    assert_eq!(devices(json!([{ "name": "Test Controller", "code": 14 }])), (Level::Info, "Test Controller needs a restart to finish setting up.".into(), None));
    assert_eq!(devices(json!([{ "class": "WPD", "code": 14 }])), (Level::Info, "A device needs a restart to finish setting up.".into(), None));
    assert_eq!(devices(json!([{ "name": "A", "code": 14 }, { "name": "B", "code": 14 }])), (Level::Info, "Some devices need a restart to finish setting up.".into(), None));
}

#[test]
fn a_restart_beside_a_real_problem_goes_into_the_next_step() {
    let (level, headline, action) = devices(json!([{ "name": "A", "code": 14 }, { "name": "B", "code": 28 }]));
    assert_eq!((level, headline.as_str()), (Level::KeepAnEye, "Windows has a problem with B."));
    assert!(action.unwrap().starts_with("Restart the PC first."));
}

#[test]
fn no_crashes_says_how_far_back_windows_records_go() {
    assert_eq!(crashes(0, 0, None, 30), (Level::Fine, "No blue screens or sudden shutdowns in the last 30 days.".into(), None));
    assert_eq!(crashes(0, 0, None, 7).0, Level::Fine);
    assert_eq!(crashes(0, 0, None, 6), (Level::Info, "No blue screens or sudden shutdowns, but Windows' records only cover the last 6 days.".into(), None));
    assert_eq!(crashes(0, 0, None, 1).1, "No blue screens or sudden shutdowns, but Windows' records only cover the last day.");
    assert_eq!(crashes(0, 0, None, 0).1, "No blue screens or sudden shutdowns, but Windows' records cover less than a day.");
}

#[test]
fn one_crash_is_a_note_with_its_date() {
    assert_eq!(crashes(1, 0, Some("2026-12-09"), 30), (Level::Info, "Windows recorded a blue screen on 9 December 2026.".into(), None));
    let sudden = "Windows recorded a sudden shutdown on 9 December 2026. A power cut or holding down the power button looks the same.";
    assert_eq!(crashes(0, 1, Some("2026-12-09"), 30), (Level::Info, sudden.into(), None));
    // However short the log is, and with no date to give.
    assert_eq!(crashes(1, 0, Some("2026-12-21"), 3).0, Level::Info);
    assert_eq!(crashes(1, 0, None, 30).1, "Windows recorded a blue screen in the last 30 days.");
    assert!(crashes(0, 1, None, 30).1.starts_with("Windows recorded a sudden shutdown in the last 30 days."));
}

#[test]
fn two_or_more_crashes_are_counted_with_a_next_step() {
    let many = |blue, sudden, days| {
        let (level, headline, action) = crashes(blue, sudden, Some("2026-12-09"), days);
        assert_eq!(level, Level::KeepAnEye, "{headline}");
        (headline, action.unwrap())
    };
    assert_eq!(many(3, 0, 30).0, "Windows recorded 3 blue screens in the last 30 days.");
    assert_eq!(many(0, 2, 30).0, "Windows recorded 2 sudden shutdowns in the last 30 days.");
    assert_eq!(many(2, 3, 25).0, "Windows recorded 2 blue screens and 3 sudden shutdowns in the last 25 days.");
    assert_eq!(many(2, 1, 25).0, "Windows recorded 2 blue screens and 1 sudden shutdown in the last 25 days.");
    assert_eq!(many(1, 2, 25).0, "Windows recorded 1 blue screen and 2 sudden shutdowns in the last 25 days.");
    assert_eq!(many(1, 1, 25).0, "Windows recorded 1 blue screen and 1 sudden shutdown in the last 25 days.");
    assert!(many(3, 0, 30).1.starts_with("Back up anything important"));
    // Shutdowns alone can be someone holding the power button, so the step says when it applies.
    assert!(many(0, 2, 30).1.starts_with("If it wasn't a power cut"));
    // Whole days are rounded down: a log of "1 day" can hold a crash from 40 hours ago.
    assert!(many(2, 0, 0).0.ends_with("in the last 2 days."));
    assert!(many(2, 0, 1).0.ends_with("in the last 2 days."));
}

#[test]
fn a_slow_cable_is_a_note_that_says_what_to_try() {
    let r = network(json!([{ "name": "Test NIC", "kind": "ethernet", "link_mbps": 100 }]));
    let (level, headline, action) = only(&r, SectionId::Network);
    assert_eq!((level, headline.as_str()), (Level::Info, "Your cable connection runs at 100 Mb/s. The cable, the router or the adapter may be the limit."));
    assert_eq!(action.as_deref(), Some("Try another cable first."));
    // A note never reaches the summary's steps.
    assert_eq!((r.summary.key.as_str(), r.summary.actions.len()), ("summary.fine", 0));
    assert_eq!(only(&network(json!([{ "name": "Test NIC", "kind": "ethernet", "link_mbps": 101 }])), SectionId::Network).0, Level::Fine);
}

#[test]
fn a_connection_says_its_adapter_and_speed() {
    let fine = |adapter: Value| {
        let (level, headline, action) = only(&network(json!([adapter])), SectionId::Network);
        assert_eq!((level, action), (Level::Fine, None), "{headline}");
        headline
    };
    assert_eq!(fine(json!({ "name": "Test NIC", "kind": "ethernet", "link_mbps": 2500 })), "Test NIC is connected by cable at 2500 Mb/s.");
    assert_eq!(fine(json!({ "name": "Test NIC", "kind": "ethernet" })), "Test NIC is connected by cable.");
    // Wi-Fi changes from moment to moment, and is never too slow for a note.
    assert_eq!(fine(json!({ "name": "Test Wi-Fi", "kind": "wifi", "link_mbps": 54 })), "Test Wi-Fi is connected to Wi-Fi, at 54 Mb/s right now.");
    assert_eq!(fine(json!({ "name": "Test Wi-Fi", "kind": "wifi", "link_mbps": 0 })), "Test Wi-Fi is connected to Wi-Fi.");
    assert_eq!(fine(json!({ "name": "Test Modem", "kind": "other", "link_mbps": 50 })), "Test Modem is connected at 50 Mb/s.");
    assert_eq!(fine(json!({ "name": "Test Modem" })), "Test Modem is connected.");
    assert_eq!(fine(json!({ "kind": "wifi", "link_mbps": 300 })), "A network adapter is connected.");
}

#[test]
fn every_connected_adapter_has_its_own_line() {
    let r = network(json!([{ "name": "Test NIC", "kind": "ethernet", "link_mbps": 100 }, { "name": "Test Wi-Fi", "kind": "wifi", "link_mbps": 867 }]));
    let lines = section(&r, SectionId::Network);
    assert_eq!(lines.iter().map(|l| (l.id.as_str(), l.level)).collect::<Vec<_>>(), [("net-0", Level::Info), ("net-1", Level::Fine)]);
}

#[test]
fn nothing_connected_is_a_note() {
    assert_eq!(only(&network(json!([])), SectionId::Network), (Level::Info, "No network connection right now.".into(), None));
}

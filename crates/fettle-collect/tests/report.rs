//! Raw sources to the finished report: envelope, mapping and the privacy pass together.

use fettle_collect::dump::Dump;
use fettle_collect::{Raw, build_report};
use fettle_facts::redact::Redactor;
use fettle_facts::{CheckCode, CheckStatus, Crashes, Firmware, NetAdapter, NetKind, Report, SCHEMA_VERSION};

fn dump() -> Dump {
    Dump::from_json(include_str!("dumps/dev-workstation-user-1791282600.json")).unwrap()
}

fn build(raw: &Raw, d: &Dump) -> Report {
    let redactor = Redactor::new(["jdoe"], "DESKTOP-ABC");
    build_report(raw, d.collected_at(), d.elevated, &redactor, "0.1.0")
}

#[test]
fn the_envelope_is_filled_in() {
    let d = dump();
    let report = build(&d.sources, &d);
    assert_eq!(report.schema_version, SCHEMA_VERSION);
    assert_eq!(report.app_version, "0.1.0");
    assert!(!report.elevated);
    // 1791282600 = 2026-10-06T10:30:00Z
    assert_eq!(report.collected_at, "2026-10-06T10:30:00Z");
}

#[test]
fn names_are_hidden_and_startup_names_cleaned() {
    let d = dump();
    let mut raw = d.sources.clone();
    let memory = raw.get_mut("memory_modules").unwrap();
    memory.ok = false;
    memory.data = None;
    memory.error = Some(r"WMI on DESKTOP-ABC as jdoe failed: C:\Users\jdoe\x".into());
    let report = build(&raw, &d);
    // The error's text stays on the PC: the report only says what kind of error it was.
    assert!(!serde_json::to_string(&report).unwrap().contains("WMI on"));
    let check = report.facts.memory.unwrap().check;
    assert_eq!((check.status, check.code, check.detail), (CheckStatus::Failed, Some(CheckCode::Other), None));
    let names: Vec<String> = report.facts.startup.unwrap().data.unwrap().items.into_iter().filter_map(|i| i.name).collect();
    assert!(names.iter().any(|n| n == "Microsoft Edge"), "{names:?}");
    assert!(!names.iter().any(|n| n.contains("AutoLaunch_")), "{names:?}");
}

/// The dumps for the 1.2 checks hold personal names, connection names and instance IDs, all in the
/// sources' raw rows; none of it reaches the report.
#[test]
fn the_1_2_sections_say_what_was_found_and_nothing_private() {
    let laptop = Dump::from_json(include_str!("dumps/checks-laptop-user-1791800000.json")).unwrap().report();
    let desktop = Dump::from_json(include_str!("dumps/checks-desktop-user-1791800300.json")).unwrap().report();
    for report in [&laptop, &desktop] {
        let json = serde_json::to_string(report).unwrap();
        for private in ["Jane", "FAKE", "FA4E", "VEN_", "VID_", "PCI\\", "USB\\"] {
            assert!(!json.contains(private), "{private}: {json}");
        }
    }

    let (l, d) = (laptop.facts, desktop.facts);
    let items = l.devices.unwrap().data.unwrap().items;
    let items: Vec<_> = items.iter().map(|i| (i.name.as_deref(), i.class.as_deref(), i.code)).collect();
    assert_eq!(items, [(Some("PCI Simple Communications Controller"), None, 28), (None, Some("WPD"), 10)]);
    let system = l.system.unwrap().data.unwrap();
    assert_eq!((system.maker.as_deref(), system.model.as_deref(), system.firmware), (Some("LENOVO"), Some("ThinkPad Test 14 Gen 1"), Some(Firmware::Uefi)));
    let adapters = l.network.unwrap().data.unwrap().adapters;
    assert_eq!(adapters, [NetAdapter { name: Some("Intel Wi-Fi 6 AX201 160MHz".into()), kind: Some(NetKind::Wifi), link_mbps: Some(867) }]);
    assert_eq!(l.crashes.unwrap().data.unwrap(), Crashes { days: 30, ..Default::default() });

    assert_eq!(d.devices.unwrap().data.unwrap().items, []);
    assert_eq!(d.crashes.unwrap().data.unwrap(), Crashes { blue_screens: 2, unexpected_shutdowns: 1, last: Some("2026-10-09".into()), days: 25 });
    let adapters = d.network.unwrap().data.unwrap().adapters;
    assert_eq!(adapters, [NetAdapter { name: Some("Realtek PCIe 2.5GbE Family Controller".into()), kind: Some(NetKind::Ethernet), link_mbps: Some(100) }]);
}

#[test]
fn the_report_round_trips_as_json() {
    let d = dump();
    let report = build(&d.sources, &d);
    let back: Report = serde_json::from_str(&serde_json::to_string(&report).unwrap()).unwrap();
    assert_eq!(back, report);
}

/// The dump with values no PC should send: impossible dates in every date the scan reads, and a
/// memory size too big for a JSON number to carry exactly.
fn hostile() -> (Dump, Raw) {
    let d = dump();
    let mut raw = d.sources.clone();
    let mut set = |source: &str, key: &str, value: serde_json::Value| {
        let rows = raw.get_mut(source).and_then(|s| s.data.as_mut()).and_then(|v| v.as_array_mut()).unwrap_or_else(|| panic!("no rows in {source}"));
        for row in rows {
            row[key] = value.clone();
        }
    };
    set("bios", "ReleaseDate", "20260000000000.000000+000".into());
    set("video_controllers", "DriverDate", "20261345000000.000000+000".into());
    set("os", "LastBootUpTime", "20261006256100.000000+000".into());
    set("hotfixes", "InstalledOn", "29/9/2026".into());
    set("memory_modules", "Capacity", (1u64 << 60).into());
    (d, raw)
}

const HOSTILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/hostile.report.json");

/// Whatever a PC sends, the report it makes passes the schema the share server checks uploads
/// against: packages/report-schema/test/hostile-report.test.ts parses this file. To rewrite it, run
/// this test with FETTLE_REGEN_GOLDENS=1.
#[test]
fn a_report_from_impossible_values_still_fits_the_schema() {
    let (d, raw) = hostile();
    let report = build(&raw, &d);
    let w = report.facts.windows.as_ref().and_then(|s| s.data.as_ref()).unwrap();
    assert_eq!((w.last_update_installed.as_deref(), w.uptime_seconds), (None, None));
    assert_eq!(report.facts.system.as_ref().and_then(|s| s.data.as_ref()).unwrap().bios_date, None);
    assert!(report.facts.graphics.as_ref().and_then(|s| s.data.as_ref()).unwrap().adapters.iter().all(|a| a.driver_date.is_none()));
    assert!(report.facts.memory.as_ref().and_then(|s| s.data.as_ref()).unwrap().modules.iter().all(|m| m.capacity_bytes.is_none()));

    let json = serde_json::to_value(&report).unwrap();
    if std::env::var_os("FETTLE_REGEN_GOLDENS").is_some() {
        std::fs::write(HOSTILE, format!("{}\n", serde_json::to_string_pretty(&json).unwrap())).unwrap();
    }
    let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(HOSTILE).expect("run with FETTLE_REGEN_GOLDENS=1 once")).unwrap();
    assert_eq!(saved, json, "rewrite with FETTLE_REGEN_GOLDENS=1");
}

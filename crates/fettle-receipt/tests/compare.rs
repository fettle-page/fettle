//! Two checks of the same PC side by side: only what changed, each change marked better, worse or
//! neither. The verdict lines come from the real engine (`receipt_for`), so they match the receipts.

use fettle_facts::Report;
use fettle_receipt::{Change, CompareRow, Comparison, Zone, compare, compare_markdown};
use fettle_verdicts::{Locale, SectionId};
use serde_json::{Value, json};

/// A made-up desktop: one NVMe SSD, two memory sticks, `startup` startup apps, one graphics card.
fn base(collected_at: &str, startup: usize) -> Value {
    let items: Vec<Value> = (0..startup).map(|i| json!({ "name": format!("Example App {i}"), "location": "run_key", "enabled": true })).collect();
    let stick = |locator: &str| json!({ "capacity_bytes": 17179869184u64, "speed_mts": 6000, "configured_speed_mts": 6000, "kind": "ddr5", "form_factor": "dimm", "bank_label": "P0 CHANNEL A", "device_locator": locator });
    json!({
        "schema_version": 1, "app_version": "1.1.0", "collected_at": collected_at, "elevated": true,
        "facts": {
            "system": { "check": { "status": "ok" }, "data": { "cpu_name": "Example CPU 1000", "board": "Example Boards Ltd. EX-B650 TEST", "bios_version": "TEST-1.00", "chassis": "desktop" } },
            "storage": { "check": { "status": "ok" }, "data": {
                "disks": [{ "model": "Example SSD 1TB", "bus": "nvme", "media": "ssd", "size_bytes": 1000204886016u64,
                    "nvme": { "percentage_used": 3, "temperature_c": 41, "power_on_hours": 1200, "media_errors": 0, "critical_warning": 0, "available_spare_pct": 100, "available_spare_threshold_pct": 10 } }],
                "volumes": [{ "letter": "C:", "size_bytes": 1000000000000u64, "free_bytes": 400000000000u64, "bus": "nvme" }]
            } },
            "battery": { "check": { "status": "not_present" } },
            "memory": { "check": { "status": "ok" }, "data": { "modules": [stick("DIMM 0"), stick("DIMM 1")], "slots_total": 4 } },
            "windows": { "check": { "status": "ok" }, "data": { "product": "Windows 11 Pro", "edition_id": "Professional", "build": 26200, "ubr": 7000, "display_version": "25H2", "uptime_seconds": 3600, "last_update_installed": "2026-10-20", "secure_boot": true, "tpm": { "present": true, "spec_version": "2.0, 0, 1.59" } } },
            "startup": { "check": { "status": "ok" }, "data": { "items": items } },
            "graphics": { "check": { "status": "ok" }, "data": { "adapters": [{ "name": "Example Graphics 100", "vram_bytes": 8589934592u64, "driver_version": "31.0.101.1000", "driver_date": "2026-09-01" }] } }
        }
    })
}

fn report(v: Value) -> Report {
    serde_json::from_value(v).expect("report")
}

const BEFORE: &str = "2026-11-01T09:00:00Z";
const AFTER: &str = "2026-11-03T17:30:00Z";

fn group(c: &Comparison, section: SectionId) -> Vec<CompareRow> {
    c.groups.iter().find(|g| g.section == section).map(|g| g.rows.clone()).unwrap_or_default()
}

fn en(a: &Report, b: &Report) -> Comparison {
    compare(a, b, Locale::En, |_| Zone::Utc).expect("comparison")
}

#[test]
fn fewer_startup_apps_is_better() {
    let c = en(&report(base(BEFORE, 41)), &report(base(AFTER, 9)));
    let rows = group(&c, SectionId::Startup);
    let count = rows.iter().find(|r| r.before == "41").unwrap_or_else(|| panic!("{rows:?}"));
    assert_eq!((count.after.as_str(), count.change), ("9", Change::Better));
    // The verdict line moved from "keep an eye" to fine too.
    let verdict = rows.iter().find(|r| r.before == "Keep an eye on it").unwrap_or_else(|| panic!("{rows:?}"));
    assert_eq!((verdict.after.as_str(), verdict.change), ("Fine", Change::Better));
    assert_eq!(c.nothing_changed, None);
    assert_eq!((c.before.as_str(), c.after.as_str()), ("01/11/2026 09:00 UTC", "03/11/2026 17:30 UTC"));
}

#[test]
fn a_disk_wearing_more_is_worse() {
    let before = base(BEFORE, 5);
    let mut after = base(AFTER, 5);
    after["facts"]["storage"]["data"]["disks"][0]["nvme"]["percentage_used"] = json!(12);
    let c = en(&report(before), &report(after));
    let rows = group(&c, SectionId::Storage);
    let wear = rows.iter().find(|r| r.label.contains("Wear")).unwrap_or_else(|| panic!("{rows:?}"));
    assert!(wear.label.contains("Example SSD 1TB"), "{wear:?}");
    assert_eq!((wear.before.as_str(), wear.after.as_str(), wear.change), ("3%", "12%", Change::Worse));
}

#[test]
fn a_new_act_soon_line_is_worse_and_a_resolved_one_better() {
    let fine = base(BEFORE, 5);
    let mut warned = base(AFTER, 5);
    warned["facts"]["storage"]["data"]["disks"][0]["nvme"]["critical_warning"] = json!(1);
    let c = en(&report(fine.clone()), &report(warned.clone()));
    let rows = group(&c, SectionId::Storage);
    let new = rows.iter().find(|r| r.after == "Act soon").unwrap_or_else(|| panic!("{rows:?}"));
    assert_eq!((new.before.as_str(), new.change), ("—", Change::Worse));

    // The other way round in time: the warning was there before and is gone now.
    warned["collected_at"] = json!(BEFORE);
    let mut fixed = fine;
    fixed["collected_at"] = json!(AFTER);
    let c = en(&report(warned), &report(fixed));
    let rows = group(&c, SectionId::Storage);
    let gone = rows.iter().find(|r| r.before == "Act soon").unwrap_or_else(|| panic!("{rows:?}"));
    assert_eq!((gone.after.as_str(), gone.change), ("—", Change::Better));
}

#[test]
fn more_free_space_and_memory_are_better() {
    let before = base(BEFORE, 5);
    let mut after = base(AFTER, 5);
    after["facts"]["storage"]["data"]["volumes"][0]["free_bytes"] = json!(600000000000u64);
    let mut sticks = after["facts"]["memory"]["data"]["modules"].as_array().unwrap().clone();
    sticks.extend(sticks.clone());
    after["facts"]["memory"]["data"]["modules"] = json!(sticks);
    let c = en(&report(before), &report(after));
    let free = group(&c, SectionId::Storage).into_iter().find(|r| r.label.contains("C:")).expect("free space row");
    assert_eq!((free.before.as_str(), free.after.as_str(), free.change), ("400 GB of 1 TB (40%)", "600 GB of 1 TB (60%)", Change::Better));
    let memory = group(&c, SectionId::Memory);
    let total = memory.iter().find(|r| r.before == "32 GB").unwrap_or_else(|| panic!("{memory:?}"));
    assert_eq!((total.after.as_str(), total.change), ("64 GB", Change::Better));
    let sticks = memory.iter().find(|r| r.before == "2").unwrap_or_else(|| panic!("{memory:?}"));
    assert_eq!((sticks.after.as_str(), sticks.change), ("4", Change::Neutral));
}

#[test]
fn a_newer_graphics_driver_is_better_and_a_new_windows_build_neutral() {
    let before = base(BEFORE, 5);
    let mut after = base(AFTER, 5);
    after["facts"]["graphics"]["data"]["adapters"][0]["driver_version"] = json!("31.0.101.2000");
    after["facts"]["graphics"]["data"]["adapters"][0]["driver_date"] = json!("2026-10-15");
    after["facts"]["windows"]["data"]["ubr"] = json!(7100);
    after["facts"]["windows"]["data"]["uptime_seconds"] = json!(3 * 86400);
    let c = en(&report(before), &report(after));
    let graphics = group(&c, SectionId::Graphics);
    let date = graphics.iter().find(|r| r.after == "15 Oct 2026").unwrap_or_else(|| panic!("{graphics:?}"));
    assert_eq!((date.before.as_str(), date.change), ("1 Sept 2026", Change::Better));
    assert!(graphics.iter().any(|r| r.after == "31.0.101.2000" && r.label.contains("Example Graphics 100")), "{graphics:?}");
    let windows = group(&c, SectionId::Windows);
    // The build changed; time since restart is never compared.
    assert_eq!(windows.len(), 1, "{windows:?}");
    assert_eq!((windows[0].before.as_str(), windows[0].after.as_str(), windows[0].change), ("26200.7000", "26200.7100", Change::Neutral));
}

#[test]
fn identical_checks_say_nothing_changed() {
    let c = en(&report(base(BEFORE, 5)), &report(base(AFTER, 5)));
    assert_eq!(c.groups, vec![]);
    assert_eq!(c.nothing_changed.as_deref(), Some("Nothing changed between these two checks."));
    assert_eq!(c.different_pc, None);
}

#[test]
fn a_different_board_looks_like_a_different_pc() {
    let before = base(BEFORE, 5);
    let mut after = base(AFTER, 5);
    after["facts"]["system"]["data"]["board"] = json!("Example Boards Ltd. EX-Z790 OTHER");
    let c = en(&report(before), &report(after));
    assert_eq!(c.different_pc.as_deref(), Some("These two checks look like they're from different PCs."));
}

#[test]
fn the_order_of_the_arguments_does_not_matter() {
    let a = report(base(BEFORE, 41));
    let b = report(base(AFTER, 9));
    assert_eq!(en(&a, &b), en(&b, &a));
}

#[test]
fn a_bad_scan_time_is_refused() {
    let mut bad = base(BEFORE, 5);
    bad["collected_at"] = json!("garbage");
    assert!(compare(&report(bad), &report(base(AFTER, 5)), Locale::En, |_| Zone::Utc).is_err());
}

#[test]
fn italian_uses_italian_words() {
    let c = compare(&report(base(BEFORE, 41)), &report(base(AFTER, 9)), Locale::It, |_| Zone::Utc).expect("comparison");
    assert_eq!((c.labels.title.as_str(), c.labels.before.as_str(), c.labels.after.as_str()), ("Prima e dopo", "Prima", "Dopo"));
    let startup = c.groups.iter().find(|g| g.section == SectionId::Startup).expect("startup");
    assert_eq!(startup.title, "Avvio");
    assert!(startup.rows.iter().any(|r| r.before == "Da tenere d'occhio" && r.after == "A posto"), "{:?}", startup.rows);
    let same = compare(&report(base(BEFORE, 5)), &report(base(AFTER, 5)), Locale::It, |_| Zone::Utc).expect("comparison");
    assert_eq!(same.nothing_changed.as_deref(), Some("Non è cambiato niente tra questi due controlli."));
}

#[test]
fn changes_serialize_in_lowercase() {
    assert_eq!(serde_json::to_value([Change::Better, Change::Worse, Change::Neutral]).unwrap(), json!(["better", "worse", "neutral"]));
}

/// A made-up hard drive on SATA; `smart` is what a Deep check reads (a Quick check reads none).
fn sata_disk(smart: Option<Value>) -> Value {
    let mut d = json!({ "model": "Example HDD 2TB", "bus": "sata", "media": "hdd", "size_bytes": 2000398934016u64 });
    if let Some(s) = smart {
        d["smart"] = s;
    }
    d
}

#[test]
fn what_one_check_couldnt_check_is_neither_better_nor_worse() {
    // A Deep check finds pending sectors; the Quick check after it can't read the drive's health.
    let mut deep = base(BEFORE, 5);
    deep["facts"]["storage"]["data"]["disks"] = json!([sata_disk(Some(json!({ "pending_sectors": 3, "reallocated_sectors": 0, "offline_uncorrectable": 0 })))]);
    let mut quick = base(AFTER, 5);
    quick["elevated"] = json!(false);
    quick["facts"]["storage"]["data"]["disks"] = json!([sata_disk(None)]);
    let c = en(&report(deep.clone()), &report(quick));
    let rows = group(&c, SectionId::Storage);
    let gone = rows.iter().find(|r| r.before == "Act soon").unwrap_or_else(|| panic!("{rows:?}"));
    assert_eq!(gone.change, Change::Neutral, "{rows:?}");
    let unchecked = rows.iter().find(|r| r.after == "Couldn't check").unwrap_or_else(|| panic!("{rows:?}"));
    assert_eq!(unchecked.change, Change::Neutral, "{rows:?}");

    // Nor when the whole section couldn't be read the second time.
    let mut failed = base(AFTER, 5);
    failed["facts"]["storage"] = json!({ "check": { "status": "failed" } });
    let rows = group(&en(&report(deep), &report(failed)), SectionId::Storage);
    assert!(rows.iter().all(|r| r.change == Change::Neutral), "{rows:?}");
    assert!(rows.iter().any(|r| r.before == "Act soon"), "{rows:?}");
}

#[test]
fn disks_and_graphics_cards_pair_by_what_they_are_not_where_windows_lists_them() {
    // The SSD wears the same both times; the hard drive was swapped for a new SSD, and Windows now
    // lists the new one first. The two graphics cards swapped places too.
    let worn = json!({ "model": "Example SSD 1TB", "bus": "nvme", "media": "ssd", "size_bytes": 1000204886016u64,
        "nvme": { "percentage_used": 85, "temperature_c": 41, "media_errors": 0, "critical_warning": 0, "available_spare_pct": 100, "available_spare_threshold_pct": 10 } });
    let new = json!({ "model": "Example SSD 2TB", "bus": "sata", "media": "ssd", "size_bytes": 2000398934016u64, "smart": { "reallocated_sectors": 0, "pending_sectors": 0, "offline_uncorrectable": 0 } });
    let old_driver = json!({ "name": "Example Graphics 100", "driver_version": "31.0.101.1000", "driver_date": "2024-01-01" });
    let fine_driver = json!({ "name": "Example Graphics 200", "driver_version": "32.0.15.1000", "driver_date": "2026-09-01" });
    let mut before = base(BEFORE, 5);
    before["facts"]["storage"]["data"]["disks"] = json!([worn, sata_disk(Some(json!({ "pending_sectors": 0, "reallocated_sectors": 0, "offline_uncorrectable": 0 })))]);
    before["facts"]["graphics"]["data"]["adapters"] = json!([old_driver, fine_driver]);
    let mut after = base(AFTER, 5);
    after["facts"]["storage"]["data"]["disks"] = json!([new, worn]);
    after["facts"]["graphics"]["data"]["adapters"] = json!([fine_driver, old_driver]);
    let c = en(&report(before), &report(after));
    let storage = group(&c, SectionId::Storage);
    assert!(!storage.iter().any(|r| r.before == "Keep an eye on it" || r.after == "Keep an eye on it"), "the worn SSD didn't change: {storage:?}");
    assert_eq!(group(&c, SectionId::Graphics), vec![], "neither card changed");
}

#[test]
fn each_check_keeps_the_time_offset_of_its_own_day() {
    // Rome: +2 in summer, +1 from the last Sunday of October.
    let winter_from = fettle_verdicts::fmt::parse_rfc3339("2026-10-25T01:00:00Z").unwrap();
    let rome = |at: i64| Zone::Offset(if at < winter_from { 120 } else { 60 });
    let c = compare(&report(base("2026-08-01T09:00:00Z", 5)), &report(base(AFTER, 5)), Locale::En, rome).expect("comparison");
    assert_eq!((c.before.as_str(), c.after.as_str()), ("01/08/2026 11:00", "03/11/2026 18:30"));
}

#[test]
fn the_text_copy_lists_each_change() {
    let c = en(&report(base(BEFORE, 41)), &report(base(AFTER, 9)));
    let md = compare_markdown(&c);
    assert!(md.starts_with("**Fettle** · Before and after"), "{md}");
    assert!(md.contains("01/11/2026 09:00 UTC") && md.contains("03/11/2026 17:30 UTC"), "{md}");
    assert!(md.contains("41 → 9 (better)"), "{md}");
    let same = compare_markdown(&en(&report(base(BEFORE, 5)), &report(base(AFTER, 5))));
    assert!(same.contains("Nothing changed between these two checks."), "{same}");
}

/// `base` with the sections added in 1.2.
fn with_new_checks(collected_at: &str, devices: Value, crashes: Value, adapters: Value) -> Value {
    let mut v = base(collected_at, 5);
    let ok = |data: Value| json!({ "check": { "status": "ok" }, "data": data });
    v["facts"]["devices"] = ok(json!({ "items": devices }));
    v["facts"]["crashes"] = ok(crashes);
    v["facts"]["network"] = ok(json!({ "adapters": adapters }));
    v
}
fn crash_log(blue: u32, sudden: u32, days: u32) -> Value {
    json!({ "blue_screens": blue, "unexpected_shutdowns": sudden, "last": "2026-10-20", "days": days })
}
fn shown(rows: &[CompareRow]) -> Vec<(&str, &str, &str, Change)> {
    rows.iter().map(|r| (r.label.as_str(), r.before.as_str(), r.after.as_str(), r.change)).collect()
}

#[test]
fn a_repair_shows_in_the_new_checks() {
    let missing = json!([{ "name": "Test Controller", "code": 28 }, { "class": "WPD", "code": 10 }]);
    let nic = |mbps: u32| json!([{ "name": "Test NIC", "kind": "ethernet", "link_mbps": mbps }]);
    let before = report(with_new_checks(BEFORE, missing, crash_log(2, 1, 30), nic(100)));
    let after = report(with_new_checks(AFTER, json!([]), crash_log(0, 0, 30), nic(1000)));
    let c = en(&before, &after);
    assert_eq!(c.groups.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(), ["Devices", "Crashes", "Network"]);
    assert_eq!(shown(&group(&c, SectionId::Devices)), [
        ("Every device is working as Windows expects.", "Keep an eye on it", "Fine", Change::Better),
        ("Device problems", "2", "0", Change::Better),
    ]);
    assert_eq!(shown(&group(&c, SectionId::Crashes)), [
        ("No blue screens or sudden shutdowns in the last 30 days.", "Keep an eye on it", "Fine", Change::Better),
        ("Blue screens", "2", "0", Change::Better),
        ("Sudden shutdowns", "1", "0", Change::Better),
    ]);
    assert_eq!(shown(&group(&c, SectionId::Network)), [
        ("Test NIC is connected by cable at 1000 Mb/s.", "Note", "Fine", Change::Neutral),
        ("Test NIC · Link speed", "100 Mb/s", "1000 Mb/s", Change::Better),
    ]);
    let it = compare(&before, &after, Locale::It, |_| Zone::Utc).expect("comparison");
    assert_eq!(it.groups.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(), ["Dispositivi", "Arresti anomali", "Rete"]);
    assert_eq!(it.groups[0].rows[1].label, "Problemi con i dispositivi");
    assert_eq!(it.groups[2].rows[1].label, "Test NIC · Velocità di collegamento");
}

#[test]
fn a_check_older_than_1_2_gives_no_rows_for_the_new_sections() {
    let new = |at| report(with_new_checks(at, json!([{ "name": "Test Controller", "code": 28 }]), crash_log(2, 1, 30), json!([])));
    for c in [en(&report(base(BEFORE, 5)), &new(AFTER)), en(&new(BEFORE), &report(base(AFTER, 5)))] {
        assert_eq!(c.groups, vec![]);
        // Not plain "nothing changed": the summaries can differ because of what only one check looked at.
        assert_eq!(c.nothing_changed.as_deref(), Some("Nothing changed in the parts both checks looked at."));
    }
}

#[test]
fn one_device_problem_swapped_for_another_still_shows() {
    let at = |when, name: &str| report(with_new_checks(when, json!([{ "name": "Same", "code": 10 }, { "name": name, "code": 28 }]), crash_log(0, 0, 30), json!([])));
    let c = en(&at(BEFORE, "Device A"), &at(AFTER, "Device B"));
    assert_eq!(shown(&group(&c, SectionId::Devices)), [("Device problems", "Device A: no driver (code 28)", "Device B: no driver (code 28)", Change::Neutral)]);
}

#[test]
fn crashes_are_only_better_or_worse_when_the_logs_can_be_compared() {
    let at = |when, blue, days| report(with_new_checks(when, json!([]), crash_log(blue, 0, days), json!([])));
    let changes = |before: (u32, u32), after: (u32, u32)| {
        let c = en(&at(BEFORE, before.0, before.1), &at(AFTER, after.0, after.1));
        group(&c, SectionId::Crashes).into_iter().map(|r| (r.label == "Blue screens", r.change)).collect::<Vec<_>>()
    };
    assert_eq!(changes((3, 20), (0, 30)), [(false, Change::Better), (true, Change::Better)]);
    assert_eq!(changes((0, 30), (3, 30)), [(false, Change::Worse), (true, Change::Worse)]);
    // The log was cleared in between: finding none now doesn't mean the PC got better.
    assert_eq!(changes((3, 30), (0, 2)), [(false, Change::Neutral)]);
    // The first log was too short to have held them.
    assert_eq!(changes((0, 2), (3, 30)), [(false, Change::Neutral), (true, Change::Neutral)]);
}

#[test]
fn wifi_speed_is_neither_better_nor_worse() {
    let at = |when, mbps: u32| report(with_new_checks(when, json!([]), crash_log(0, 0, 30), json!([{ "name": "Test Wi-Fi", "kind": "wifi", "link_mbps": mbps }])));
    let c = en(&at(BEFORE, 867), &at(AFTER, 400));
    assert_eq!(shown(&group(&c, SectionId::Network)), [("Test Wi-Fi · Link speed", "867 Mb/s", "400 Mb/s", Change::Neutral)]);
}

#[test]
fn the_maker_and_model_decide_whether_it_is_the_same_pc() {
    let at = |when, board: &str, pc: Option<(&str, &str)>| {
        let mut v = base(when, 5);
        v["facts"]["system"]["data"]["board"] = json!(board);
        if let Some((maker, model)) = pc {
            v["facts"]["system"]["data"]["maker"] = json!(maker);
            v["facts"]["system"]["data"]["model"] = json!(model);
        }
        report(v)
    };
    let different = |a: &Report, b: &Report| en(a, b).different_pc.is_some();
    let pc = Some(("Example PCs", "Tower 5"));
    // A repair can replace the board: the same maker and model is the same PC.
    assert!(!different(&at(BEFORE, "Board A", pc), &at(AFTER, "Board B", pc)));
    assert!(different(&at(BEFORE, "Board A", pc), &at(AFTER, "Board A", Some(("Example PCs", "Tower 6")))));
    // An older check has no maker or model, so the board decides.
    assert!(!different(&at(BEFORE, "Board A", None), &at(AFTER, "Board A", pc)));
    assert!(different(&at(BEFORE, "Board A", None), &at(AFTER, "Board B", pc)));
}

//! The details behind the checks added in 1.2 (devices, crashes, network), and what the THIS PC block
//! says about the PC's maker, model and boot mode.

use fettle_facts::Report;
use fettle_receipt::{DetailGroup, DetailRow, ReceiptModel, Zone, receipt_for};
use fettle_verdicts::{Locale, SectionId};
use serde_json::{Value, json};

fn model(facts: Value, locale: Locale) -> ReceiptModel {
    let report: Report = serde_json::from_value(json!({
        "schema_version": 1, "app_version": "1.2.0", "collected_at": "2026-12-22T10:00:00Z", "elevated": false, "facts": facts,
    }))
    .expect("report");
    receipt_for(&report, locale, Zone::Utc).expect("receipt").1
}
fn ok(data: Value) -> Value {
    json!({ "check": { "status": "ok" }, "data": data })
}
fn details(facts: Value, id: SectionId, locale: Locale) -> Vec<DetailGroup> {
    model(facts, locale).sections.into_iter().find(|s| s.id == id).expect("section").details
}
fn pairs(rows: &[DetailRow]) -> Vec<(&str, &str)> {
    rows.iter().map(|r| (r.label.as_str(), r.value.as_str())).collect()
}

fn device_rows(items: Value, locale: Locale) -> Vec<(String, String)> {
    let groups = details(json!({ "devices": ok(json!({ "items": items })) }), SectionId::Devices, locale);
    groups.into_iter().map(|g| (g.title.unwrap(), g.rows.into_iter().map(|r| r.value).collect::<Vec<_>>().join("|"))).collect()
}

#[test]
fn each_device_problem_has_a_plain_reason() {
    let reason = |code: u32, locale| device_rows(json!([{ "name": "Test Device", "code": code }]), locale).remove(0).1;
    for (code, en, it) in [
        (28, "no driver (code 28)", "driver mancante (codice 28)"),
        (10, "can't start (code 10)", "non si avvia (codice 10)"),
        (43, "stopped by Windows (code 43)", "fermato da Windows (codice 43)"),
        (14, "needs a restart (code 14)", "serve un riavvio (codice 14)"),
        (31, "driver problem (code 31)", "problema con il driver (codice 31)"),
        (32, "driver problem (code 32)", "problema con il driver (codice 32)"),
        (37, "driver problem (code 37)", "problema con il driver (codice 37)"),
        (39, "driver problem (code 39)", "problema con il driver (codice 39)"),
        (52, "unsigned driver (code 52)", "driver senza firma digitale (codice 52)"),
        (12, "code 12", "codice 12"),
    ] {
        assert_eq!((reason(code, Locale::En).as_str(), reason(code, Locale::It).as_str()), (en, it));
    }
}

#[test]
fn a_nameless_device_shows_its_kind_in_plain_words() {
    let kind = |class: Value, locale| device_rows(json!([{ "class": class, "code": 10 }]), locale).remove(0).0;
    assert_eq!((kind(json!("WPD"), Locale::En).as_str(), kind(json!("wpd"), Locale::It).as_str()), ("Phone or camera", "Telefono o fotocamera"));
    assert_eq!((kind(json!("Net"), Locale::En).as_str(), kind(json!("Net"), Locale::It).as_str()), ("Network adapter", "Scheda di rete"));
    assert_eq!(kind(json!("HIDClass"), Locale::En), "Input device");
    // Windows' own code for a class nobody knows is never shown.
    for class in [json!("SomeVendorClass"), json!(""), Value::Null] {
        assert_eq!((kind(class.clone(), Locale::En).as_str(), kind(class, Locale::It).as_str()), ("Unnamed device", "Dispositivo senza nome"));
    }
}

#[test]
fn crash_details_count_each_kind_and_say_what_the_log_covers() {
    let rows = |data: Value, locale| details(json!({ "crashes": ok(data) }), SectionId::Crashes, locale).remove(0).rows;
    let some = json!({ "blue_screens": 2, "unexpected_shutdowns": 1, "last": "2026-12-09", "days": 25 });
    assert_eq!(pairs(&rows(some.clone(), Locale::En)), [("Blue screens", "2"), ("Sudden shutdowns", "1"), ("Last one", "9 Dec 2026"), ("Period covered", "25 days")]);
    assert_eq!(pairs(&rows(some, Locale::It)), [("Schermate blu", "2"), ("Spegnimenti improvvisi", "1"), ("Ultima volta", "9 dic 2026"), ("Periodo coperto", "25 giorni")]);
    let period = |days: u32| rows(json!({ "days": days }), Locale::En).pop().unwrap().value;
    assert_eq!((period(1).as_str(), period(0).as_str()), ("1 day", "under a day"));
}

#[test]
fn network_details_name_the_adapter_its_type_and_its_speed() {
    let adapters = json!([
        { "name": "Test NIC", "kind": "ethernet", "link_mbps": 1000 },
        { "name": "Test Wi-Fi", "kind": "wifi", "link_mbps": 867 },
        { "name": "Test Modem", "kind": "other" },
    ]);
    let groups = details(json!({ "network": ok(json!({ "adapters": adapters })) }), SectionId::Network, Locale::En);
    let shown: Vec<_> = groups.iter().map(|g| (g.title.as_deref().unwrap(), pairs(&g.rows))).collect();
    assert_eq!(shown, [
        ("Test NIC", vec![("Type", "cable (Ethernet)"), ("Link speed", "1000 Mb/s")]),
        ("Test Wi-Fi", vec![("Type", "Wi-Fi"), ("Link speed", "867 Mb/s")]),
        ("Test Modem", vec![("Type", "other")]),
    ]);
}

fn machine(system: Value) -> Vec<(String, String)> {
    model(json!({ "system": ok(system) }), Locale::En).machine.into_iter().map(|r| (r.label, r.value)).collect()
}
fn pc(maker: &str, name: &str, board: &str) -> Option<String> {
    let rows = machine(json!({ "cpu_name": "Example CPU 1000", "maker": maker, "model": name, "board": board }));
    let at = rows.iter().position(|(label, _)| label == "PC")?;
    assert_eq!(at, 0, "the PC comes first");
    Some(rows[0].1.clone())
}

#[test]
fn the_pc_row_names_the_maker_and_model_unless_the_board_does() {
    assert_eq!(pc("LENOVO", "ThinkPad Test 14", "LENOVO 20ZZTEST00").as_deref(), Some("LENOVO ThinkPad Test 14"));
    // HP writes its name in the model too.
    assert_eq!(pc("HP", "HP Test Book 840", "HP 8ABC").as_deref(), Some("HP Test Book 840"));
    // Custom-built PCs report the board as the model.
    assert_eq!(pc("Example Boards Ltd.", "EX-B650 TEST", "Example Boards Ltd. EX-B650 TEST"), None);
    assert_eq!(pc("Example Boards Ltd.", "EX-7E59", "Example Boards Ltd. TEST WIFI (EX-7E59)"), None);
    assert_eq!(pc("Example", "EX-B650 test", "ExampleTeK Inc. EX-B650 TEST"), None);
    // A shop's own name on it is worth showing.
    assert_eq!(pc("Shop PCs", "EX-B650", "Example Boards Ltd. EX-B650").as_deref(), Some("Shop PCs EX-B650"));
    // The maker alone says little.
    assert_eq!(machine(json!({ "maker": "Example Laptops" })), []);
}

#[test]
fn the_bios_row_says_how_windows_started() {
    let bios = |system: Value| machine(system).into_iter().find(|(l, _)| l == "BIOS").map(|(_, v)| v);
    assert_eq!(bios(json!({ "bios_version": "F8a", "bios_date": "2026-09-23", "firmware": "uefi" })).as_deref(), Some("F8a · 23 Sept 2026 · UEFI"));
    assert_eq!(bios(json!({ "bios_version": "F8a", "firmware": "legacy" })).as_deref(), Some("F8a · Legacy"));
    assert_eq!(bios(json!({ "bios_version": "F8a" })).as_deref(), Some("F8a"));
}

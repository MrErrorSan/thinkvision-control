//! CapabilitiesParserTests and ProfileStoreTests, plus the v2 profile fields.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::display::{Connection, DisplayInfo};
use crate::fake::P32P20_CAPABILITIES;
use crate::mccs::{self, MonitorCapabilities};
use crate::profile::{ControlDefinition, ControlKind, Group, ProfileStore, SafetyClass, Section};

use super::TempDir;

fn caps() -> MonitorCapabilities {
    mccs::parse(P32P20_CAPABILITIES).unwrap()
}

#[test]
fn parses_real_p32p20_string() {
    let caps = caps();

    assert_eq!(caps.model, "ThinkVision P32p-20");
    assert_eq!(caps.vcp[&0x60], Some(vec![0x11, 0x0F, 0x31]));
    assert_eq!(caps.vcp[&0x10], None);
    assert_eq!(caps.vcp[&0xCA], Some(vec![0x01, 0x02]));
    assert_eq!(caps.vcp[&0xC6].as_ref().unwrap().len(), 17);
    assert!(caps.supports(0xFA));
    assert!(caps.allows_value(0x60, 0x31));
    assert!(!caps.allows_value(0x60, 0x13));
    assert!(caps.allows_value(0x10, 87));
    assert!(!caps.allows_value(0x60, 0x111));
    assert_eq!(caps.firmware().as_deref(), Some("LB1.2"));
    assert!(caps.warnings.is_empty(), "{:?}", caps.warnings);
    assert!(caps.writable.is_empty());
}

#[test]
fn parses_tokens_without_spaces() {
    let caps = mccs::parse("(vcp(0210(01 02)12 60(0F11)))").unwrap();

    assert_eq!(caps.vcp.keys().copied().collect::<Vec<_>>(), [0x02, 0x10, 0x12, 0x60]);
    assert_eq!(caps.vcp[&0x60], Some(vec![0x0F, 0x11]));
}

#[test]
fn missing_vcp_section_is_an_error_and_bad_syntax_is_skipped() {
    assert!(mccs::parse("(prot(monitor)type(LCD))").is_err());
    let unclosed = mccs::parse("(vcp(10 12(01)").unwrap();
    assert_eq!((codes(&unclosed), unclosed.warnings.len()), (vec![0x10, 0x12], 1));
    let bad = mccs::parse("(vcp(10 1G))").unwrap();
    assert_eq!((codes(&bad), bad.warnings.len()), (vec![0x10], 1));
    assert!(mccs::parse("(vcp(1G))").is_err());
    // "vcp(" inside another name or nested deeper doesn't count.
    assert!(mccs::parse("(xvcp(10))").is_err());
    assert!(mccs::parse("(a(b(vcp(10))))").is_err());
}

/// Newer HP monitors list codes inside codes. One list the app can't read must not cost the monitor its other controls.
#[test]
fn an_unreadable_list_only_loses_its_own_code() {
    let caps = mccs::parse("(prot(monitor)vcp(10 12 60(0F 11) DC(00(01)(02) 04) E9(1G 2) CC(02 03)))").unwrap();
    assert_eq!(codes(&caps), [0x10, 0x12, 0x60, 0xCC]);
    assert_eq!(mccs::parse("(vcp(vcp(10 60(01 11))))").unwrap().vcp[&0x60], Some(vec![0x01, 0x11]));
}

/// The P40w-20 nests a list inside F7 and lists 0x60 twice.
const P40W20_CAPABILITIES: &str = concat!(
    "(prot(monitor)type(LCD)model(P40w-20)cmds(01 02 03 07 0C E3 F3)vcp(02 04 05 08 10 12 14(01 05 06 08 0B) 16 18 ",
    "1A 52 60(0F 11 12 1B 31 FF) 62 6C 6E 70 86(01 02 05 0B) 87 8D(01 02) AC AE B2 B6 C0 C6 C8 C9 CA(01 02) ",
    "CC(02 03 04 05 06 07 08 09 0A 0B 0C 0D 0E 12 14 16 17 1A 1E 1F 20 24) D6(01 04 05) DC(00 01 02 03 05 08 0B) DF ",
    "E0(00 01 02) E9 EA EC F7(04 07 08 12 14(00 02 03) 15 17) 60(0F 11 12 1B 31))mswhql(1)asset_eep(40)mccs_ver(2.2))",
);

fn codes(caps: &MonitorCapabilities) -> Vec<u8> {
    caps.vcp.keys().copied().collect()
}

#[test]
fn nested_list_keeps_f7_on_the_p40w20() {
    let caps = mccs::parse(P40W20_CAPABILITIES).unwrap();
    assert_eq!(caps.model, "P40w-20");
    assert_eq!(caps.mccs_ver, "2.2");
    assert_eq!(caps.vcp[&0xF7], Some(vec![0x04, 0x07, 0x08, 0x12, 0x14, 0x15, 0x17]));
    assert!(caps.warnings.is_empty(), "{:?}", caps.warnings);
}

#[test]
fn second_input_list_narrows_what_may_be_written() {
    let caps = mccs::parse("(vcp(60(0F 11 FF) 60(0F 12)))").unwrap();
    assert_eq!(caps.vcp[&0x60], Some(vec![0x0F, 0x11, 0x12]));
    assert!(caps.allows_value(0x60, 0x0F));
    assert!(!caps.allows_value(0x60, 0x11));
    assert!(!caps.allows_value(0x60, 0x12));
    assert!(!caps.allows_value(0x60, 0xFF));

    let p40 = mccs::parse(P40W20_CAPABILITIES).unwrap();
    assert_eq!(p40.vcp[&0x60], Some(vec![0x0F, 0x11, 0x12, 0x1B, 0x31]));
    assert!(p40.allows_value(0x60, 0x1B));
}

#[test]
fn ff_is_never_an_input() {
    assert_eq!(mccs::parse("(vcp(60(0F FF)))").unwrap().vcp[&0x60], Some(vec![0x0F]));
}

#[test]
fn one_odd_token_costs_only_its_entry() {
    let three = mccs::parse("(vcp(10 60(011)))").unwrap();
    assert_eq!((codes(&three), three.warnings.len()), (vec![0x10], 1));
    assert_eq!(codes(&mccs::parse("(vcp(10 12\0 14))").unwrap()), [0x10, 0x12, 0x14]);
    assert_eq!(codes(&mccs::parse("(prot(monitor)vcp (10 12))").unwrap()), [0x10, 0x12]);
    let model = mccs::parse("(prot(monitor)vcp(10 12)model(P40w").unwrap();
    assert_eq!((model.model.as_str(), model.warnings.len()), ("", 1));
    assert_eq!(mccs::parse("(vcp(60(1 3 F)))").unwrap().vcp[&0x60], Some(vec![0x01, 0x03, 0x0F]));
}

#[test]
fn warning_positions_count_from_the_whole_string() {
    let s = "(prot(monitor)type(LCD)vcp(10 1G))";
    let at = format!("position {}", s.find("1G").unwrap());
    assert!(mccs::parse(s).unwrap().warnings.iter().any(|w| w.contains(&at)));
}

#[test]
fn vcpname_is_read() {
    assert_eq!(mccs::parse("(vcp(E0)vcpname(E0(Over Drive)))").unwrap().names[&0xE0], "Over Drive");
}

#[test]
fn resolves_known_and_unknown_codes() {
    let dir = TempDir::new();
    let controls = ProfileStore::new(dir.path(), "LEN62A2", "").resolve(&caps());

    let labels = &controls[&0x14].value_labels;
    for (code, label) in [(0x01, "DCI-P3"), (0x05, "Bluish"), (0x06, "Neutral"), (0x08, "Low Blue Light"), (0x0B, "sRGB"),
        (0x0E, "Reddish"), (0x0F, "BT.709"), (0x12, "User / Custom")] {
        assert_eq!(labels[&code], label);
    }
    assert_eq!(controls[&0xE0].name, "Over Drive");
    assert_eq!(controls[&0xE0].value_labels[&0x02], "Extreme");
    assert_eq!(controls[&0xEA].name, "Dynamic Contrast");
    assert_eq!(controls[&0xEC].name, "USB Charging");
    assert_eq!(controls[&0x60].value_labels[&0x31], "USB-C");
    assert_eq!(controls[&0xCA].safety, SafetyClass::NeverWrite);
    assert_eq!(controls[&0x04].safety, SafetyClass::ConfirmRequired);
    assert_eq!(controls[&0xEB].name, "Unknown 0xEB");
    assert_eq!(controls[&0xEB].section, Section::Hidden);
    assert_eq!(controls[&0xEB].safety, SafetyClass::ReadOnlyUntilNamed);
    assert_eq!(controls.len(), caps().vcp.len());
}

#[test]
fn power_is_hidden_and_never_written() {
    let dir = TempDir::new();
    let d6 = &ProfileStore::new(dir.path(), "LEN62A2", "").resolve(&caps())[&0xD6];
    assert_eq!((d6.name.as_str(), d6.section, d6.safety), ("Power", Section::Hidden, SafetyClass::NeverWrite));
    assert!(!d6.is_visible());
}

#[test]
fn profile_v2_fields() {
    let dir = TempDir::new();
    let store = ProfileStore::new(dir.path(), "LEN62A2", "");
    let p = store.profile();

    assert_eq!((p.edid_id.as_str(), p.display_name.as_str(), p.short_name.as_str()), ("LEN62A2", "ThinkVision P32p-20", "P32p-20"));
    let inputs: Vec<_> = p.inputs.iter().map(|i| (i.code, i.label.as_str(), i.kind.as_str())).collect();
    assert_eq!(inputs, [(0x11, "HDMI", "hdmi"), (0x0F, "DisplayPort", "dp"), (0x31, "USB-C", "usbc")]);
    assert_eq!(p.colour_mode_order, [0x0B, 0x01, 0x0F, 0x06, 0x0E, 0x05, 0x08, 0x12]);
    assert_eq!(p.custom_colour_mode, 0x12);
    assert_eq!(p.brightness_lock_note, " — the current colour mode may lock it");
    assert_eq!((p.timing.gap, p.timing.settle, p.timing.retry, p.timing.attempts),
        (Duration::from_millis(50), Duration::from_millis(400), Duration::from_millis(150), 5));

    let c = store.resolve(&caps());
    assert_eq!(c[&0xE0].group, Some(Group::Picture));
    assert_eq!(c[&0xEC].group, Some(Group::Ports));
    assert_eq!(c[&0xCC].group, Some(Group::Osd));
    assert_eq!(c[&0x04].group, Some(Group::Reset));
    assert_eq!(c[&0x10].icon.as_deref(), Some("brightness"));
    assert_eq!(c[&0xEA].description.as_deref(), Some("Adjusts contrast to match what's on screen"));
    assert_eq!(c[&0x04].confirm_title.as_deref(), Some("Reset monitor to factory settings?"));
    assert_eq!(c[&0x05].confirm_button.as_deref(), Some("Reset"));
    assert_eq!(c[&0x60].confirm_title.as_deref(), Some("Switch to {label}?"));
    // Every embedded control parsed, and every icon is a known glyph name.
    let glyphs = ["overdrive", "dyn-contrast", "aspect", "usb", "language", "reset", "brightness", "contrast", "colour", "input"];
    let embedded = store.resolve(&store.synthesize_capabilities());
    assert_eq!(embedded.len(), 17);
    assert!(embedded.values().filter_map(|d| d.icon.as_deref()).all(|i| glyphs.contains(&i)));
}

fn resolve(edid_id: &str, name: &str, vcp: &str) -> BTreeMap<u8, ControlDefinition> {
    let dir = TempDir::new();
    ProfileStore::new(dir.path(), edid_id, name).resolve(&mccs::parse(&format!("(vcp({vcp}))")).unwrap())
}

/// Each layer only changes what it names: a brand on top of the global profile, a family on top of the brand.
#[test]
fn a_brand_adds_to_the_global_profile() {
    let dell = resolve("DEL41D9", "DELL U2723QE", "10 60(0F 11 1B 1C) DC(00 02 05) E4(00 01)");
    assert_eq!(dell[&0x10].name, "Brightness");
    assert_eq!((dell[&0x60].value_labels[&0x11].as_str(), dell[&0x60].value_labels[&0x1C].as_str()), ("HDMI", "USB-C 2"));
    assert_eq!((dell[&0xDC].name.as_str(), dell[&0xDC].value_labels[&2].as_str()), ("Picture mode", "Multimedia"));
    assert_eq!((dell[&0xE4].name.as_str(), dell[&0xE4].safety), ("Uniformity compensation", SafetyClass::Suggested));

    assert_eq!(resolve("SAM7119", "Odyssey G5", "F8")[&0xF8].safety, SafetyClass::Suggested);
    assert_eq!(resolve("SAM7119", "Other", "F8")[&0xF8].safety, SafetyClass::ReadOnlyUntilNamed);
    assert_eq!(resolve("SAM02F5", "SyncMaster", "DC(01 05)")[&0xDC].value_labels[&5], "Entertain");
    // Another maker, and one without a brand file.
    assert_eq!(resolve("XYZ0001", "X", "DC(00 02)")[&0xDC].value_labels[&2], "Mixed");
}

/// A value the brand's table doesn't know means the monitor uses the code differently: wrong names are worse than none.
#[test]
fn a_brand_table_that_does_not_fit_is_not_used() {
    let old = resolve("GSM5B55", "LG", "14(05 07 08 0B) F7(00 09)");
    assert_eq!(old[&0x14].value_labels[&5], "6500 K");
    assert_eq!(old[&0xF7].safety, SafetyClass::ReadOnlyUntilNamed);
    let new = resolve("GSM5B55", "LG", "14(03 05 09 0B) F7(00 01 02 03)");
    assert_eq!(new[&0x14].value_labels[&5], "Medium");
    assert_eq!(new[&0xF7].safety, SafetyClass::Suggested);
}

/// The P32p-20 was tested by hand; the general Lenovo names are wrong for it.
#[test]
fn a_tested_model_ignores_its_brand() {
    assert_eq!(resolve("LEN62A2", "P32p-20", "14(01 0F) F9")[&0x14].value_labels[&0x0F], "BT.709");
    assert_eq!(resolve("LEN62A2", "P32p-20", "F9")[&0xF9].safety, SafetyClass::ReadOnlyUntilNamed);
    assert_eq!(resolve("LEN0001", "Other", "F9")[&0xF9].safety, SafetyClass::Suggested);
}

/// A brand file may rename standard settings and suggest private ones, never touch power, resets, locks or service codes.
#[test]
fn brand_files_leave_risky_codes_alone() {
    const NEVER: [&str; 13] = ["0x02", "0x04", "0x05", "0x06", "0x08", "0x0A", "0xB0", "0xC6", "0xCA", "0xD6", "0xE1", "0xFB", "0xFE"];
    for text in crate::profile::BRANDS {
        let file: serde_json::Value = serde_json::from_str(text).unwrap();
        let layers = std::iter::once(&file).chain(file["variants"].as_array().into_iter().flatten());
        for control in layers.flat_map(|l| l["controls"].as_array().into_iter().flatten()) {
            let code = control["code"].as_str().unwrap();
            assert!(!NEVER.contains(&code), "{} {code}", file["brand"]);
            assert!(control["values"].as_object().unwrap().len() > 1, "{} {code}", file["brand"]);
        }
    }
}

/// Only a model's own profile unlocks value-less Enums, unnamed vendor codes and the firmware text.
#[test]
fn only_an_own_model_profile_is_verified() {
    let dir = TempDir::new();
    assert!(ProfileStore::new(dir.path(), "len62a2", "").profile().verified);
    assert!(!ProfileStore::new(dir.path(), "LEN0001", "Other").profile().verified);
    assert!(!ProfileStore::new(dir.path(), "DEL41D9", "DELL U2723QE").profile().verified);
    assert!(!ProfileStore::new(dir.path(), "XYZ0001", "X").profile().verified);
    let panel = DisplayInfo { id: "a".into(), edid_id: "LEN62A2".into(), name: String::new(), connection: Connection::Unknown,
        built_in: true, ddc: false, path: String::new() };
    assert!(!ProfileStore::for_display(dir.path(), &panel).profile().verified);
}

#[test]
fn synthesized_capabilities_follow_the_profile() {
    let dir = TempDir::new();
    let caps = ProfileStore::new(dir.path(), "LEN62A2", "").synthesize_capabilities();
    assert_eq!(caps.vcp[&0x10], None);
    assert_eq!(caps.vcp[&0x60], Some(vec![0x0F, 0x11, 0x31]));
    assert_eq!(caps.vcp[&0x04], Some(vec![1]));
    assert!(!caps.supports(0xEB));
}

#[test]
fn overlay_names_a_vendor_code() {
    let dir = TempDir::new();
    let store = ProfileStore::new(dir.path(), "LEN62A2", "");
    let labels = BTreeMap::from([(0, "Off".to_string()), (1, "Normal".to_string()), (2, "Extreme".to_string())]);

    store.save_overlay(&ControlDefinition::new(0xE0, "Over Drive", ControlKind::Enum, Section::Advanced, SafetyClass::Normal, labels))
        .unwrap();
    store.save_overlay(&ControlDefinition::new(0xEB, "Eco", ControlKind::Enum, Section::Advanced, SafetyClass::Normal, BTreeMap::new()))
        .unwrap();
    let controls = ProfileStore::new(dir.path(), "LEN62A2", "").resolve(&caps());

    assert_eq!(controls[&0xE0].name, "Over Drive");
    assert_eq!(controls[&0xE0].safety, SafetyClass::Normal);
    assert_eq!(controls[&0xE0].value_labels[&2], "Extreme");
    assert_eq!(controls[&0xE0].group, Some(Group::Picture)); // inherited from the embedded entry
    assert_eq!(controls[&0xEB].name, "Eco");
    assert_eq!(controls[&0xEB].group, None);

    let text = std::fs::read_to_string(dir.path().join("profile.user.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["edidId"], "LEN62A2");
    assert_eq!(json["controls"][0]["code"], "0xE0");
    assert_eq!(json["controls"][0]["values"]["0x02"], "Extreme");
    assert_eq!(json["controls"][1]["confirm"], serde_json::Value::Null);
    assert!(json.get("displayName").is_none());
}

#[test]
fn old_format_overlay_loads() {
    let dir = TempDir::new();
    let overlay = r#"{
  "edidId": "LEN62A2",
  "controls": [
    { "code": "0xC8", "name": "Game mode", "kind": "Enum", "section": "Advanced", "safety": "Normal",
      "values": { "0x00": "Off", "0x01": "On" }, "confirm": null },
    { "code": "0xB2", "name": "Light sensor", "kind": "Enum", "section": "Advanced", "safety": "Normal" }
  ]
}"#;
    std::fs::write(dir.path().join("profile.user.json"), overlay).unwrap();

    let controls = ProfileStore::new(dir.path(), "LEN62A2", "").resolve(&caps());

    assert_eq!(controls[&0xC8].name, "Game mode");
    assert_eq!(controls[&0xC8].value_labels[&1], "On");
    assert!(controls[&0xC8].is_visible());
    assert_eq!(controls[&0xB2].name, "Light sensor");
}

#[test]
fn overlay_can_never_make_osd_enable_or_power_writable() {
    let dir = TempDir::new();
    let overlay = r#"{ "edidId": "LEN62A2", "controls": [
    { "code": "0xD6", "name": "Power", "kind": "Enum", "section": "Advanced", "safety": "Normal", "values": {} },
    { "code": "0xCA", "name": "OSD", "kind": "Enum", "section": "Advanced", "safety": "Normal", "values": {} } ] }"#;
    std::fs::write(dir.path().join("profile.user.json"), overlay).unwrap();
    let store = ProfileStore::new(dir.path(), "LEN62A2", "");

    let controls = store.resolve(&caps());
    assert_eq!(controls[&0xD6].safety, SafetyClass::NeverWrite);
    assert_eq!(controls[&0xCA].safety, SafetyClass::NeverWrite);
    let power = ControlDefinition::new(0xD6, "Power", ControlKind::Enum, Section::Advanced, SafetyClass::Normal, BTreeMap::new());
    assert!(store.save_overlay(&power).is_err());
}

#[test]
fn corrupt_overlay_is_ignored_and_a_bad_entry_costs_only_itself() {
    let dir = TempDir::new();
    std::fs::write(dir.path().join("profile.user.json"), "{ not json").unwrap();
    assert_eq!(ProfileStore::new(dir.path(), "LEN62A2", "").resolve(&caps())[&0x10].name, "Brightness");

    let bad_code = r#"{ "edidId": "LEN62A2", "controls": [
    { "code": "0xC8", "name": "Game mode", "kind": "Enum", "section": "Advanced", "safety": "Normal" },
    { "code": "0xZZ", "name": "x", "kind": "Enum", "section": "Main", "safety": "Normal" } ] }"#;
    std::fs::write(dir.path().join("profile.user.json"), bad_code).unwrap();
    // Only the bad entry is skipped.
    assert_eq!(ProfileStore::new(dir.path(), "LEN62A2", "").resolve(&caps())[&0xC8].name, "Game mode");
}

/// Naming one more control must not cost the ones already named: a file saved by Notepad (it adds a BOM) still loads,
/// and one with a typo is kept beside the new one.
#[test]
fn saving_never_loses_an_overlay_edited_by_hand() {
    let dir = TempDir::new();
    let path = dir.path().join("profile.user.json");
    let eco = ControlDefinition::new(0xEB, "Eco", ControlKind::Enum, Section::Advanced, SafetyClass::Normal, BTreeMap::new());
    let store = ProfileStore::new(dir.path(), "LEN62A2", "");
    let named = r#"{ "edidId": "LEN62A2", "controls": [
    { "code": "0xC8", "name": "Game mode", "kind": "Enum", "section": "Advanced", "safety": "Normal" } ] }"#;

    std::fs::write(&path, format!("\u{feff}{named}")).unwrap();
    store.save_overlay(&eco).unwrap();
    let controls = store.resolve(&caps());
    assert_eq!((controls[&0xC8].name.as_str(), controls[&0xEB].name.as_str()), ("Game mode", "Eco"));

    let typo = named.replacen(':', "", 1);
    std::fs::write(&path, &typo).unwrap();
    store.save_overlay(&eco).unwrap();
    assert_eq!(store.resolve(&caps())[&0xEB].name, "Eco");
    assert_eq!(std::fs::read_to_string(dir.path().join("profile.user.json.bak")).unwrap(), typo);
}

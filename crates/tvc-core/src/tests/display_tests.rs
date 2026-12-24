//! Any monitor, several monitors: identity, the generic profile, storage per display and the shared slider.

use std::collections::BTreeMap;

use super::*;
use crate::display::{identify_with, Connection, Found};
use crate::engine::{ResolvedControls, WriteOutcome};
use crate::fake::{E243_CAPABILITIES, P32P20_CAPABILITIES};
use crate::group::Group;
use crate::mccs;
use crate::profile::{ControlDefinition, ControlKind, SafetyClass, Section, P32P20};
use crate::schedule::Phase;
use crate::store::{display_dir, DisplaySettings, Preset, Settings, SettingsStore, Target};

fn found(edid_id: &str, serial: Option<&str>, name: &str, path: &str, built_in: bool) -> Found {
    Found { edid_id: edid_id.into(), serial: serial.map(Into::into), name: name.into(), connection: Connection::Hdmi, built_in, ddc: true, path: path.into() }
}

/// An engine for an HP E243, which has no profile of its own.
fn hp(link: &FakeLink, dir: &std::path::Path, safe_mode: bool) -> Harness {
    let (tx, events) = mpsc::channel();
    let handle = Engine::spawn(Box::new(link.clone()), ProfileStore::new(dir, "HPN3469", "HP E243"), dir.to_path_buf(),
        Timing::zero(), safe_mode, Box::new(move |e| {
            let _ = tx.send(e);
        }));
    Harness { link: link.clone(), handle: Some(handle), events }
}

fn last_controls(events: &[Event]) -> std::sync::Arc<ResolvedControls> {
    events.iter().filter_map(|e| match e { Event::Controls(c) => Some(c.clone()), _ => None }).next_back().unwrap()
}

/// Two monitors sharing an id would be driven as one.
#[test]
fn identical_displays_get_their_own_id_and_name() {
    let d = identify_with(vec![
        found("HPN3469", None, "HP E243", "b", false),
        found("AUODF87", None, "", "a2", true),
        found("HPN3469", None, "HP E243", "a", false),
        found("HPN3469", Some("CN1"), "HP E243", "c", false),
    ], &mut BTreeMap::new());
    assert_eq!(d.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["HP E243 (1)", "HP E243 (2)", "HP E243 (3)", "Built-in display"]);
    assert_eq!((d[0].id.as_str(), d[0].path.as_str(), d[1].id.as_str()), ("HPN3469", "a", "HPN3469-2"));
    assert!(d[2].id.starts_with("HPN3469-") && d[2].id.len() == 16);
    assert!(d[3].built_in);
}

/// Unplugging one of two identical monitors must not give its settings and backups to the other, now or after a restart.
#[test]
fn identical_displays_keep_their_ids_when_one_is_unplugged() {
    let twin = |path| found("HPN3469", None, "HP E243", path, false);
    let mut known = BTreeMap::new();
    let ids = |known: &mut _, paths: &[&'static str]| -> Vec<String> {
        identify_with(paths.iter().map(|p| twin(p)).collect(), known).into_iter().map(|d| d.id).collect()
    };
    assert_eq!(ids(&mut known, &["a", "b"]), ["HPN3469", "HPN3469-2"]);
    assert_eq!(ids(&mut known, &["b"]), ["HPN3469-2"]);
    assert_eq!(ids(&mut known, &["a", "b"]), ["HPN3469", "HPN3469-2"]);
    // A lone one keeps its settings on another port.
    let mut known = BTreeMap::new();
    assert_eq!((ids(&mut known, &["a"]), ids(&mut known, &["c"])), (vec!["HPN3469".into()], vec!["HPN3469".into()]));
    // Another model on a remembered port gets its own id.
    assert_eq!(identify_with(vec![found("DEL41D9", None, "", "a", false)], &mut known)[0].id, "DEL41D9");
}

/// Identical monitors are numbered in port order, and DP-2 comes before DP-10.
#[test]
fn identical_displays_are_numbered_in_natural_port_order() {
    let twin = |path| found("HPN3469", None, "HP E243", path, false);
    let d = identify_with(vec![twin("/sys/class/drm/card0-DP-10"), twin("/sys/class/drm/card0-DP-2")], &mut BTreeMap::new());
    assert_eq!((d[0].path.as_str(), d[0].id.as_str()), ("/sys/class/drm/card0-DP-2", "HPN3469"));
    assert_eq!((d[1].path.as_str(), d[1].id.as_str()), ("/sys/class/drm/card0-DP-10", "HPN3469-2"));
}

/// A connection that never carries DDC/CI (DisplayLink, Miracast) says so on the display.
#[test]
fn the_no_ddc_flag_reaches_the_display() {
    let mut f = found("DEL41D9", None, "", "a", false);
    f.ddc = false;
    assert!(!identify_with(vec![f], &mut BTreeMap::new())[0].ddc);
    assert!(identify_with(vec![found("DEL41D9", None, "", "a", false)], &mut BTreeMap::new())[0].ddc);
}

/// Night at brightness 0 made a new monitor look broken; Day should be how the user already has it.
#[test]
fn a_new_display_starts_from_how_it_looks_now() {
    let r = |current| Some(VcpReading { current, max: 100 });
    let mut s = Settings::default();
    let first = s.first_values("HPN3469", "HPN3469", r(90), r(80)).unwrap();
    assert_eq!((first.day.brightness, first.day.contrast), (90, 80));
    assert_eq!((first.night.brightness, first.night.contrast), (30, 80));
    assert_eq!(s.first_values("X", "X", r(5), None).unwrap().day.brightness, 60);

    s.displays.insert("HPN3469".into(), first);
    assert!(s.first_values("HPN3469", "HPN3469", r(10), r(10)).is_none());
    // An upgrade keeps what the P32p-20's user had, 0 included.
    s.night.brightness = 0;
    assert!(s.first_values("LEN62A2", P32P20, r(90), r(80)).is_none());
}

/// A laptop panel only has brightness; anything else on it would be a control that does nothing.
#[test]
fn a_laptop_panel_has_only_brightness() {
    let dir = TempDir::new();
    let info = identify_with(vec![found("AUODF87", None, "", "a", true)], &mut BTreeMap::new()).remove(0);
    let profiles = ProfileStore::for_display(dir.path(), &info);
    assert_eq!(profiles.resolve(&profiles.synthesize_capabilities()).into_keys().collect::<Vec<_>>(), [0x10]);
}

/// Settings follow a monitor to another port only while its id ignores the port.
#[test]
fn an_id_with_a_serial_does_not_depend_on_the_port() {
    let identify = |found| identify_with(found, &mut BTreeMap::new());
    let id = |path| identify(vec![found("HPN3469", Some(" CN1 "), "HP E243", path, false)]).remove(0).id;
    assert_eq!(id("port 1"), id("port 2"));
    assert_eq!(identify(vec![found(P32P20, None, "P32p-20", "x", false)])[0].name, "ThinkVision P32p-20");
}

/// An unknown model must get MCCS meanings, not the P32p-20's: 0x0B is sRGB there and User here.
#[test]
fn a_monitor_without_a_profile_gets_the_standard_controls() {
    let dir = TempDir::new();
    let link = FakeLink::e243();
    let h = hp(&link, dir.path(), false);
    let events = h.connect();
    let c = last_controls(&events);

    assert_eq!(statuses(&events).last(), Some(&MonitorStatus::Connected));
    assert_eq!(c.profile.display_name, "HP E243");
    assert_eq!(c.controls[&0x14].value_labels[&0x0B], "User");
    assert_eq!(c.controls[&0x60].value_labels[&0x01], "VGA");
    assert_eq!(c.profile.looks, [("Warm".into(), 4), ("Neutral".into(), 5), ("Cool".into(), 8), ("Custom".into(), 0x0B)]);
    assert_eq!(h.set(0x10, 40, false).message, "Brightness 40");
    assert_eq!(h.set(0x14, 0x0B, false).message, "Colour mode → User");
}

/// 0x04's value list is firmware text only on a model whose profile says so; elsewhere it is just bytes.
#[test]
fn firmware_is_shown_only_for_a_monitor_with_its_own_profile() {
    let dir = TempDir::new();
    let link = FakeLink::e243();
    link.state().capabilities = P32P20_CAPABILITIES.into();
    let h = hp(&link, dir.path(), false);
    assert_eq!(last_controls(&h.connect()).firmware, None);
}

/// A suggestion must stay unwritable until the user takes it, and taking it back must not lose what they named.
#[test]
fn a_suggested_setting_works_only_while_accepted() {
    let dir = TempDir::new();
    let link = FakeLink::e243();
    let h = hp(&link, dir.path(), false);
    h.connect();

    assert_eq!(h.set(0xEA, 1, true).outcome, WriteOutcome::Blocked);
    let named = ControlDefinition::new(0xE9, "Mine", ControlKind::Enum, Section::Advanced, SafetyClass::Normal, BTreeMap::new());
    h.run(Command::SaveOverlay(Box::new(named)));
    let c = last_controls(&h.run(Command::UseSuggestion(0xEA)));
    assert!(c.controls[&0xEA].is_visible());
    assert_eq!(h.set(0xEA, 1, false).message, "Dynamic Contrast → On");
    h.run(Command::UseSuggestion(0xEB)); // nothing is suggested there
    assert_eq!(h.set(0xEB, 1, true).outcome, WriteOutcome::Blocked);

    let c = last_controls(&h.run(Command::DropSuggestions));
    assert_eq!((c.controls[&0xEA].safety, c.controls[&0xE9].name.as_str()), (SafetyClass::Suggested, "Mine"));
    assert_eq!(h.set(0xEA, 0, true).outcome, WriteOutcome::Blocked);
}

/// 0xEA is Dynamic Contrast on the P32p-20 and only a guess on the HP: writing it there could do anything.
#[test]
fn vendor_codes_of_an_unknown_model_are_never_written() {
    let dir = TempDir::new();
    let link = FakeLink::e243();
    let h = hp(&link, dir.path(), false);
    let c = last_controls(&h.connect());

    assert_eq!(c.controls[&0xEA].safety, SafetyClass::Suggested);
    assert_eq!((c.controls[&0xEB].section, c.controls[&0xEB].safety), (Section::Hidden, SafetyClass::ReadOnlyUntilNamed));
    for code in mccs::parse(E243_CAPABILITIES).unwrap().vcp.keys().copied().filter(|c| *c >= 0xE0 || matches!(c, 0xCA | 0xD6)) {
        assert_eq!(h.set(code, 1, true).outcome, WriteOutcome::Blocked, "0x{code:02X}");
    }
    assert!(link.state().writes.is_empty());
}

/// A broken capability string is common; calling DDC/CI "off" then would send the user after the wrong fix.
#[test]
fn a_monitor_with_a_broken_capability_string_still_gets_brightness() {
    let dir = TempDir::new();
    let link = FakeLink::e243();
    link.state().capabilities = "(prot(monitor)".into();
    let h = hp(&link, dir.path(), false);
    let events = h.connect();

    assert_eq!(statuses(&events).last(), Some(&MonitorStatus::Connected));
    assert_eq!(last_controls(&events).controls.keys().copied().collect::<Vec<_>>(), [0x10, 0x12]);
    assert_eq!(h.set(0x60, 0x0F, true).outcome, WriteOutcome::Blocked);
}

/// Safe mode skips the capability read, so only the two controls every monitor has may be written.
#[test]
fn safe_mode_without_saved_capabilities_offers_only_brightness_and_contrast() {
    let dir = TempDir::new();
    let h = hp(&FakeLink::e243(), dir.path(), true);
    assert_eq!(last_controls(&h.connect()).controls.keys().copied().collect::<Vec<_>>(), [0x10, 0x12]);
}

/// The window forgets a display's status when it is unplugged; without a fresh one it stays on "Looking for its
/// controls…" after a display drops out for a moment.
#[test]
fn a_recheck_reports_the_status_even_when_it_did_not_change() {
    let dir = TempDir::new();
    let h = hp(&FakeLink::e243(), dir.path(), false);
    h.connect();
    assert_eq!(statuses(&h.run(Command::RecheckAfterEvent)), [MonitorStatus::Connected]);
}

/// Automatic Day/Night repeats a preset that failed, so one that can never succeed would undo the user's brightness
/// every minute.
#[test]
fn a_preset_skips_what_the_display_does_not_have() {
    let dir = TempDir::new();
    let link = FakeLink::e243();
    link.state().capabilities = "(prot(monitor)vcp(10))".into();
    let h = hp(&link, dir.path(), false);
    h.connect();
    let preset = Preset { name: "Night".into(), brightness: 30, contrast: 70, colour_mode: Some(5) };
    assert_eq!(h.result(Command::ApplyPreset { preset, origin: Origin::Schedule }).outcome, WriteOutcome::Ok);
    assert_eq!(link.state().writes, [(0x10, 30)]);
}

/// A backup holds the input; restoring that could switch the screen to another device.
#[test]
fn restoring_a_backup_leaves_the_input_alone() {
    let dir = TempDir::new();
    let link = FakeLink::e243();
    let h = hp(&link, dir.path(), false);
    h.connect();
    h.set(0x05, 1, true); // saves a backup, on HDMI
    h.set(0x12, 40, false);
    h.set(0x60, 0x0F, true);
    link.state().writes.clear();
    assert_eq!(h.result(Command::RestoreBackup { origin: Origin::Window }).outcome, WriteOutcome::Ok);
    let writes = link.state().writes.clone();
    assert!(writes.contains(&(0x12, 80)) && writes.iter().all(|(code, _)| *code != 0x60), "{writes:?}");
}

/// The window promises the controls turn on by themselves once DDC/CI is switched on.
#[test]
fn keeps_trying_while_the_window_is_open() {
    let dir = TempDir::new();
    let link = FakeLink::new();
    link.state().dead = true;
    let timing = Timing { burst: vec![], visible_retry: Duration::from_millis(20), ..Timing::zero() };
    let h = Harness::with_timing(&link, dir.path(), timing);
    h.connect();
    h.run(Command::KeepTrying(true));
    let before = link.state().connects;
    wait_until(|| link.state().connects > before + 2);
    link.state().dead = false;
    wait_until(|| statuses(&h.flush()).contains(&MonitorStatus::Connected));

    link.state().dead = true;
    h.set(0x10, 5, false);
    h.run(Command::KeepTrying(false));
    std::thread::sleep(Duration::from_millis(60));
    h.flush();
    let stopped = link.state().connects;
    std::thread::sleep(Duration::from_millis(60));
    assert_eq!(link.state().connects, stopped);
}

/// Restoring a P32p-20 backup or capability list onto another monitor writes values that mean something else there.
#[test]
fn old_files_go_to_the_p32p20_only() {
    let root = TempDir::new();
    let files = ["capabilities.txt", "profile.user.json", "backup-20261001-101010.json"];
    for f in files.iter().chain(&["settings.json", "log.txt"]) {
        std::fs::write(root.path().join(f), P32P20_CAPABILITIES).unwrap();
    }

    let hp = display_dir(root.path(), "HPN3469", "HPN3469");
    assert!(!hp.exists());
    let len = display_dir(root.path(), "LEN62A2", P32P20);
    for f in files {
        assert!(len.join(f).exists() && root.path().join(f).exists(), "{f}");
    }
    assert_eq!(std::fs::read_dir(&len).unwrap().count(), 3);
    // Only once: a file removed later doesn't come back.
    std::fs::remove_file(len.join("capabilities.txt")).unwrap();
    display_dir(root.path(), "LEN62A2", P32P20);
    assert!(!len.join("capabilities.txt").exists());
}

/// The copy happens once, so one file that can't be read must not cost the others: the user's named controls.
#[test]
fn one_unreadable_old_file_does_not_stop_the_rest() {
    let root = TempDir::new();
    std::fs::create_dir(root.path().join("capabilities.txt")).unwrap(); // reading it fails
    for f in ["backup-20261001-101010.json", "profile.user.json"] {
        std::fs::write(root.path().join(f), "{}").unwrap();
    }

    let len = display_dir(root.path(), "LEN62A2", P32P20);

    assert!(len.join("backup-20261001-101010.json").exists() && len.join("profile.user.json").exists());
}

/// An upgrade must keep the P32p-20's Day and Night, and not hand its colour mode to another model.
#[test]
fn display_settings_round_trip_and_start_from_the_old_ones() {
    let dir = TempDir::new();
    std::fs::write(dir.path().join("settings.json"), r#"{ "Day": { "Name": "Day", "Brightness": 5, "Contrast": 6, "ColourMode": "0x06" },
        "Night": { "Name": "Night", "Brightness": 1, "Contrast": 2 }, "ThisMachineInput": "0x31" }"#).unwrap();
    let store = SettingsStore::new(dir.path());
    let mut s = store.load();

    let len = s.display("LEN62A2-1", P32P20);
    assert_eq!((len.day.brightness, len.day.colour_mode, len.this_pc_input), (5, Some(6), Some(0x31)));
    assert_eq!(s.display("HPN3469", "HPN3469").day.colour_mode, None);

    let night = Preset { name: "Night".into(), brightness: 35, contrast: 70, colour_mode: None };
    s.displays.insert("HPN3469".into(), DisplaySettings { night: night.clone(), ..s.display("HPN3469", "HPN3469") });
    s.selected = "HPN3469".into();
    s.shortcut_target = Target::Pointer;
    s.auto_target = Target::Chosen;
    assert!(!s.follow_laptop); // off until the user asks for it
    s.follow_laptop = true;
    store.save(&s).unwrap();
    assert_eq!(store.load(), s);
    assert_eq!(store.load().display("HPN3469", "HPN3469").night, night);
}

/// Automatic Day/Night must not re-apply a preset on every start and undo a change made by hand since.
#[test]
fn the_last_applied_phase_is_saved_per_display() {
    let dir = TempDir::new();
    let store = SettingsStore::new(dir.path());
    let mut s = Settings::default();
    s.displays.insert("HPN3469".into(), DisplaySettings { last_phase: Some(Phase::Night), ..s.display("HPN3469", "HPN3469") });
    s.displays.insert("DELA03D".into(), s.display("DELA03D", "DELA03D"));
    store.save(&s).unwrap();
    let loaded = store.load();
    assert_eq!(loaded.display("HPN3469", "HPN3469").last_phase, Some(Phase::Night));
    assert_eq!(loaded.display("DELA03D", "DELA03D").last_phase, None);
    std::fs::write(dir.path().join("settings.json"), r#"{ "Displays": { "X": { "Day": { "Name": "Day" }, "Night": { "Name": "Night" },
        "LastAppliedPhase": "dawn" } } }"#).unwrap();
    assert_eq!(store.load().display("X", "X").last_phase, None);
}

#[test]
fn malformed_display_settings_never_lose_the_rest_of_the_file() {
    let dir = TempDir::new();
    std::fs::write(dir.path().join("settings.json"), r#"{ "Day": { "Name": "Day", "Brightness": 5 }, "Night": { "Name": "Night" },
        "Displays": { "X": 3 }, "SelectedDisplay": 4, "ShortcutTarget": "?", "AutoTarget": null, "FollowLaptop": "x" }"#).unwrap();
    let s = SettingsStore::new(dir.path()).load();
    assert_eq!((s.day.brightness, s.displays.len(), s.selected.as_str()), (5, 0, ""));
    assert_eq!((s.shortcut_target, s.auto_target), (Target::Chosen, Target::All));
    assert_eq!(Settings::default().auto_target, Target::All);
}

/// The displays were matched by eye; the shared slider must not flatten that, even after touching an end.
#[test]
fn the_shared_slider_keeps_the_differences() {
    let at = |a, b| BTreeMap::from([("a".to_string(), a), ("b".to_string(), b)]);
    let mut g = Group::new(&at(90, 60), None);
    assert_eq!(g.position(), 75);
    assert_eq!(g.move_to(100), at(100, 85));

    let mut again = Group::new(&at(100, 85), Some(&g));
    assert_eq!(again.move_to(75), at(90, 60));
    // Moved one by hand since: start from what's there now.
    assert_eq!(Group::new(&at(10, 60), Some(&again)).move_to(35), at(10, 60));
}

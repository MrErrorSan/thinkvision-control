//! What the app knows: the settings, every display seen since the start, and which of them the window shows.
//! No UI and no monitor traffic here.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;

use tvc_core::display::{Connection, DisplayInfo};
use tvc_core::engine::{MonitorStatus, ResolvedControls};
use tvc_core::finder::CodeChange;
use tvc_core::group::Group;
use tvc_core::hotkey::Action;
use tvc_core::i18n::tr;
use tvc_core::link::{LinkFailure, VcpReading};
use tvc_core::profile::{brand, ControlDefinition, Profile, ProfileStore};
use tvc_core::schedule::Phase;
use tvc_core::store::{display_dir, BackupStore, DisplaySettings, Preset, Settings, Target, ALL_DISPLAYS};

use crate::platform;
use crate::view::{self, BRIGHTNESS, DISPLAY_CODES, INPUT};
use crate::Severity;

/// A setup card's fix: running, checking again after it ran, or its result line.
#[derive(Clone, Default)]
pub struct SetupRun {
    pub running: bool,
    pub checking: bool,
    pub result: String,
}

#[derive(Default)]
pub struct FinderState {
    pub busy: bool,
    pub status: Option<(Severity, String)>,
    pub snapshot_count: Option<usize>,
    pub changes: Vec<CodeChange>,
    pub selected: Option<usize>,
    pub name: String,
    /// (value, caption, label) rows of the naming form.
    pub values: Vec<(u16, String, String)>,
    /// Bumped whenever the naming form is refilled, so the UI resets its text fields.
    pub form: i32,
}

pub struct Display {
    pub info: DisplayInfo,
    /// Plugged in as of the last look. A display stays in the list after it is unplugged, so its index never changes.
    pub present: bool,
    pub profile: Arc<Profile>,
    pub controls: Arc<ResolvedControls>,
    values: BTreeMap<u8, VcpReading>,
    /// Slider positions on their way to the monitor; they win over `values` until it reports back.
    pub dragged: BTreeMap<u8, u16>,
    pub status: MonitorStatus,
    pub failure: Option<LinkFailure>,
    /// What the banner shows: states other than connected wait a moment so the bar never flashes.
    pub shown_status: Option<(MonitorStatus, Option<LinkFailure>)>,
    /// Why the monitor refused a change, by code.
    pub notes: BTreeMap<u8, String>,
    revisions: BTreeMap<u8, i32>,
    /// When the backup that "Restore backup" uses was saved ("2026-12-23 14:05").
    pub backup: Option<String>,
    /// Display off, session locked or PC asleep: the engine sends nothing.
    pub asleep: bool,
    /// Started after a crash during a risky monitor operation: that operation is skipped until the user leaves it.
    pub safe_mode: bool,
    /// "Try again" was pressed: the banner shows progress until the status changes or 16 s pass.
    pub retrying: bool,
    /// Those 16 s passed without an answer: the banner says so.
    pub retried: bool,
    /// The one live capability read per run has been asked for.
    pub caps_requested: bool,
    /// That read is running: the window shows progress.
    pub reading_caps: bool,
    /// The Day/Night phase last applied by the schedule; a preset is applied only when it changes.
    pub auto_phase: Option<Phase>,
    /// This PC's input as worked out when the display first answered; fixed until it is plugged in again, so
    /// switching inputs doesn't move it.
    pub guessed_input: Option<u8>,
}

impl Display {
    pub fn new(info: DisplayInfo, data_dir: &Path) -> Self {
        let dir = display_dir(data_dir, &info.id, &info.edid_id);
        let backup = BackupStore::new(&dir).latest_time();
        let profiles = ProfileStore::for_display(dir, &info);
        Self { backup, ..Self::with_profiles(info, &profiles) }
    }

    /// Stands in while there is no display: the usual controls, without values.
    fn placeholder() -> Self {
        let info = DisplayInfo {
            id: String::new(),
            edid_id: String::new(),
            name: String::new(),
            connection: Connection::Unknown,
            built_in: false,
            ddc: true,
            path: String::new(),
        };
        let mut display = Self::with_profiles(info, &ProfileStore::new("", "", ""));
        display.present = false;
        display
    }

    fn with_profiles(info: DisplayInfo, profiles: &ProfileStore) -> Self {
        let capabilities = profiles.synthesize_capabilities();
        let profile = profiles.profile().clone();
        let controls = ResolvedControls { profile: profile.clone(), controls: profiles.resolve(&capabilities), capabilities, firmware: None };
        Self {
            info,
            present: true,
            profile,
            controls: Arc::new(controls),
            values: BTreeMap::new(),
            dragged: BTreeMap::new(),
            status: MonitorStatus::Connecting,
            failure: None,
            shown_status: None,
            notes: BTreeMap::new(),
            revisions: BTreeMap::new(),
            backup: None,
            asleep: false,
            safe_mode: false,
            retrying: false,
            retried: false,
            caps_requested: false,
            reading_caps: false,
            auto_phase: None,
            guessed_input: None,
        }
    }

    /// The name to show, in the current language. `info.name` is the one the log and the command line use.
    pub fn shown_name(&self) -> String {
        if self.info.built_in && self.info.name == "Built-in display" {
            tr("Built-in display")
        } else {
            self.info.name.clone()
        }
    }

    pub fn def(&self, code: u8) -> Option<&ControlDefinition> {
        self.controls.controls.get(&code)
    }

    /// The current value and its maximum; None while the display can't be controlled.
    pub fn reading(&self, code: u8) -> Option<VcpReading> {
        let reading = self.values.get(&code).filter(|_| self.ready())?;
        Some(VcpReading { current: self.dragged.get(&code).copied().unwrap_or(reading.current), max: reading.max })
    }

    pub fn value(&self, code: u8) -> Option<u16> {
        self.reading(code).map(|r| r.current)
    }

    pub fn percent(&self, code: u8) -> Option<i32> {
        self.reading(code).map(|r| {
            let max = i32::from(r.max.max(1));
            (i32::from(r.current) * 100 + max / 2) / max
        })
    }

    pub fn value_at_percent(&self, code: u8, percent: i32) -> Option<u16> {
        self.reading(code).map(|r| ((percent.clamp(0, 100) * i32::from(r.max) + 50) / 100) as u16)
    }

    pub fn set_value(&mut self, code: u8, reading: VcpReading) {
        self.values.insert(code, reading);
        self.dragged.remove(&code);
        self.bump(code); // a reading that disagrees with what the user just moved pushes the control back
        if code == INPUT && self.guessed_input.is_none() {
            self.guessed_input = self.guess_input(reading.current);
        }
    }

    /// The input this PC is on, from how it is plugged in and what the display shows now.
    fn guess_input(&self, current: u16) -> Option<u8> {
        let kinds = self.info.connection.input_kinds();
        let inputs = view::inputs(self);
        let fits = |kind: &str| inputs.iter().find(|i| i.kind == kind).map(|i| i.code);
        inputs
            .iter()
            .find(|i| u16::from(i.code) == current && (kinds.is_empty() || kinds.contains(&i.kind.as_str())))
            .map(|i| i.code)
            .or_else(|| kinds.iter().find_map(|k| fits(k)))
    }

    pub fn firmware(&self) -> Option<&str> {
        self.controls.firmware.as_deref()
    }

    pub fn revision(&self, code: u8) -> i32 {
        self.revisions.get(&code).copied().unwrap_or(0)
    }

    /// Pushes the monitor's value back into the control, whatever the user left it at.
    pub fn bump(&mut self, code: u8) {
        *self.revisions.entry(code).or_default() += 1;
    }

    pub fn bump_all(&mut self) {
        let codes: Vec<u8> = self.controls.controls.keys().copied().collect();
        codes.into_iter().for_each(|c| self.bump(c));
    }

    /// Plugged in and answering.
    pub fn ready(&self) -> bool {
        self.present && self.status == MonitorStatus::Connected
    }

    /// Plugged in, but the app can't control it until someone changes something. There is nothing to change about a
    /// built-in screen.
    pub fn needs_attention(&self) -> bool {
        self.present
            && !self.info.built_in
            && !self.asleep
            && (self.status == MonitorStatus::NotResponding
                || (self.status == MonitorStatus::NotFound && self.failure.is_some_and(|f| f != LinkFailure::NotFound)))
    }

    /// The codes the Display tab shows, as far as this display has them.
    pub fn display_codes(&self) -> Vec<u8> {
        DISPLAY_CODES.into_iter().filter(|c| self.def(*c).is_some()).collect()
    }

    /// Another cable or port, or the display came back: work this PC's input out again.
    pub fn plugged_in_again(&mut self, info: DisplayInfo) {
        self.info = info;
        self.present = true;
        self.status = MonitorStatus::Connecting;
        self.failure = None;
        self.retrying = false;
        self.retried = false;
        self.dragged.clear();
        self.guessed_input = None;
    }
}

/// What the window shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// No display yet, or none attached.
    Nothing,
    One(usize),
    All,
}

pub struct State {
    pub settings: Settings,
    /// In the order they were first seen.
    pub displays: Vec<Display>,
    pub placeholder: Display,
    /// The first look for displays has finished.
    pub scanned: bool,
    /// Rows opened to show the control for each display, by the control's name.
    pub expanded: BTreeSet<String>,
    /// The Day/Night editor shows Night.
    pub editing_night: bool,
    /// The shared sliders, by code.
    pub groups: HashMap<u8, Group>,
    /// Each monitor's difference from the laptop screen, by id, while its brightness keys move both.
    laptop_offsets: HashMap<String, i32>,
    pub setup_hints: Vec<platform::setup::Hint>,
    /// By card id, kept while its card shows (or its fix runs), so it survives refreshes.
    pub setup_runs: HashMap<&'static str, SetupRun>,
    pub hotkeys_available: bool,
    pub failed_hotkeys: Vec<Action>,
    pub finder: FinderState,
    pub finder_display: Option<usize>,
    /// Last error from the Automatic Day/Night form, shown under it.
    pub auto_note: String,
}

impl State {
    pub fn new(settings: Settings) -> Self {
        Self {
            settings,
            displays: vec![],
            placeholder: Display::placeholder(),
            scanned: false,
            expanded: BTreeSet::from(["Brightness".to_string()]),
            editing_night: false,
            groups: HashMap::new(),
            laptop_offsets: HashMap::new(),
            setup_hints: vec![],
            setup_runs: HashMap::new(),
            hotkeys_available: true,
            failed_hotkeys: vec![],
            finder: FinderState::default(),
            finder_display: None,
            auto_note: String::new(),
        }
    }

    /// A display seen for the first time. Automatic Day/Night knows the phase it last applied to it, also in an earlier
    /// run. Returns its index.
    pub fn add(&mut self, mut display: Display) -> usize {
        display.auto_phase = self.display_settings(&display).last_phase;
        self.displays.push(display);
        self.displays.len() - 1
    }

    /// The displays Automatic Day/Night applies `phase` to now, with their preset for it: those it last applied
    /// another phase to. They count as having it from here on.
    pub fn auto_due(&mut self, phase: Phase) -> Vec<(usize, Preset)> {
        let mut due = vec![];
        for i in self.targets(self.settings.auto_target, None) {
            let d = &self.displays[i];
            if !d.ready() || d.asleep || d.safe_mode || d.auto_phase == Some(phase) {
                continue;
            }
            let saved = self.display_settings(d);
            due.push((i, if phase == Phase::Night { saved.night } else { saved.day }));
            self.displays[i].auto_phase = Some(phase);
        }
        due
    }

    /// Keeps the phase just applied to display `i` in its settings; true when the file needs saving.
    pub fn remember_phase(&mut self, i: usize) -> bool {
        let phase = self.displays[i].auto_phase;
        if phase.is_none() || self.display_settings(&self.displays[i]).last_phase == phase {
            return false;
        }
        self.edit_display_settings(i, |s| s.last_phase = phase);
        true
    }

    /// The attached displays, external ones first.
    pub fn present(&self) -> Vec<usize> {
        let mut present: Vec<usize> = (0..self.displays.len()).filter(|i| self.displays[*i].present).collect();
        present.sort_by_key(|i| self.displays[*i].info.built_in);
        present
    }

    /// The display chosen in the window. A remembered one that is unplugged gives way to the first attached one until
    /// it is back. Before any choice, a laptop with one monitor shows the monitor.
    pub fn shown(&self) -> Shown {
        let present = self.present();
        let chosen = self.settings.selected.as_str();
        match present[..] {
            [] => Shown::Nothing,
            [only] => Shown::One(only),
            _ if chosen == ALL_DISPLAYS => Shown::All,
            _ if chosen.is_empty() && !self.displays[present[1]].info.built_in => Shown::All,
            _ => Shown::One(present.iter().copied().find(|i| self.displays[*i].info.id == chosen).unwrap_or(present[0])),
        }
    }

    pub fn shown_displays(&self) -> Vec<usize> {
        match self.shown() {
            Shown::Nothing => vec![],
            Shown::One(i) => vec![i],
            Shown::All => self.present(),
        }
    }

    /// The displays a shortcut or the schedule acts on.
    pub fn targets(&self, target: Target, at_pointer: Option<&str>) -> Vec<usize> {
        match target {
            Target::Chosen => self.shown_displays(),
            Target::All => self.present(),
            Target::Pointer => match self.present().into_iter().find(|i| Some(self.displays[*i].info.path.as_str()) == at_pointer) {
                Some(i) => vec![i],
                None => self.shown_displays(),
            },
        }
    }

    /// The displays `--display <name>` can mean: the whole name or id first, then every one with that part of a name
    /// or of that brand ("lenovo" for a LEN maker id), in any case.
    pub fn named(&self, name: &str) -> Vec<usize> {
        let present = self.present();
        if name.eq_ignore_ascii_case(ALL_DISPLAYS) {
            return present;
        }
        let name = name.to_lowercase();
        let find = |test: &dyn Fn(&DisplayInfo) -> bool| -> Vec<usize> {
            present.iter().copied().filter(|i| test(&self.displays[*i].info)).collect()
        };
        let exact = find(&|d| d.name.to_lowercase() == name || d.id.to_lowercase() == name);
        let partly = |d: &DisplayInfo| {
            d.name.to_lowercase().contains(&name) || brand(&d.edid_id).is_some_and(|b| b.to_lowercase() == name)
        };
        if exact.is_empty() { find(&partly) } else { exact }
    }

    /// Of `targets`, the ones that have `code`; all of them when none has. So a contrast shortcut for every display
    /// doesn't fail because of the laptop screen.
    pub fn having(&self, targets: Vec<usize>, code: u8) -> Vec<usize> {
        let having: Vec<usize> = targets.iter().copied().filter(|i| self.displays[*i].def(code).is_some()).collect();
        if having.is_empty() { targets } else { having }
    }

    pub fn display_settings(&self, d: &Display) -> DisplaySettings {
        self.settings.display(&d.info.id, &d.info.edid_id)
    }

    /// Changes one display's saved settings (the caller saves the file).
    pub fn edit_display_settings(&mut self, index: usize, edit: impl FnOnce(&mut DisplaySettings)) {
        let Some(d) = self.displays.get(index) else { return };
        let mut saved = self.display_settings(d);
        edit(&mut saved);
        self.settings.displays.insert(d.info.id.clone(), saved);
    }

    /// The input this PC is on: the saved choice, else the guess.
    pub fn this_pc(&self, d: &Display) -> Option<u8> {
        self.display_settings(d).this_pc_input.or(d.guessed_input)
    }

    /// How the display is connected: "HDMI", "USB-C", ... The OS calls USB-C video DisplayPort, so this PC's input
    /// decides between the two.
    pub fn connection(&self, d: &Display) -> String {
        if d.info.built_in {
            return tvc_core::i18n::tr("This laptop");
        }
        let usb_c = || {
            let code = self.this_pc(d)?;
            view::inputs(d).into_iter().find(|i| i.code == code && i.kind == "usbc")
        };
        match d.info.connection {
            Connection::DisplayPort if usb_c().is_some() => Connection::UsbC.label().into(),
            c => c.label().into(),
        }
    }

    /// The laptop screen went from `before` to `now` percent: the brightness each monitor gets, as (display, value). A
    /// monitor keeps its difference, also after a trip to 0 or 100, until its own brightness is changed.
    pub fn follow_laptop(&mut self, before: i32, now: i32) -> Vec<(usize, u16)> {
        let mut moved = vec![];
        for i in self.present() {
            let d = &self.displays[i];
            let Some(current) = d.percent(BRIGHTNESS).filter(|_| !d.info.built_in) else { continue };
            let known = self.laptop_offsets.get(&d.info.id).copied().filter(|o| (before + o).clamp(0, 100) == current);
            let offset = known.unwrap_or(current - before);
            let value = d.value_at_percent(BRIGHTNESS, now + offset).filter(|v| d.value(BRIGHTNESS) != Some(*v));
            self.laptop_offsets.insert(d.info.id.clone(), offset);
            moved.extend(value.map(|v| (i, v)));
        }
        moved
    }

    /// The monitors a keyboard's brightness key changes. None while a laptop screen is on: Windows changes that one for
    /// the same key, and [`Self::follow_laptop`] moves the monitors, so acting here too would move them twice.
    pub fn key_targets(&self) -> Vec<usize> {
        let present = self.present();
        let laptop = present.iter().map(|i| &self.displays[*i]).any(|d| d.info.built_in && d.percent(BRIGHTNESS).is_some());
        if laptop {
            return vec![];
        }
        present.into_iter().filter(|i| !self.displays[*i].info.built_in).collect()
    }

    /// The shared slider for `code` over the displays that can take it now.
    pub fn group(&self, code: u8) -> Group {
        let current: BTreeMap<String, i32> = self
            .shown_displays()
            .into_iter()
            .filter_map(|i| Some((self.displays[i].info.id.clone(), self.displays[i].percent(code)?)))
            .collect();
        Group::new(&current, self.groups.get(&code))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tvc_core::mccs;

    pub fn display(name: &str, edid_id: &str, connection: Connection, caps: &str, values: &[(u8, u16)]) -> Display {
        let info = DisplayInfo {
            id: name.to_lowercase().replace(' ', "-"),
            edid_id: edid_id.into(),
            name: name.into(),
            connection,
            built_in: false,
            ddc: true,
            path: format!("path-{name}"),
        };
        let profiles = ProfileStore::new("", edid_id, name);
        let mut d = Display::with_profiles(info, &profiles);
        let capabilities = mccs::parse(caps).unwrap();
        d.controls = Arc::new(ResolvedControls {
            profile: profiles.profile().clone(),
            controls: profiles.resolve(&capabilities),
            capabilities,
            firmware: None,
        });
        d.status = MonitorStatus::Connected;
        for (code, current) in values {
            d.set_value(*code, VcpReading { current: *current, max: 100 });
        }
        d
    }

    pub fn hp() -> Display {
        display("HP E243", "HPN3469", Connection::Hdmi, tvc_core::fake::E243_CAPABILITIES, &[(0x10, 90), (0x12, 80), (0x14, 5), (0x60, 0x11)])
    }

    pub fn lenovo() -> Display {
        display("P32p-20", "LEN62A2", Connection::DisplayPort, tvc_core::fake::P32P20_CAPABILITIES, &[(0x10, 60), (0x12, 70), (0x14, 6), (0x60, 0x31)])
    }

    pub fn laptop() -> Display {
        let info = DisplayInfo {
            id: "auodf87".into(),
            edid_id: "AUODF87".into(),
            name: "Built-in display".into(),
            connection: Connection::Unknown,
            built_in: true,
            ddc: true,
            path: "path-panel".into(),
        };
        let mut d = Display::with_profiles(info.clone(), &ProfileStore::for_display("", &info));
        d.status = MonitorStatus::Connected;
        d.set_value(0x10, VcpReading { current: 93, max: 100 });
        d
    }

    pub fn state(displays: Vec<Display>) -> State {
        State { displays, scanned: true, ..State::new(Settings::default()) }
    }

    /// Unplugging the chosen display must not lose the choice, or it is gone after every undocking.
    #[test]
    fn the_choice_survives_unplugging() {
        let mut st = state(vec![hp(), lenovo()]);
        assert_eq!(st.shown(), Shown::All);
        st.settings.selected = "p32p-20".into();
        assert_eq!(st.shown(), Shown::One(1));
        st.displays[1].present = false;
        assert_eq!(st.shown(), Shown::One(0));
        assert_eq!(st.settings.selected, "p32p-20");
        st.displays[1].present = true;
        assert_eq!(st.shown(), Shown::One(1));
        st.displays.iter_mut().for_each(|d| d.present = false);
        assert_eq!(st.shown(), Shown::Nothing);
    }

    /// Updating the app must not move a one-monitor user from their monitor to the laptop screen.
    #[test]
    fn the_monitor_comes_before_the_laptop_screen() {
        let mut st = state(vec![laptop(), hp()]);
        assert_eq!(st.present(), [1, 0]);
        assert_eq!(st.shown(), Shown::One(1));
        st.settings.selected = "auodf87".into();
        assert_eq!(st.shown(), Shown::One(0));
        st.settings.selected = ALL_DISPLAYS.into();
        assert_eq!(st.shown(), Shown::All);
        st.settings.selected.clear();
        st.displays[1].present = false;
        assert_eq!(st.shown(), Shown::One(0));
        st.displays[1].present = true;
        st.displays.push(lenovo());
        assert_eq!(st.shown(), Shown::All);
    }

    /// A start in the phase already applied must not apply the preset again and undo a change made by hand since.
    #[test]
    fn a_start_in_the_same_phase_applies_nothing() {
        let mut st = state(vec![]);
        st.add(hp());
        assert_eq!(st.auto_due(Phase::Night), [(0, st.display_settings(&st.displays[0]).night)]);
        assert!(st.auto_due(Phase::Night).is_empty());
        assert!(st.remember_phase(0));
        assert!(!st.remember_phase(0));
        // The next start, on the settings saved then; a display seen for the first time still gets it.
        let mut next = State { scanned: true, ..State::new(st.settings.clone()) };
        next.add(hp());
        next.add(lenovo());
        assert_eq!(next.auto_due(Phase::Night).into_iter().map(|(i, _)| i).collect::<Vec<_>>(), [1]);
        assert_eq!(next.auto_due(Phase::Day).len(), 2);
    }

    /// Brightness keys up and down again must leave every monitor where it was, even one that hit 100 on the way.
    #[test]
    fn monitors_follow_the_laptop_keys_and_come_back() {
        let mut st = state(vec![hp(), laptop(), lenovo()]);
        let mut press = |before, now| {
            let moved = st.follow_laptop(before, now);
            for (i, v) in &moved {
                st.displays[*i].set_value(0x10, VcpReading { current: *v, max: 100 });
            }
            moved
        };
        assert_eq!(press(50, 65), [(0, 100), (2, 75)]);
        assert_eq!(press(65, 50), [(0, 90), (2, 60)]);
        assert_eq!(press(50, 50), []);
        // Changed by hand: the new difference counts.
        st.displays[0].set_value(0x10, VcpReading { current: 40, max: 100 });
        assert_eq!(st.follow_laptop(50, 60), [(0, 50), (2, 70)]);
    }

    /// With a laptop screen on, one key press would otherwise move the monitors twice.
    #[test]
    fn keyboard_keys_act_only_without_a_laptop_screen() {
        let mut st = state(vec![hp(), laptop(), lenovo()]);
        assert!(st.key_targets().is_empty());
        st.displays[1].present = false; // lid closed
        assert_eq!(st.key_targets(), [0, 2]);
    }

    /// "Contrast up" for every display must not end in "not supported" because of the laptop screen.
    #[test]
    fn a_missing_control_skips_the_laptop_screen() {
        let st = state(vec![hp(), laptop()]);
        assert_eq!(st.having(vec![0, 1], 0x12), [0]);
        assert_eq!(st.having(vec![0, 1], 0x10), [0, 1]);
        assert_eq!(st.having(vec![1], 0x12), [1]);
    }

    /// "Switch to this PC" and the confirm before switching away depend on it.
    #[test]
    fn this_pc_input_follows_the_cable_not_later_switches() {
        let mut st = state(vec![hp(), lenovo()]);
        assert_eq!(st.this_pc(&st.displays[0]), Some(0x11));
        assert_eq!(st.this_pc(&st.displays[1]), Some(0x31)); // DisplayPort to the OS, on the USB-C input
        assert_eq!(st.connection(&st.displays[1]), "USB-C");
        st.displays[1].set_value(INPUT, VcpReading { current: 0x0F, max: 0x31 });
        assert_eq!(st.this_pc(&st.displays[1]), Some(0x31));
        st.edit_display_settings(1, |s| s.this_pc_input = Some(0x0F));
        assert_eq!(st.this_pc(&st.displays[1]), Some(0x0F));
        // showing another device when the app starts: the cable decides
        let mut hp = hp();
        hp.guessed_input = None;
        hp.set_value(INPUT, VcpReading { current: 0x0F, max: 0x11 });
        assert_eq!(hp.guessed_input, Some(0x11));
    }

    /// Shortcuts and `--display` must never reach a display the user didn't mean.
    #[test]
    fn targets_and_names() {
        let mut st = state(vec![hp(), lenovo()]);
        st.settings.selected = "hp-e243".into();
        assert_eq!(st.targets(Target::Chosen, None), [0]);
        assert_eq!(st.targets(Target::All, None), [0, 1]);
        assert_eq!(st.targets(Target::Pointer, Some("path-P32p-20")), [1]);
        assert_eq!(st.targets(Target::Pointer, Some("laptop")), [0]);
        assert_eq!(st.named("p32"), [1]);
        assert_eq!(st.named("ALL"), [0, 1]);
        assert!(st.named("dell").is_empty());
        // Two that match: the caller asks which one, instead of changing the first.
        st.displays[1].info.name = "HP E24".into();
        assert_eq!(st.named("hp"), [0, 1]);
        assert_eq!(st.named("hp e24"), [1]);
    }

    /// `--display lenovo` must find a "ThinkVision P32p-20": the brand comes from the EDID maker, not the name.
    #[test]
    fn display_names_match_the_brand() {
        let caps = tvc_core::fake::E243_CAPABILITIES;
        let p32 = display("ThinkVision P32p-20", "LEN62A2", Connection::DisplayPort, caps, &[]);
        let dell = display("1909W", "DELA03D", Connection::Hdmi, caps, &[]);
        let mut st = state(vec![p32, dell]);
        assert_eq!(st.named("lenovo"), [0]);
        assert_eq!(st.named("LENOVO"), [0]);
        assert_eq!(st.named("dell"), [1]);
        assert!(st.named("acer").is_empty());
        // Two of the brand: the caller lists both instead of picking one.
        st.displays.push(display("P27h-20", "LEN61F2", Connection::Hdmi, caps, &[]));
        assert_eq!(st.named("lenovo"), [0, 2]);
        assert_eq!(st.named("p27h"), [2]);
    }

    /// A display that stopped answering shows no value and takes no part in the shared slider.
    #[test]
    fn a_silent_display_leaves_the_group() {
        let mut st = state(vec![hp(), lenovo()]);
        assert_eq!(st.group(0x10).position(), 75);
        st.displays[0].status = MonitorStatus::NotResponding;
        assert_eq!(st.displays[0].value(0x10), None);
        assert!(st.displays[0].needs_attention());
        assert_eq!(st.group(0x10).position(), 60);
    }
}

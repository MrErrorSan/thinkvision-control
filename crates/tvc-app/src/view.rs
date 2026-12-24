//! State → the window's `App` global. Pure mapping; the controller decides when to call it (only while the window
//! exists and is shown, per the background-mode rules). Models are updated row by row so an unchanged slider or
//! combo box is not rebuilt under the user's pointer.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use slint::{Model, ModelRc, SharedString, VecModel};
use tvc_core::engine::MonitorStatus;
use tvc_core::i18n::{tr, trf, trn, LANGUAGES};
use tvc_core::link::LinkFailure;
use tvc_core::profile::{ControlDefinition, ControlKind, Group, InputOption, SafetyClass};
use tvc_core::store::Target;

use crate::state::{Display, Shown, State};
use crate::{
    App, Banner, ControlGroup, ControlKind as UiKind, ControlRow, DisplayItem, FinderChange, FinderValue, HotkeyRow,
    InputItem, PresetEdit, PresetRow, RangeRow, Severity, SetupHint,
};

pub const BRIGHTNESS: u8 = 0x10;
pub const CONTRAST: u8 = 0x12;
pub const COLOUR_MODE: u8 = 0x14;
pub const GAINS: [u8; 3] = [0x16, 0x18, 0x1A];
pub const INPUT: u8 = 0x60;
/// The codes the Display tab shows; refreshed on show and polled while visible.
pub const DISPLAY_CODES: [u8; 7] = [BRIGHTNESS, CONTRAST, COLOUR_MODE, 0x16, 0x18, 0x1A, INPUT];

/// The `display` of a row that acts on every display shown.
pub const EVERY: i32 = -1;
/// The `display` of the placeholder's rows; matches no display.
const NONE: i32 = -2;
/// Row codes that aren't monitor codes.
pub const RESTORE: i32 = -1;
pub const FINDER: i32 = -2;
/// Stop using the suggested settings.
pub const DROP: i32 = -3;

/// The colour mode row's key; its label is the translated text.
const COLOUR: &str = "Colour mode";
const NO_VALUE: &str = "–";

pub mod glyph {
    pub const SUN: &str = "\u{e1f8}";
    pub const MOON: &str = "\u{f87e}";
    pub const CONTRAST: &str = "\u{f2be}";
    pub const CONNECTED: &str = "\u{f295}";
    pub const CONNECTING: &str = "\u{f191}";
    pub const NOT_FOUND: &str = "\u{f60a}";
    pub const WARNING: &str = "\u{f86a}";
    pub const DISPLAY: &str = "\u{f35a}";
    pub const ALL_DISPLAYS: &str = "\u{f3cc}";
    pub const LAPTOP: &str = "\u{f4c4}";
    pub const SEARCH: &str = "\u{f690}";

    /// Profile icon names → Fluent glyphs (the names `theme.slint` uses).
    pub fn named(name: Option<&str>) -> &'static str {
        match name.unwrap_or("") {
            "brightness" => SUN,
            "contrast" => CONTRAST,
            "colour" => "\u{f2f6}",
            "input" => "\u{e99a}",
            "overdrive" => "\u{f831}",
            "dyn-contrast" => "\u{f33c}",
            "aspect" => "\u{e685}",
            "usb" => "\u{edd0}",
            "language" => "\u{f4f4}",
            "reset" => "\u{f1a0}",
            _ => "\u{f588}",
        }
    }
}

fn s(text: impl AsRef<str>) -> SharedString {
    text.as_ref().into()
}

/// The same labels give the same model, so a row that didn't change compares equal and stays as it is.
fn strings<I: IntoIterator<Item = String>>(items: I) -> ModelRc<SharedString> {
    thread_local! {
        static MODELS: RefCell<HashMap<Vec<String>, ModelRc<SharedString>>> = RefCell::default();
    }
    let items: Vec<String> = items.into_iter().collect();
    MODELS.with_borrow_mut(|models| {
        models
            .entry(items)
            .or_insert_with_key(|k| ModelRc::new(VecModel::from(k.iter().map(SharedString::from).collect::<Vec<_>>())))
            .clone()
    })
}

/// Replaces rows that changed; replaces the model only when the row count changed.
fn sync<T: Clone + PartialEq + 'static>(current: ModelRc<T>, rows: Vec<T>, set: impl FnOnce(ModelRc<T>)) {
    if let Some(vec) = current.as_any().downcast_ref::<VecModel<T>>() {
        if vec.row_count() == rows.len() {
            for (i, row) in rows.into_iter().enumerate() {
                if vec.row_data(i).as_ref() != Some(&row) {
                    vec.set_row_data(i, row);
                }
            }
            return;
        }
    }
    set(ModelRc::new(Rc::new(VecModel::from(rows))));
}

/// Value labels a control offers: the capability list for the code, else the profile's labels, plus the value it has
/// now (some monitors report one they don't list).
pub fn options(d: &Display, def: &ControlDefinition) -> Vec<(u16, String)> {
    let mut values: Vec<u16> = match d.controls.capabilities.vcp.get(&def.code) {
        Some(Some(list)) if !list.is_empty() => list.iter().map(|v| *v as u16).collect(),
        _ => def.value_labels.keys().map(|v| *v as u16).collect(),
    };
    values.extend(d.value(def.code).filter(|v| def.kind == ControlKind::Enum && !values.contains(v)));
    let mut opts: Vec<(u16, String)> = values.into_iter().map(|v| (v, label(def, v))).collect();
    if def.code == COLOUR_MODE {
        // The profile's order, then any other value the monitor advertises, so no mode disappears.
        let order = &d.profile.colour_mode_order;
        opts.sort_by_key(|(v, _)| order.iter().position(|o| *o as u16 == *v).unwrap_or(usize::MAX));
    }
    opts
}

pub fn label(def: &ControlDefinition, value: u16) -> String {
    u8::try_from(value)
        .ok()
        .and_then(|v| def.value_labels.get(&v).cloned())
        .unwrap_or_else(|| format!("0x{value:02X}"))
}

pub fn is_toggle(def: &ControlDefinition, opts: &[(u16, String)]) -> bool {
    def.value_labels.len() == 2
        && def.value_labels.get(&0).map(String::as_str) == Some("Off")
        && def.value_labels.get(&1).map(String::as_str) == Some("On")
        && opts.iter().all(|(v, _)| *v <= 1)
}

/// The inputs the display says it has, in the profile's order. One the profile doesn't know is offered by its number.
pub fn inputs(d: &Display) -> Vec<InputOption> {
    let known = &d.profile.inputs;
    let Some(Some(list)) = d.controls.capabilities.vcp.get(&INPUT) else { return known.clone() };
    let unknown = list.iter().filter(|c| known.iter().all(|i| i.code != **c));
    known
        .iter()
        .filter(|i| list.contains(&i.code))
        .cloned()
        .chain(unknown.map(|c| InputOption { code: *c, label: format!("Input 0x{c:02X}"), kind: "other".into(), own_label: false }))
        .collect()
}

pub fn input_label(d: &Display, code: u16) -> String {
    inputs(d).into_iter().find(|i| u16::from(i.code) == code).map_or_else(|| format!("0x{code:02X}"), |i| i.label)
}

// -------------------------------------------------------------------------------------------------------------
// The state of a display, in words

/// Why a laptop's own screen can't be controlled.
pub fn no_panel_text(d: &Display) -> String {
    if d.failure == Some(LinkFailure::UnsupportedPort) {
        tr("This laptop doesn't let apps change its brightness")
    } else if d.failure == Some(LinkFailure::PermissionDenied) {
        tr("Brightness changes are blocked. See Settings → System setup")
    } else {
        trf("{0} isn't answering", &[&d.shown_name()])
    }
}

/// 0 connected, 1 needs attention, 2 not available; and why.
fn condition(st: &State, d: &Display) -> (i32, String) {
    let connection = st.connection(d);
    let with = |text: String| if connection.is_empty() { text } else { format!("{connection} · {text}") };
    match (d.status, d.failure) {
        _ if d.asleep && d.present => (2, tr("Asleep")),
        (MonitorStatus::NotResponding | MonitorStatus::NotFound, _) if d.info.built_in => (2, no_panel_text(d)),
        (MonitorStatus::Connected, _) if connection.is_empty() => (0, tr("Connected")),
        (MonitorStatus::Connected, _) => (0, connection),
        (MonitorStatus::Connecting, _) => (2, with(tr("Looking for its controls…"))),
        (MonitorStatus::NotResponding, _) => (1, with(tr("DDC/CI looks off"))),
        (MonitorStatus::NotFound, Some(LinkFailure::PermissionDenied | LinkFailure::ModuleMissing)) => (1, with(tr("Blocked by the system"))),
        (MonitorStatus::NotFound, Some(LinkFailure::UnsupportedPort)) => (1, with(tr("This connection can't control it"))),
        (MonitorStatus::NotFound, _) => (2, with(tr("Not answering yet"))),
    }
}

fn display_glyph(d: &Display) -> &'static str {
    if d.info.built_in { glyph::LAPTOP } else { glyph::DISPLAY }
}

fn header(st: &State) ->(&'static str, String, i32, String) {
    match st.shown() {
        Shown::Nothing if st.scanned => {
            (glyph::DISPLAY, tr("No display connected"), 2, tr("Controls turn on when you connect one"))
        }
        Shown::Nothing => (glyph::DISPLAY, tr("Looking for displays…"), 2, tr("Controls turn on as soon as one answers")),
        Shown::One(i) => {
            let d = &st.displays[i];
            let (kind, text) = condition(st, d);
            let text = if kind == 0 {
                let over = st.connection(d);
                let fw = d.firmware().map(|f| format!(" · {}", trf("Firmware {0}", &[&f]))).unwrap_or_default();
                match over.as_str() {
                    _ if d.info.built_in => tr("This laptop's screen"),
                    "" => format!("{}{fw}", tr("Connected")),
                    over => format!("{}{fw}", trf("Connected over {0}", &[&over])),
                }
            } else {
                text
            };
            (display_glyph(d), d.shown_name(), kind, text)
        }
        Shown::All => {
            let shown = st.shown_displays();
            let bad: Vec<&Display> = shown.iter().map(|i| &st.displays[*i]).filter(|d| d.needs_attention()).collect();
            let mut text = trf("{0} connected", &[&shown.len()]);
            if !bad.is_empty() {
                let n = bad.len();
                let need = if bad.iter().all(|d| d.status == MonitorStatus::NotResponding) {
                    trn("{0} needs DDC/CI turned on", "{0} need DDC/CI turned on", n as u64, &[&n])
                } else {
                    trn("{0} needs attention", "{0} need attention", n as u64, &[&n])
                };
                text += &format!(" · {need}");
            }
            let kind = if !bad.is_empty() { 1 } else if shown.iter().any(|i| st.displays[*i].ready()) { 0 } else { 2 };
            (glyph::ALL_DISPLAYS, tr("All displays"), kind, text)
        }
    }
}

fn picker(st: &State) -> Vec<DisplayItem> {
    let present = st.present();
    let shown = st.shown();
    let mut items = vec![];
    if present.len() > 1 {
        items.push(DisplayItem {
            display: EVERY,
            name: s(tr("All displays")),
            detail: s(tr("Change them together or one by one")),
            glyph: s(glyph::ALL_DISPLAYS),
            state: 0,
            selected: shown == Shown::All,
        });
    }
    for i in present {
        let d = &st.displays[i];
        let (state, mut detail) = condition(st, d);
        if let Some(percent) = d.percent(BRIGHTNESS).filter(|_| state == 0) {
            detail += &format!(" · {}", trf("Brightness {0}", &[&percent]));
        }
        items.push(DisplayItem {
            display: i as i32,
            name: s(d.shown_name()),
            detail: s(detail),
            glyph: s(display_glyph(d)),
            state,
            selected: shown == Shown::One(i),
        });
    }
    items
}

/// The banner over the Display and Monitor tabs, for the first display shown that needs one.
pub fn banner(st: &State) -> Banner {
    let info = |title: String, message: String, action: String| Banner {
        visible: true,
        severity: Severity::Info,
        title: s(title),
        message: s(message),
        action: s(action),
        busy: false,
    };
    let shown:Vec<&Display> = st.shown_displays().into_iter().map(|i| &st.displays[i]).collect();
    if shown.is_empty() {
        return if st.scanned {
            info(tr("No display found"), tr("Connect one and it shows up here by itself."), tr("Check again"))
        } else {
            Banner::default()
        };
    }
    if shown.iter().any(|d| d.safe_mode) {
        return info(
            tr("Safe mode"),
            tr("ThinkVision Control closed while reading the monitor's details last time, so it's using the saved copy and the hidden-settings finder is off."),
            tr("Read them now"),
        );
    }
    if shown.iter().all(|d| d.asleep) {
        return if shown.len() == 1 {
            info(tr("Your display is asleep"), tr("Changes wait until it wakes up or you unlock this PC."), String::new())
        } else {
            info(tr("Your displays are asleep"), tr("Changes wait until they wake up or you unlock this PC."), String::new())
        };
    }
    let Some((d, failure)) = shown.iter().find_map(|d| match d.shown_status {
        Some((MonitorStatus::NotResponding, _)) if d.needs_attention() => Some((d, None)),
        Some((MonitorStatus::NotFound, Some(f))) if d.needs_attention() => Some((d, Some(f))),
        _ => None,
    }) else {
        return Banner::default();
    };
    let name = &d.shown_name();
    let (title, message, action) = match failure {
        Some(LinkFailure::PermissionDenied) => (
            tr("This app isn't allowed to use the monitor controls"),
            tr("Your system blocks access to the monitor's DDC/CI bus. See Settings → System setup."),
            tr("Try again"),
        ),
        Some(LinkFailure::ModuleMissing) => (
            tr("Monitor controls aren't turned on in your system"),
            tr("The i2c-dev kernel module isn't loaded, so the monitor can't be reached. See Settings → System setup."),
            tr("Try again"),
        ),
        Some(LinkFailure::UnsupportedPort) => (
            trf("This connection can't control {0}", &[name]),
            if cfg!(target_os = "macos") {
                tr("Connect the monitor to a USB-C or Thunderbolt port. See Settings → System setup.")
            } else {
                tr("A dock, adapter or KVM may be blocking DDC/CI. Try a direct cable or another port.")
            },
            tr("Try again"),
        ),
        _ => (
            trf("Turn on DDC/CI on your {0}", &[name]),
            tr("Use the monitor's own menu, often under Setup or Other. Already on? Try a direct cable instead of an adapter."),
            tr("Check now"),
        ),
    };
    let title = if d.retried { trf("Still no answer from {0}", &[name]) } else { title };
    // The text stays readable while it checks.
    let action = if d.retrying { tr("Checking…") } else { action };
    Banner { visible: true, severity: Severity::Warning, title: s(title), message: s(message), action: s(action), busy: d.retrying }
}

/// A line with a progress bar while a display shown connects for longer than a moment or reads its capabilities.
fn progress(st: &State) -> String {
    let connecting = |d: &Display| d.status == MonitorStatus::Connecting && d.shown_status.is_some_and(|(s, _)| s == d.status);
    let shown = st.shown_displays().into_iter().map(|i| &st.displays[i]);
    let reading: Vec<&Display> = shown.filter(|d| !d.asleep && (d.reading_caps || connecting(d))).collect();
    match reading[..] {
        [] => String::new(),
        [d] => trf("Reading the settings of {0}…", &[&d.shown_name()]),
        _ => tr("Reading the displays' settings…"),
    }
}

// -------------------------------------------------------------------------------------------------------------
// Rows

/// Why a display's controls are off while it is plugged in but can't take changes.
fn unready(st: &State, d: &Display) -> Option<(SharedString, bool)> {
    (d.present && !d.ready()).then(|| {
        let (kind, text) = condition(st, d);
        (s(text), kind == 1)
    })
}

/// One display's own row; disabled, it says why.
fn own_row(st: &State, d: &Display, display: i32, def: &ControlDefinition) -> ControlRow {
    let row = control_row(d, display, def);
    match unready(st, d) {
        Some((sub, warn)) => ControlRow { sub, warn, ..row },
        None => row,
    }
}

/// The second line of one display's row: what went wrong with the last change, else how it is connected.
fn kid_sub(st: &State, d: &Display, code: u8) -> (SharedString, bool) {
    if let Some(note) = d.notes.get(&code).filter(|_| d.ready()) {
        return (s(note), true);
    }
    let (kind, text) = condition(st, d);
    (s(text), kind == 1)
}

/// The second line of a setting that one of several displays has.
fn only_sub(st: &State, d: &Display, code: u8) -> (SharedString, bool) {
    let (sub, warn) = kid_sub(st, d, code);
    if warn { (sub, warn) } else { (s(trf("Only on {0}", &[&d.shown_name()])), false) }
}

fn range_row(d: &Display, display: i32, code: u8, label: &str, glyph: &str) -> RangeRow {
    let reading = d.reading(code);
    RangeRow {
        code: code as i32,
        display,
        label: s(label),
        glyph: s(glyph),
        value: reading.map_or(0.0, |r| r.current as f32),
        maximum: reading.map_or(100.0, |r| r.max.max(1) as f32),
        enabled: reading.is_some(),
        revision: d.revision(code),
        ..Default::default()
    }
}

/// Brightness and contrast: one slider, or the shared one and under it one per display.
fn range_rows(st: &State) -> Vec<RangeRow> {
    let mut rows = vec![];
    for (code, label, glyph) in [(BRIGHTNESS, "Brightness", glyph::SUN), (CONTRAST, "Contrast", glyph::CONTRAST)] {
        if st.shown() != Shown::All {
            let (d, i) = one(st);
            if d.def(code).is_some() {
                rows.push(range_row(d, i, code, &tr(label), glyph));
            }
            continue;
        }
        let members: Vec<usize> = st.shown_displays().into_iter().filter(|i| st.displays[*i].def(code).is_some()).collect();
        if let [] | [_] = members[..] {
            for i in members {
                let (sub, warn) = only_sub(st, &st.displays[i], code);
                rows.push(RangeRow { sub, warn, ..range_row(&st.displays[i], i as i32, code, &tr(label), glyph) });
            }
            continue;
        }
        let levels: Vec<i32> = members.iter().filter_map(|i| st.displays[*i].percent(code)).collect();
        let ready = !levels.is_empty();
        let expanded = st.expanded.contains(label);
        rows.push(RangeRow {
            code: code as i32,
            display: EVERY,
            key: s(label),
            label: s(tr(label)),
            glyph: s(glyph),
            sub: s(if levels.iter().any(|l| *l != levels[0]) { tr("Keeps the difference") } else { String::new() }),
            expandable: true,
            expanded,
            value: if ready { st.group(code).position() as f32 } else { 0.0 },
            maximum: 100.0,
            enabled: ready,
            revision: members.iter().map(|i| st.displays[*i].revision(code)).sum(),
            ..Default::default()
        });
        if expanded {
            for i in members {
                let d = &st.displays[i];
                let (sub, warn) = kid_sub(st, d, code);
                let setting = s(tr(label));
                rows.push(RangeRow { kid: true, setting, sub, warn, ..range_row(d, i as i32, code, &d.shown_name(), "") });
            }
        }
    }
    rows
}

/// The display shown when it isn't "All displays", or the placeholder, with its index for the rows.
fn one(st: &State) -> (&Display, i32) {
    match st.shown() {
        Shown::One(i) => (&st.displays[i], i as i32),
        _ => (&st.placeholder, NONE),
    }
}

/// A setting as one display has it: its options, and the current one.
struct Member<'a> {
    display: usize,
    def: &'a ControlDefinition,
    options: Vec<(u16, String)>,
    current: Option<u16>,
}

/// What the row for every display offers: the options all of them have.
pub struct Shared {
    pub options: Vec<String>,
    pub index: i32,
    toggle: bool,
}

/// A change to send: (display, code, value).
pub type Change = (usize, u8, u16);

fn shared(members: &[Member]) -> Shared {
    let Some((first, rest)) = members.split_first() else { return Shared { options: vec![], index: -1, toggle: false } };
    let common = |l: &String| rest.iter().all(|m| m.options.iter().any(|(_, o)| o == l));
    let mut options: Vec<String> = first.options.iter().map(|(_, l)| l.clone()).filter(common).collect();
    let current = |m: &Member| m.options.iter().find(|(v, _)| Some(*v) == m.current).map(|(_, l)| l.clone());
    let same = current(first).filter(|l| rest.iter().all(|m| current(m).as_ref() == Some(l)));
    let index = same.and_then(|l| options.iter().position(|o| *o == l));
    if options.is_empty() {
        return Shared { options, index: -1, toggle: false };
    }
    let toggle = index.is_some() && members.iter().all(|m| is_toggle(m.def, &m.options));
    if index.is_none() {
        options.insert(0, tr("Different"));
    }
    Shared { index: index.unwrap_or(0) as i32, options, toggle }
}

/// The displays that can take a change to the setting `key` now. Colour modes are matched by look ("Warm"), because no
/// two models share a list.
fn members<'a>(st: &'a State, key: &str) -> Vec<Member<'a>> {
    let mut found = vec![];
    for i in st.shown_displays() {
        let d = &st.displays[i];
        if !d.ready() {
            continue;
        }
        let Some(def) = (if key == COLOUR { d.def(COLOUR_MODE) } else { settings(d).find(|def| def.name == key) }) else { continue };
        let mut opts = options(d, def);
        if key == COLOUR {
            let advertised = |code: u8| opts.iter().any(|(v, _)| *v == u16::from(code));
            opts = d.profile.looks.iter().filter(|(_, c)| advertised(*c)).map(|(l, c)| (u16::from(*c), l.clone())).collect();
        }
        found.push(Member { display: i, def, options: opts, current: d.value(def.code) });
    }
    found
}

/// What choosing `index` in the row for every display changes; nothing for "Different".
pub fn shared_changes(st: &State, key: &str, index: usize) -> Vec<Change> {
    let members = members(st, key);
    let shared = shared(&members);
    // A switch reports its value (0/1), a list its option.
    let label = if shared.toggle { Some(if index == 0 { "Off" } else { "On" }) } else { shared.options.get(index).map(String::as_str) };
    members
        .iter()
        .filter_map(|m| Some((m.display, m.def.code, m.options.iter().find(|(_, l)| Some(l.as_str()) == label)?.0)))
        .collect()
}

/// One display's control for a setting, or its row under the one for every display.
fn control_row(d: &Display, display: i32, def: &ControlDefinition) -> ControlRow {
    let opts = options(d, def);
    let kind = match def.kind {
        ControlKind::Action => UiKind::Action,
        _ if is_toggle(def, &opts) => UiKind::Toggle,
        _ => UiKind::Choice,
    };
    let current = d.value(def.code);
    let blank = !d.ready() && kind == UiKind::Choice;
    let index = match kind {
        _ if blank => 0,
        UiKind::Toggle => current.map_or(-1, |v| v as i32),
        _ => current.and_then(|v| opts.iter().position(|(o, _)| *o == v)).map_or(-1, |i| i as i32),
    };
    let note = d.notes.get(&def.code);
    ControlRow {
        code: def.code as i32,
        display,
        kind,
        key: s(&def.name),
        label: s(def.shown_name()),
        sub: s(note.cloned().unwrap_or_else(|| def.shown_description())),
        warn: note.is_some(),
        glyph: s(glyph::named(def.icon.as_deref())),
        options: if blank { strings([NO_VALUE.to_string()]) } else { strings(opts.into_iter().map(|(v, _)| def.shown_label(v))) },
        index,
        button: s(if kind == UiKind::Action { tr("Reset") } else { String::new() }),
        enabled: d.ready(),
        revision: d.revision(def.code),
        ..Default::default()
    }
}

/// The row for every display, and one per display when it is open.
fn control_rows(st: &State, key: &str, having: &[(usize, &ControlDefinition)]) -> Vec<ControlRow> {
    let def = having[0].1;
    let expanded = st.expanded.contains(key);
    let members = members(st, key);
    let shared = shared(&members);
    let action = def.kind == ControlKind::Action;
    let (kind, options, index) = match () {
        _ if action => (UiKind::None, vec![], -1),
        _ if members.is_empty() => (UiKind::Choice, vec![NO_VALUE.to_string()], 0),
        _ if shared.options.is_empty() => (UiKind::None, vec![], -1),
        _ if shared.toggle => (UiKind::Toggle, vec![], if shared.options[shared.index as usize] == "On" { 1 } else { 0 }),
        _ => (UiKind::Choice, shared.options, shared.index),
    };
    let sub = match kind {
        UiKind::None if action => tr("Open to reset one display"),
        UiKind::None => tr("Open to set each display"),
        _ if key == COLOUR => String::new(),
        _ => def.shown_description(),
    };
    let name = if key == COLOUR { tr("Colour mode") } else { def.shown_name() };
    // A look ("Warm") and "Different" aren't a monitor's own labels.
    let option = |text: &String| {
        let own = members.first().filter(|_| key != COLOUR).and_then(|m| Some((m.def, m.options.iter().find(|(_, l)| l == text)?.0)));
        own.map_or_else(|| tr(text), |(def, value)| def.shown_label(value))
    };
    let mut rows = vec![ControlRow {
        code: def.code as i32,
        display: EVERY,
        kind,
        key: s(key),
        label: s(&name),
        sub: s(sub),
        glyph: s(glyph::named(def.icon.as_deref())),
        expandable: true,
        expanded,
        options: strings(options.iter().map(option)),
        index,
        enabled: !members.is_empty(),
        revision: having.iter().map(|(i, d)| st.displays[*i].revision(d.code)).sum(),
        ..Default::default()
    }];
    if expanded {
        for (i, def) in having {
            let d = &st.displays[*i];
            let (sub, warn) = kid_sub(st, d, def.code);
            let row = control_row(d, *i as i32, def);
            rows.push(ControlRow { kid: true, key: s(key), setting: s(&name), label: s(d.shown_name()), sub, warn, ..row });
        }
    }
    rows
}

fn colour_rows(st: &State) -> Vec<ControlRow> {
    if st.shown() != Shown::All {
        let (d, i) = one(st);
        let row = |def| {
            let row = own_row(st, d, i, def);
            let sub = if d.ready() && !row.warn { s("") } else { row.sub.clone() };
            ControlRow { key: s(COLOUR), label: s(tr("Colour mode")), sub, ..row }
        };
        return d.def(COLOUR_MODE).filter(|d| d.is_visible()).map(row).into_iter().collect();
    }
    let having: Vec<_> = st.shown_displays().into_iter().filter_map(|i| Some((i, st.displays[i].def(COLOUR_MODE)?))).collect();
    match having[..] {
        [] => vec![],
        [(i, def)] => {
            let (sub, warn) = only_sub(st, &st.displays[i], COLOUR_MODE);
            vec![ControlRow { key: s(COLOUR), label: s(tr("Colour mode")), sub, warn, ..control_row(&st.displays[i], i as i32, def) }]
        }
        _ => control_rows(st, COLOUR, &having),
    }
}

/// Every display's input, for "All displays": one button brings them all to this PC.
fn input_rows(st: &State) -> Vec<ControlRow> {
    if st.shown() != Shown::All {
        return vec![];
    }
    let having: Vec<usize> =
        st.shown_displays().into_iter().filter(|i| st.displays[*i].def(INPUT).is_some_and(ControlDefinition::is_visible)).collect();
    let choice = |i: usize| {
        let d = &st.displays[i];
        let current = d.value(INPUT).and_then(|v| u8::try_from(v).ok());
        ControlRow { display: i as i32, ..input_choice(st, d, current, d.ready(), "Input", true) }
    };
    match having[..] {
        [] => return vec![],
        [i] => {
            let (sub, warn) = only_sub(st, &st.displays[i], INPUT);
            return vec![ControlRow { label: s(tr("Input")), sub, warn, glyph: s(glyph::named(Some("input"))), ..choice(i) }];
        }
        _ => {}
    }
    let ready: Vec<&Display> = having.iter().map(|i| &st.displays[*i]).filter(|d| d.ready()).collect();
    let here = ready.iter().all(|d| d.value(INPUT) == st.this_pc(d).map(u16::from));
    let expanded = st.expanded.contains("Input");
    let mut rows = vec![ControlRow {
        code: INPUT as i32,
        display: EVERY,
        kind: UiKind::Action,
        key: s("Input"),
        label: s(tr("Input")),
        sub: s(match (ready.is_empty(), here) {
            (true, _) => String::new(),
            (_, true) => tr("All showing this PC"),
            _ => tr("Some show another device"),
        }),
        glyph: s(glyph::named(Some("input"))),
        expandable: true,
        expanded,
        button: s(tr("All to this PC")),
        enabled: !ready.is_empty() && !here,
        ..Default::default()
    }];
    if expanded {
        for i in having {
            let (sub, warn) = kid_sub(st, &st.displays[i], INPUT);
            rows.push(ControlRow { kid: true, setting: s(tr("Input")), sub, warn, ..choice(i) });
        }
    }
    rows
}

/// A list of the display's inputs. `mark` says which one is this PC's.
fn input_choice(st: &State, d: &Display, current: Option<u8>, enabled: bool, key: &str, mark: bool) -> ControlRow {
    let inputs = inputs(d);
    let here = st.this_pc(d).filter(|_| mark);
    let text = |i: &InputOption| if Some(i.code) == here { trf("{0} (this PC)", &[&i.shown_label()]) } else { i.shown_label() };
    ControlRow {
        code: INPUT as i32,
        kind: UiKind::Choice,
        key: s(key),
        label: s(d.shown_name()),
        options: if enabled { strings(inputs.iter().map(text)) } else { strings([NO_VALUE.to_string()]) },
        index: if enabled { current.and_then(|c| inputs.iter().position(|i| i.code == c)).map_or(-1, |i| i as i32) } else { 0 },
        enabled,
        revision: d.revision(INPUT),
        ..Default::default()
    }
}

/// The Monitor tab's settings of one display, in its profile's order (codes named in the finder last).
fn settings(d: &Display) -> impl Iterator<Item = &ControlDefinition> {
    let order = &d.profile.control_order;
    let mut defs: Vec<&ControlDefinition> = d
        .controls
        .controls
        .values()
        .filter(|def| def.is_visible() && !DISPLAY_CODES.contains(&def.code) && def.kind != ControlKind::Range)
        .collect();
    defs.sort_by_key(|def| (order.iter().position(|c| *c == def.code).unwrap_or(usize::MAX), def.code));
    defs.into_iter()
}

fn monitor_groups(st: &State) -> Vec<(String, Vec<ControlRow>)> {
    let titles = [
        tr("Picture"),
        tr("Ports"),
        tr("On-screen menu"),
        tr("More settings"),
        tr("Reset and restore"),
        tr("Suggested settings"),
        tr("Tools"),
    ];
    let mut groups: Vec<(String, Vec<ControlRow>)> = titles
        .into_iter()
        .map(|title| (title, vec![]))
        .collect();
    let slot = |def: &ControlDefinition| match (def.kind, def.group) {
        (ControlKind::Action, _) | (_, Some(Group::Reset)) => 4,
        (_, Some(Group::Picture)) => 0,
        (_, Some(Group::Ports)) => 1,
        (_, Some(Group::Osd)) => 2,
        _ => 3,
    };
    // The tab is about monitors: the laptop screen has none of this, and next to it a single monitor stands alone.
    let shown: Vec<usize> = st.shown_displays().into_iter().filter(|i| !st.displays[*i].info.built_in).collect();
    if shown.len() < 2 {
        let (d, i) = shown.first().map_or_else(|| one(st), |i| (&st.displays[*i], *i as i32));
        if d.info.built_in {
            return vec![];
        }
        for def in settings(d) {
            groups[slot(def)].1.push(own_row(st, d, i, def));
        }
        groups[4].1.push(tool_row(d, i, RESTORE));
        groups[5].1.extend(suggested_rows(d, i, false));
        groups[6].1.push(tool_row(d, i, FINDER));
    } else {
        // The same setting on several displays is one row, matched by name.
        let mut names: Vec<(&str, Vec<(usize, &ControlDefinition)>)> = vec![];
        for i in &shown {
            for def in settings(&st.displays[*i]) {
                match names.iter_mut().find(|(n, _)| *n == def.name) {
                    Some((_, having)) => having.push((*i, def)),
                    None => names.push((&def.name, vec![(*i, def)])),
                }
            }
        }
        for (name, having) in names {
            let rows = &mut groups[slot(having[0].1)].1;
            if let [(i, def)] = having[..] {
                let d = &st.displays[i];
                let row = own_row(st, d, i as i32, def);
                let only = trf("Only on {0}", &[&d.shown_name()]);
                rows.push(if row.warn || !d.ready() { row } else { ControlRow { sub: s(only), ..row } });
            } else {
                rows.extend(control_rows(st, name, &having));
            }
        }
        for i in &shown {
            groups[5].1.extend(suggested_rows(&st.displays[*i], *i as i32, true));
        }
        for (slot, code) in [(4, RESTORE), (6, FINDER)] {
            let bar = tool_row(&st.placeholder, EVERY, code);
            let expanded = st.expanded.contains(bar.key.as_str());
            let sub = s(if code == RESTORE { tr("Open to restore one display") } else { tr("Open to choose a display") });
            groups[slot].1.push(ControlRow { kind: UiKind::None, expandable: true, expanded, enabled: true, sub, ..bar.clone() });
            for i in shown.iter().filter(|_| expanded) {
                let d = &st.displays[*i];
                let (state, warn) = kid_sub(st, d, 0);
                let row = tool_row(d, *i as i32, code);
                let sub = if code == RESTORE && d.ready() { row.sub.clone() } else { state };
                let setting = row.label.clone();
                groups[slot].1.push(ControlRow { kid: true, setting, label: s(d.shown_name()), sub, warn, ..row });
            }
        }
    }
    groups.retain(|(_, rows)| !rows.is_empty());
    groups
}

/// What other monitors of the brand have on the same codes, to try; and a way back once some are in use.
fn suggested_rows(d: &Display, display: i32, several: bool) -> Vec<ControlRow> {
    let on = |text: &str| s(if several { format!("{} · {text}", d.shown_name()) } else { text.into() });
    let row = |code, key: &str, label: &str, sub, glyph, button: &str| ControlRow {
        code,
        display,
        kind: UiKind::Action,
        key: s(key),
        label: s(label),
        sub,
        glyph: s(glyph),
        button: s(button),
        enabled: d.ready(),
        ..Default::default()
    };
    let defs = || d.controls.controls.values().filter(|def| def.suggested_by.is_some());
    let mut rows: Vec<ControlRow> = defs()
        .filter(|def| def.safety == SafetyClass::Suggested)
        .map(|def| {
            let sub = on(&def.shown_description());
            row(def.code.into(), &def.name, &def.shown_name(), sub, glyph::named(def.icon.as_deref()), &tr("Try…"))
        })
        .collect();
    let used: Vec<String> = defs().filter(|def| def.is_visible()).map(ControlDefinition::shown_name).collect();
    if !used.is_empty() {
        let key = "Stop using suggested settings";
        rows.push(row(DROP, key, &tr("Stop using suggested settings"), on(&used.join(", ")), glyph::named(Some("reset")), &tr("Stop")));
    }
    rows
}

/// The per-display actions that aren't monitor codes.
fn tool_row(d: &Display, display: i32, code: i32) -> ControlRow {
    let (key, label, sub, glyph, button) = if code == RESTORE {
        let sub = match &d.backup {
            Some(time) => trf("Saved {0}, before the last reset", &[time]),
            None => tr("No backup yet. One is saved before each reset"),
        };
        ("Restore backup", tr("Restore backup"), sub, glyph::named(Some("reset")), tr("Restore…"))
    } else {
        let sub = tr("Look for settings your monitor supports but doesn't list");
        ("Find hidden settings", tr("Find hidden settings"), sub, glyph::SEARCH, tr("Open"))
    };
    ControlRow {
        code,
        display,
        kind: UiKind::Action,
        key: s(key),
        label: s(label),
        sub: s(sub),
        glyph: s(glyph),
        button: s(button),
        enabled: d.ready() && (code != RESTORE || d.backup.is_some()),
        ..Default::default()
    }
}

fn sync_groups(app: &App, groups: Vec<(String, Vec<ControlRow>)>) {
    let current = app.get_monitor_groups();
    if current.row_count() == groups.len() && current.iter().zip(&groups).all(|(c, (title, _))| c.title == *title) {
        for (i, (_, rows)) in groups.into_iter().enumerate() {
            let Some(group) = current.row_data(i) else { continue };
            let title = group.title.clone();
            sync(group.rows, rows, |rows| current.set_row_data(i, ControlGroup { title, rows }));
        }
        return;
    }
    let groups = groups.into_iter().map(|(title, rows)| ControlGroup { title: s(title), rows: ModelRc::new(VecModel::from(rows)) });
    app.set_monitor_groups(ModelRc::new(VecModel::from(groups.collect::<Vec<_>>())));
}

fn preset_summary(d: &Display, p: &tvc_core::store::Preset) -> String {
    let mode = p.colour_mode.and_then(|m| d.def(COLOUR_MODE).map(|def| def.shown_label(m as u16)));
    let contrast = d.def(CONTRAST).map(|_| trf("contrast {0}", &[&p.contrast]));
    [Some(trf("Brightness {0}", &[&p.brightness])), contrast, mode].into_iter().flatten().collect::<Vec<_>>().join(", ")
}

fn render_presets(app: &App, st: &State) {
    let shown = st.shown_displays();
    let summary = |night: bool| match st.shown() {
        Shown::Nothing => NO_VALUE.to_string(),
        Shown::All => tr("Each display's own values"),
        Shown::One(i) => {
            let saved = st.display_settings(&st.displays[i]);
            preset_summary(&st.displays[i], if night { &saved.night } else { &saved.day })
        }
    };
    sync(
        app.get_presets(),
        vec![
            PresetRow { name: s(tr("Day")), glyph: s(glyph::SUN), summary: s(summary(false)) },
            PresetRow { name: s(tr("Night")), glyph: s(glyph::MOON), summary: s(summary(true)) },
        ],
        |m| app.set_presets(m),
    );
    app.set_preset_edit_index(i32::from(st.editing_night));
    app.set_preset_edit_hint(s(match st.shown() {
        Shown::Nothing => tr("For each display on its own"),
        Shown::All => tr("Set each display so they look equally bright"),
        Shown::One(i) => trf("For {0} only", &[&st.displays[i].shown_name()]),
    }));
    let edits = shown
        .into_iter()
        .map(|i| {
            let d = &st.displays[i];
            let saved = st.display_settings(d);
            let p = if st.editing_night { saved.night } else { saved.day };
            let max = |code| d.reading(code).map_or(100.0, |r| r.max.max(1) as f32);
            let (kind, text) = condition(st, d);
            PresetEdit {
                display: i as i32,
                name: s(d.shown_name()),
                warning: s(if kind == 1 { text } else { String::new() }),
                enabled: d.ready(),
                brightness: p.brightness as f32,
                brightness_max: max(BRIGHTNESS),
                has_contrast: d.def(CONTRAST).is_some(),
                contrast: p.contrast as f32,
                contrast_max: max(CONTRAST),
            }
        })
        .collect();
    sync(app.get_preset_edits(), edits, |m| app.set_preset_edits(m));
}

pub fn render(app: &App, st: &State) {
    let all = st.shown() == Shown::All;
    let (d, _) = one(st);
    let ready = st.shown_displays().iter().any(|i| st.displays[*i].ready());

    let (header_glyph, name, kind, status) = header(st);
    app.set_header_glyph(s(header_glyph));
    app.set_model_name(s(name));
    app.set_status_kind(kind);
    app.set_status_glyph(s(match kind {
        0 => glyph::CONNECTED,
        1 => glyph::WARNING,
        _ if status == tr("Asleep") => glyph::MOON,
        _ if st.scanned && st.shown() == Shown::Nothing => glyph::NOT_FOUND,
        _ => glyph::CONNECTING,
    }));
    app.set_status_text(s(status));
    let picker = picker(st);
    app.set_can_pick(st.scanned && !picker.is_empty());
    sync(app.get_displays(), picker, |m| app.set_displays(m));
    app.set_connected(ready);
    app.set_banner(banner(st));
    app.set_progress(s(progress(st)));

    // Display tab
    sync(app.get_main_ranges(), range_rows(st), |m| app.set_main_ranges(m));
    let mut notes: Vec<String> = [BRIGHTNESS, CONTRAST].iter().filter(|_| !all).filter_map(|c| d.notes.get(c).cloned()).collect();
    let laptop = !all && d.info.built_in;
    if laptop && d.ready() {
        notes.push(tr("Laptop screens only offer brightness."));
    }
    if !all {
        notes.extend(unready(st, d).map(|(why, _)| why.to_string()));
    }
    app.set_range_note(s(notes.join("\n")));
    render_presets(app, st);
    app.set_single(!all);
    let input_visible = !all && d.def(INPUT).is_some_and(ControlDefinition::is_visible);
    let here = st.this_pc(d).filter(|_| d.ready());
    sync(
        app.get_inputs(),
        inputs(d)
            .iter()
            .filter(|_| input_visible)
            .map(|i| InputItem { code: i.code as i32, label: s(i.shown_label()), this_pc: Some(i.code) == here })
            .collect(),
        |m| app.set_inputs(m),
    );
    app.set_active_input(d.value(INPUT).map_or(-1, |v| v as i32));
    sync(app.get_input_rows(), input_rows(st), |m| app.set_input_rows(m));
    sync(app.get_colour_rows(), colour_rows(st), |m| app.set_colour_rows(m));
    let gains: Vec<RangeRow> = GAINS
        .iter()
        .zip([tr("Red"), tr("Green"), tr("Blue")])
        .filter(|(c, _)| !all && d.def(**c).is_some())
        .map(|(c, l)| range_row(d, one(st).1, *c, &l, ""))
        .collect();
    let custom = d.value(COLOUR_MODE) == Some(d.profile.custom_colour_mode as u16);
    app.set_custom_colour_shown(!gains.is_empty());
    app.set_custom_colour_available(custom);
    let custom_label = d.def(COLOUR_MODE).map(|def| def.shown_label(d.profile.custom_colour_mode as u16)).unwrap_or_default();
    app.set_custom_colour_hint(s(if custom {
        tr("Red, green and blue gain")
    } else {
        trf("Available in {0} colour mode", &[&custom_label])
    }));
    sync(app.get_custom_colour(), gains, |m| app.set_custom_colour(m));

    // Monitor tab
    app.set_monitor_tab(!laptop);
    sync_groups(app, monitor_groups(st));

    // Settings tab
    sync(
        app.get_setup_hints(),
        st.setup_hints
            .iter()
            .map(|h| {
                let run = st.setup_runs.get(h.id);
                SetupHint {
                    id: s(h.id),
                    title: s(&h.title),
                    message: s(&h.message),
                    command: s(&h.command),
                    action: s(h.fix.as_ref().map_or("", |f| f.label.as_str())),
                    busy: run.is_some_and(|r| r.running || r.checking),
                    result: s(run.map_or("", |r| r.result.as_str())),
                }
            })
            .collect(),
        |m| app.set_setup_hints(m),
    );
    app.set_background_mode(st.settings.background_mode);
    app.set_background_description(s(if cfg!(target_os = "macos") {
        tr("Keep the menu bar icon and keyboard shortcuts running after you close the window")
    } else {
        tr("Keep the tray icon and keyboard shortcuts running after you close the window")
    }));
    app.set_start_label(s(crate::platform::autostart::label()));
    app.set_start_description(s(match (st.settings.background_mode, cfg!(windows)) {
        (true, true) => tr("Starts in the background when you sign in"),
        (true, false) => tr("Starts in the background when you log in"),
        (false, true) => tr("Opens the window when you sign in"),
        (false, false) => tr("Opens the window when you log in"),
    }));
    app.set_start_with_os(st.settings.start_with_windows);
    let this_pc = st
        .present()
        .into_iter()
        .filter(|i| !st.displays[*i].info.built_in)
        .map(|i| {
            let d = &st.displays[i];
            let sub = s(st.connection(d));
            ControlRow { display: i as i32, sub, ..input_choice(st, d, st.this_pc(d), true, "This PC's input", false) }
        })
        .collect();
    sync(app.get_this_pc_rows(), this_pc, |m| app.set_this_pc_rows(m));
    app.set_shortcut_targets(strings(TARGETS.iter().map(|t| target_label(*t))));
    app.set_shortcut_target(TARGETS.iter().position(|t| *t == st.settings.shortcut_target).unwrap_or(0) as i32);
    let has_laptop = st.present().iter().any(|i| st.displays[*i].info.built_in);
    app.set_can_follow_laptop(crate::platform::brightness_keys::SUPPORTED || has_laptop && tvc_ddc::CAN_WATCH_BUILT_IN);
    app.set_follow_laptop(st.settings.follow_laptop);
    app.set_auto_target(i32::from(st.settings.auto_target != Target::All));
    app.set_shortcuts_description(s(if !st.hotkeys_available {
        tr("This desktop doesn't let apps register global shortcuts. See System setup above.")
    } else if st.settings.background_mode {
        tr("Shortcuts work whenever ThinkVision Control is running.")
    } else {
        tr("Shortcuts work while Run in background is on. Turn it on to use them.")
    }));
    sync(app.get_hotkeys(), hotkey_rows(st), |m| app.set_hotkeys(m));
    app.set_version(s(env!("CARGO_PKG_VERSION")));
    app.set_profile_text(s(tr("Built with Slint")));

    render_auto(app, st);
    render_finder(app, st);
    render_languages(app, st);
}

/// Settings → Language: System, then each shipped language in its own name (never translated).
fn render_languages(app: &App, st: &State) {
    let names = std::iter::once(tr("System")).chain(LANGUAGES.iter().map(|(_, name)| name.to_string()));
    app.set_languages(strings(names));
    let chosen = st.settings.language.as_deref();
    let index = chosen.and_then(|code| LANGUAGES.iter().position(|(c, _)| *c == code)).map_or(0, |i| i as i32 + 1);
    app.set_language_index(index);
}

/// "Shortcuts control". Only Windows says which display the pointer is on.
pub const TARGETS: &[Target] = &[
    Target::Chosen,
    Target::All,
    #[cfg(windows)]
    Target::Pointer,
];

fn target_label(target: Target) -> String {
    match target {
        Target::Chosen => tr("Display chosen in the app"),
        Target::All => tr("All displays"),
        Target::Pointer => tr("Display under the pointer"),
    }
}

fn hotkey_rows(st: &State) -> Vec<HotkeyRow> {
    use tvc_core::hotkey::Action;
    Action::ALL
        .iter()
        .map(|a| {
            let text = st.settings.hotkeys.get(a).cloned().unwrap_or_default();
            let failed = st.settings.background_mode && st.hotkeys_available && st.failed_hotkeys.contains(a);
            HotkeyRow {
                label: s(tr(a.label())),
                keys: strings(keycaps(&text)),
                warning: s(if failed { tr("Another app is using this shortcut") } else { String::new() }),
            }
        })
        .collect()
}

/// "Ctrl+Alt+Up" → ["Ctrl", "Alt", "↑"], with per-OS modifier names.
pub fn keycaps(gesture: &str) -> Vec<String> {
    gesture
        .split('+')
        .filter(|p| !p.is_empty())
        .map(|p| {
            match p {
                "Up" => "↑",
                "Down" => "↓",
                "Left" => "←",
                "Right" => "→",
                "Win" if cfg!(target_os = "macos") => "Cmd",
                "Win" if cfg!(target_os = "linux") => "Super",
                "Alt" if cfg!(target_os = "macos") => "Option",
                other => other,
            }
            .to_string()
        })
        .collect()
}

fn render_finder(app: &App, st: &State) {
    let f = &st.finder;
    let display = st.finder_display.map(|i| &st.displays[i]);
    app.set_finder_connected(display.is_some_and(Display::ready));
    app.set_finder_display(s(display.filter(|_| st.present().len() > 1).map(Display::shown_name).unwrap_or_default()));
    app.set_finder_busy(f.busy);
    app.set_finder_status(match (&f.status, f.busy) {
        (_, true) => Banner { visible: true, severity: Severity::Info, title: s(tr("Reading the monitor…")), ..Default::default() },
        (Some((severity, text)), _) => Banner { visible: true, severity: *severity, title: s(text), ..Default::default() },
        (None, _) => Banner::default(),
    });
    app.set_finder_snapshot_text(s(match f.snapshot_count {
        Some(n) => trf("Snapshot taken ({0} codes)", &[&n]),
        None => tr("Reads the current value of every code the monitor reports"),
    }));
    app.set_finder_can_compare(f.snapshot_count.is_some());
    sync(
        app.get_finder_changes(),
        f.changes
            .iter()
            .map(|c| {
                let named = display.and_then(|d| d.def(c.code)).filter(|d| d.safety != SafetyClass::ReadOnlyUntilNamed);
                let name = named.map(ControlDefinition::shown_name).unwrap_or_else(|| trf("Unknown {0}", &[&format!("0x{:02X}", c.code)]));
                FinderChange { code: c.code as i32, text: s(format!("0x{:02X} ({name}): {} → {}", c.code, c.before, c.after)) }
            })
            .collect(),
        |m| app.set_finder_changes(m),
    );
    app.set_finder_selected(f.selected.map_or(-1, |i| i as i32));
    app.set_finder_name(s(&f.name));
    // A refilled form gets a fresh model, so the label fields are rebuilt instead of keeping text typed for the
    // previous change (an edited LineEdit no longer follows its binding). The name field listens to `finder-form`.
    let refilled = app.get_finder_form() != f.form;
    app.set_finder_form(f.form);
    let values: Vec<FinderValue> =
        f.values.iter().map(|(_, caption, label)| FinderValue { caption: s(caption), label: s(label) }).collect();
    if refilled {
        app.set_finder_values(ModelRc::new(VecModel::from(values)));
    } else {
        sync(app.get_finder_values(), values, |m| app.set_finder_values(m));
    }
}

/// Automatic Day/Night: the mode, the remembered times and place, and a line saying what happens next.
fn render_auto(app: &App, st: &State) {
    use tvc_core::schedule::AutoMode;
    let hhmm = |m: u16| format!("{:02}:{:02}", m / 60, m % 60);
    let (day, night) = st.settings.auto_times;
    app.set_auto_mode(match st.settings.auto_day_night {
        AutoMode::Off => 0,
        AutoMode::Times { .. } => 1,
        AutoMode::Sun { .. } => 2,
    });
    app.set_auto_day(s(hhmm(day)));
    app.set_auto_night(s(hhmm(night)));
    let (lat, lon) = st.settings.auto_location.map_or((String::new(), String::new()), |(a, b)| (format!("{a:.4}"), format!("{b:.4}")));
    app.set_auto_lat(s(lat));
    app.set_auto_lon(s(lon));
    let summary = match st.settings.auto_day_night {
        AutoMode::Off => String::new(),
        AutoMode::Times { day, night } => trf("Day preset at {0}, Night preset at {1}.", &[&hhmm(day), &hhmm(night)]),
        AutoMode::Sun { lat, lon } => {
            let offset = crate::localtime::utc_offset();
            let today = civil_date((crate::localtime::unix_now() + offset as i64).div_euclid(86_400));
            match tvc_core::solar::sun_times(today.0, today.1, today.2, lat, lon) {
                Some((rise, set)) => {
                    let local = |m: u32| hhmm(((m as i64 + offset as i64 / 60).rem_euclid(1440)) as u16);
                    trf("Today: Day preset at sunrise {0}, Night preset at sunset {1}.", &[&local(rise), &local(set)])
                }
                None => tr("No sunrise or sunset there today; nothing changes until there is."),
            }
        }
    };
    app.set_auto_note(s(if st.auto_note.is_empty() { summary } else { st.auto_note.clone() }));
}

/// Days since 1970-01-01 → (year, month, day), proleptic Gregorian (H. Hinnant's civil_from_days).
fn civil_date(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::{hp, laptop, lenovo, state};

    /// A laptop screen next to one monitor: both on the shared slider, and the monitor's settings stay the monitor's.
    #[test]
    fn a_laptop_screen_only_joins_brightness() {
        let mut st = state(vec![hp(), laptop()]);
        st.settings.selected = "all".into();
        let rows = range_rows(&st);
        assert_eq!(rows.iter().map(|r| (r.code as u8, r.display, r.kid)).collect::<Vec<_>>(),
            [(BRIGHTNESS, EVERY, false), (BRIGHTNESS, 0, true), (BRIGHTNESS, 1, true), (CONTRAST, 0, false)]);
        assert_eq!(rows[0].sub, "Keeps the difference"); // 90 and 93
        assert_eq!(rows[3].sub, "Only on HP E243");
        assert_eq!((input_rows(&st).len(), colour_rows(&st).len()), (1, 1));
        let settings: Vec<ControlRow> = monitor_groups(&st).into_iter().flat_map(|(_, rows)| rows).collect();
        assert!(settings.iter().all(|r| r.display == 0));

        st.settings.selected = "auodf87".into();
        assert_eq!(range_rows(&st).len(), 1);
        assert!(monitor_groups(&st).is_empty() && colour_rows(&st).is_empty() && inputs(&st.displays[1]).is_empty());
    }

    /// A laptop without brightness control says so, and isn't told to turn on DDC/CI.
    #[test]
    fn an_unavailable_laptop_screen_gives_its_reason() {
        let mut st = state(vec![laptop()]);
        st.displays[0].status = MonitorStatus::NotFound;
        st.displays[0].failure = Some(LinkFailure::UnsupportedPort);
        st.displays[0].shown_status = Some((MonitorStatus::NotFound, Some(LinkFailure::UnsupportedPort)));
        assert!(header(&st).3.contains("doesn't let apps"));
        assert!(!banner(&st).visible);
        assert!(!range_rows(&st)[0].enabled);
    }

    /// Restoring asks first, and there is nothing to press without a backup.
    #[test]
    fn restore_needs_a_backup() {
        let mut hp = hp();
        assert!(!tool_row(&hp, 0, RESTORE).enabled);
        hp.backup = Some("2026-12-23 14:05".into());
        let row = tool_row(&hp, 0, RESTORE);
        assert!(row.enabled && row.sub.contains("2026-12-23 14:05"));
    }

    /// A card that can't be used says why, and a capability read shows progress instead of nothing.
    #[test]
    fn a_disabled_card_says_why_and_a_read_shows_progress() {
        let mut st = state(vec![lenovo()]);
        assert_eq!(progress(&st), "");
        st.displays[0].reading_caps = true;
        assert_eq!(progress(&st), "Reading the settings of P32p-20…");
        st.displays[0].reading_caps = false;
        st.displays[0].status = MonitorStatus::NotResponding;
        let groups = monitor_groups(&st).into_iter().filter(|(title, _)| title != "Suggested settings");
        let rows: Vec<ControlRow> = groups.flat_map(|(_, rows)| rows).filter(|r| r.code > 0).collect();
        assert!(!rows.is_empty() && rows.iter().all(|r| !r.enabled && r.warn && r.sub.ends_with("DDC/CI looks off")));
        assert!(colour_rows(&st)[0].sub.ends_with("DDC/CI looks off"));
        st.displays[0].status = MonitorStatus::Connecting;
        st.displays[0].shown_status = Some((MonitorStatus::Connecting, None));
        assert_eq!(colour_rows(&st)[0].sub, "USB-C · Looking for its controls…");
        assert_eq!(progress(&st), "Reading the settings of P32p-20…");
    }

    /// One list for several displays must send each its own code for the same name.
    #[test]
    fn a_shared_colour_sends_each_display_its_own_code() {
        let st = state(vec![hp(), lenovo()]);
        let row = &colour_rows(&st)[0];
        let labels: Vec<String> = row.options.iter().map(|o| o.to_string()).collect();
        assert_eq!(labels, ["Neutral", "Cool", "Custom"].map(String::from).iter().fold(vec!["Warm".to_string()], |mut v, l| { v.push(l.clone()); v }));
        assert_eq!(labels[row.index as usize], "Neutral");
        assert_eq!(shared_changes(&st, COLOUR, 2), [(0, COLOUR_MODE, 0x08), (1, COLOUR_MODE, 0x05)]);
    }

    /// Displays that disagree show "Different", and picking that entry must not write anything.
    #[test]
    fn different_values_write_nothing_until_a_real_choice() {
        let mut st = state(vec![hp(), lenovo()]);
        st.displays[0].set_value(COLOUR_MODE, tvc_core::link::VcpReading { current: 0x08, max: 11 });
        let row = &colour_rows(&st)[0];
        assert_eq!((row.index, row.options.row_data(0).unwrap().as_str()), (0, "Different"));
        assert!(shared_changes(&st, COLOUR, 0).is_empty());
        assert_eq!(shared_changes(&st, COLOUR, 1), [(0, COLOUR_MODE, 0x04), (1, COLOUR_MODE, 0x0E)]);
    }

    /// A display with DDC/CI off keeps its rows (disabled, saying why) and is left out of shared changes.
    #[test]
    fn a_silent_display_is_shown_but_not_written() {
        let mut st = state(vec![hp(), lenovo()]);
        st.displays[0].status = MonitorStatus::NotResponding;
        st.displays[0].shown_status = Some((MonitorStatus::NotResponding, None));
        let rows = range_rows(&st);
        assert_eq!(rows.iter().filter(|r| r.kid).count(), 2);
        assert!(rows[0].enabled && !rows[1].enabled && rows[1].warn && rows[2].enabled);
        assert_eq!(rows[1].sub, "HDMI · DDC/CI looks off");
        assert_eq!(shared_changes(&st, COLOUR, 0), [(1, COLOUR_MODE, 0x0E)]);
        assert!(banner(&st).title.contains("HP E243"));
        assert_eq!(header(&st).3, "2 connected · 1 needs DDC/CI turned on");
    }

    /// With nothing connected every control is still there, disabled and without a value.
    #[test]
    fn the_placeholder_shows_disabled_controls() {
        let st = state(vec![]);
        let ranges = range_rows(&st);
        assert_eq!(ranges.len(), 2);
        assert!(ranges.iter().all(|r| !r.enabled));
        let settings: Vec<ControlRow> = monitor_groups(&st).into_iter().flat_map(|(_, rows)| rows).collect();
        assert!(settings.len() > 4 && settings.iter().all(|r| !r.enabled));
        assert!(inputs(&st.placeholder).iter().map(|i| i.label.as_str()).eq(["HDMI", "DisplayPort"]));
    }

    /// A setting only one display has is that display's own row; a factory reset is never one click for several.
    #[test]
    fn monitor_settings_merge_by_name() {
        let st = state(vec![hp(), lenovo()]);
        let rows: Vec<ControlRow> = monitor_groups(&st).into_iter().flat_map(|(_, rows)| rows).collect();
        let reset = rows.iter().find(|r| r.key == "Factory reset").unwrap();
        assert!(reset.kind == UiKind::None && reset.expandable);
        let only: Vec<&ControlRow> = rows.iter().filter(|r| r.sub.starts_with("Only on ")).collect();
        assert!(only.iter().any(|r| r.display == 1 && r.sub == "Only on P32p-20" && !r.expandable));
    }

    /// The HP E243 reports a picture mode missing from its own list; the box must not be empty.
    #[test]
    fn an_unlisted_current_value_is_shown() {
        let mut hp = hp();
        hp.set_value(0xDC, tvc_core::link::VcpReading { current: 0, max: 11 });
        let row = control_row(&hp, 0, hp.def(0xDC).unwrap());
        assert_eq!(row.options.row_data(row.index as usize).unwrap(), "Text");
    }

    /// A suggestion is offered apart from the real settings, and once in use there is a way back.
    #[test]
    fn suggested_settings_have_their_own_group() {
        let rows = |st: &State| -> Vec<(String, String, i32)> {
            let all = monitor_groups(st).into_iter();
            all.flat_map(|(t, rows)| rows.into_iter().map(move |r| (t.clone(), r.label.to_string(), r.code))).collect()
        };
        let mut st = state(vec![hp()]);
        assert!(rows(&st).contains(&("Suggested settings".into(), "Dynamic Contrast".into(), 0xEA)));
        assert!(!rows(&st).iter().any(|r| r.2 == DROP));

        let controls = std::sync::Arc::make_mut(&mut st.displays[0].controls);
        controls.controls.get_mut(&0xEA).unwrap().safety = SafetyClass::Normal;
        assert!(rows(&st).contains(&("Picture".into(), "Dynamic Contrast".into(), 0xEA)));
        assert!(rows(&st).iter().any(|r| r.0 == "Suggested settings" && r.2 == DROP));
    }

    /// An input the profile doesn't know is still offered, or a display could lose one.
    #[test]
    fn every_advertised_input_is_offered() {
        let labels: Vec<String> = inputs(&hp()).into_iter().map(|i| i.label).collect();
        assert_eq!(labels, ["HDMI", "DisplayPort", "VGA"]);
    }
}

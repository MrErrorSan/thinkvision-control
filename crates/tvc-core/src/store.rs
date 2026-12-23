//! Files in the data directory, in 0.0.4's names and formats: `settings.json`, `capabilities.txt`,
//! `backup-yyyyMMdd-HHmmss[-n].json`.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use serde::de::Error as _;
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::hotkey::Action;
use crate::link::VcpReading;
use crate::profile::P32P20;
use crate::schedule::AutoMode;
use crate::{hex, parse_hex};

/// A Day/Night preset. Applied colour mode first, then brightness, then contrast.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preset {
    pub name: String,
    pub brightness: u32,
    pub contrast: u32,
    pub colour_mode: Option<u8>,
}

/// What the app remembers about one display.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplaySettings {
    pub day: Preset,
    pub night: Preset,
    /// The input this PC is on; None = work it out from the connection.
    pub this_pc_input: Option<u8>,
}

/// Which displays a shortcut or the schedule acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// The display (or "All displays") chosen in the window.
    Chosen,
    All,
    /// The display under the mouse pointer.
    Pointer,
}

/// `Settings::selected` for "All displays".
pub const ALL_DISPLAYS: &str = "all";

/// Not `Eq`: [`AutoMode::Sun`] holds floats.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Gesture text per action; "" = not set. Always has all 11 actions.
    pub hotkeys: BTreeMap<Action, String>,
    /// `day`, `night` and `this_machine_input` are from before several displays: they belong to the P32p-20 and
    /// seed its entry in `displays`.
    pub day: Preset,
    pub night: Preset,
    pub this_machine_input: u8,
    pub start_with_windows: bool,
    pub background_mode: bool,
    /// automatic Day/Night; Off unless the user turns it on.
    pub auto_day_night: AutoMode,
    /// The last Day/Night times chosen (minutes after local midnight), kept while another mode is on so the
    /// settings UI can offer them again. Saved from `auto_day_night` when that is `Times`.
    pub auto_times: (u16, u16),
    /// The last location typed (latitude, longitude), kept like `auto_times`. Saved from `auto_day_night` when
    /// that is `Sun`.
    pub auto_location: Option<(f64, f64)>,
    /// By display id.
    pub displays: BTreeMap<String, DisplaySettings>,
    /// The display id chosen in the window, [`ALL_DISPLAYS`], or "" before the first choice.
    pub selected: String,
    pub shortcut_target: Target,
    pub auto_target: Target,
    /// The laptop's brightness keys move the monitors too. Off unless the user turns it on.
    pub follow_laptop: bool,
}

/// Day 07:00, Night 19:00.
pub const DEFAULT_AUTO_TIMES: (u16, u16) = (7 * 60, 19 * 60);

impl Default for Settings {
    /// A new install: background mode off.
    fn default() -> Self {
        Self {
            hotkeys: Action::ALL.into_iter().map(|a| (a, a.default_gesture().to_string())).collect(),
            day: Preset { name: "Day".into(), brightness: 60, contrast: 70, colour_mode: None },
            night: Preset { name: "Night".into(), brightness: FIRST_NIGHT, contrast: 70, colour_mode: None },
            this_machine_input: 0x11,
            start_with_windows: false,
            background_mode: false,
            auto_day_night: AutoMode::Off,
            auto_times: DEFAULT_AUTO_TIMES,
            auto_location: None,
            displays: BTreeMap::new(),
            selected: String::new(),
            shortcut_target: Target::Chosen,
            auto_target: Target::All,
            follow_laptop: false,
        }
    }
}

/// Night on a display the app hasn't seen before, in percent: clearly dimmer, never black.
const FIRST_NIGHT: u32 = 30;

impl Settings {
    /// Day and Night for a display seen for the first time: Day is how it looks now (brightness and contrast as read),
    /// Night the same but dimmer. None once it has its own, or on a P32p-20 whose user set them in an older version.
    pub fn first_values(&self, id: &str, edid_id: &str, brightness: Option<VcpReading>, contrast: Option<VcpReading>)
        -> Option<DisplaySettings> {
        let first = Settings::default();
        let old = edid_id.eq_ignore_ascii_case(P32P20) && (&self.day, &self.night) != (&first.day, &first.night);
        if old || self.displays.contains_key(id) {
            return None;
        }
        let mut settings = self.display(id, edid_id);
        if let Some(r) = brightness {
            let percent = |p: u32| u32::from(r.max) * p / 100;
            settings.night.brightness = percent(FIRST_NIGHT);
            // Dimmer than Night already: not what the user wants by day.
            settings.day.brightness = Some(u32::from(r.current)).filter(|v| *v > percent(FIRST_NIGHT)).unwrap_or(percent(first.day.brightness));
        }
        if let Some(r) = contrast {
            settings.day.contrast = r.current.into();
            settings.night.contrast = r.current.into();
        }
        Some(settings)
    }

    /// The settings for a display; its own once saved, else the starting values for its model.
    pub fn display(&self, id: &str, edid_id: &str) -> DisplaySettings {
        if let Some(saved) = self.displays.get(id) {
            return saved.clone();
        }
        let first = Settings::default();
        if edid_id.eq_ignore_ascii_case(P32P20) {
            let input = (self.this_machine_input != first.this_machine_input).then_some(self.this_machine_input);
            DisplaySettings { day: self.day.clone(), night: self.night.clone(), this_pc_input: input }
        } else {
            DisplaySettings { day: first.day, night: first.night, this_pc_input: None }
        }
    }
}

/// The folder for one display's files. The first time a P32p-20 gets one, copies of the files from before several
/// displays go in; no other model ever gets them.
pub fn display_dir(data_dir: &Path, id: &str, edid_id: &str) -> PathBuf {
    let dir = data_dir.join("displays").join(id);
    if dir.exists() || !edid_id.eq_ignore_ascii_case(P32P20) {
        return dir;
    }
    let copy = || -> io::Result<()> {
        std::fs::create_dir_all(&dir)?;
        for entry in std::fs::read_dir(data_dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == "capabilities.txt" || name == "profile.user.json" || backup_key(&name).is_some() {
                std::fs::copy(entry.path(), dir.join(&name))?;
            }
        }
        Ok(())
    };
    if let Err(e) = copy() {
        crate::log::write(&format!("Moving the saved monitor files failed: {e}"));
    }
    dir
}

/// `settings.json` in a directory. Missing → defaults; corrupt → defaults and the file is renamed `settings.json.bak`.
#[derive(Clone, Debug)]
pub struct SettingsStore {
    dir: PathBuf,
}

impl SettingsStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn load(&self) -> Settings {
        let path = self.dir.join("settings.json");
        let Ok(text) = std::fs::read_to_string(&path) else { return Settings::default() };
        let Ok(file) = serde_json::from_str::<SettingsFile>(&text) else {
            let _ = std::fs::rename(&path, self.dir.join("settings.json.bak"));
            return Settings::default();
        };
        let saved = file.hotkeys.unwrap_or_default();
        let hotkeys = Action::ALL.into_iter().map(|action| {
            let default = action.default_gesture();
            let gesture = match (action, saved.get(action.key()).map(String::as_str)) {
                (Action::BrightnessUp, Some("Ctrl+Alt+PageUp"))
                | (Action::BrightnessDown, Some("Ctrl+Alt+PageDown"))
                | (Action::ContrastUp, Some("Ctrl+Alt+Shift+PageUp"))
                | (Action::ContrastDown, Some("Ctrl+Alt+Shift+PageDown"))
                | (_, None) => default,
                (_, Some(custom)) => custom,
            };
            (action, gesture.to_string())
        }).collect();
        Settings {
            hotkeys,
            day: file.day.into(),
            night: file.night.into(),
            this_machine_input: file.this_machine_input.0,
            start_with_windows: file.start_with_windows,
            background_mode: file.background_mode,
            auto_day_night: file.auto_day_night.mode,
            auto_times: file.auto_day_night.times,
            auto_location: file.auto_day_night.location,
            displays: file.displays,
            selected: file.selected_display,
            shortcut_target: file.shortcut_target,
            auto_target: file.auto_target,
            follow_laptop: file.follow_laptop,
        }
    }

    /// Atomic: writes `settings.json.tmp`, then moves it over `settings.json`.
    pub fn save(&self, settings: &Settings) -> io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let file = SettingsFileOut {
            hotkeys: Hotkeys(&settings.hotkeys),
            day: PresetFile::from(&settings.day),
            night: PresetFile::from(&settings.night),
            this_machine_input: HexByte(settings.this_machine_input),
            start_with_windows: settings.start_with_windows,
            background_mode: settings.background_mode,
            auto_day_night: AutoFileOut::from(settings),
            displays: settings.displays.iter().map(|(id, d)| (id.as_str(), DisplayFile {
                day: PresetFile::from(&d.day),
                night: PresetFile::from(&d.night),
                this_pc_input: d.this_pc_input.map(HexByte),
            })).collect(),
            selected_display: &settings.selected,
            shortcut_target: target_name(settings.shortcut_target),
            auto_target: target_name(settings.auto_target),
            follow_laptop: settings.follow_laptop,
        };
        let path = self.dir.join("settings.json");
        let temp = self.dir.join("settings.json.tmp");
        std::fs::write(&temp, serde_json::to_string_pretty(&file).map_err(io::Error::other)?)?;
        std::fs::rename(&temp, &path)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SettingsFile {
    #[serde(default)]
    hotkeys: Option<BTreeMap<String, String>>,
    day: PresetFile,
    night: PresetFile,
    #[serde(default = "default_input")]
    this_machine_input: HexByte,
    #[serde(default)]
    start_with_windows: bool,
    /// Files saved before 0.0.4 lack it; those users had the tray, so it loads as true.
    #[serde(default = "yes")]
    background_mode: bool,
    /// New in 0.0.5 (0.0.4 ignores it). Missing or malformed → Off; never makes the file corrupt.
    #[serde(default, deserialize_with = "auto_lenient")]
    auto_day_night: AutoLoaded,
    /// This and the four below are new with several displays; anything malformed falls back to its default.
    #[serde(default, deserialize_with = "displays_lenient")]
    displays: BTreeMap<String, DisplaySettings>,
    #[serde(default, deserialize_with = "text_lenient")]
    selected_display: String,
    #[serde(default = "target_chosen", deserialize_with = "shortcut_target_lenient")]
    shortcut_target: Target,
    #[serde(default = "target_all", deserialize_with = "auto_target_lenient")]
    auto_target: Target,
    #[serde(default, deserialize_with = "on_lenient")]
    follow_laptop: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct DisplayFile {
    day: PresetFile,
    night: PresetFile,
    #[serde(default)]
    this_pc_input: Option<HexByte>,
}

fn displays_lenient<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<String, DisplaySettings>, D::Error> {
    let serde_json::Value::Object(map) = serde_json::Value::deserialize(d)? else { return Ok(BTreeMap::new()) };
    Ok(map.into_iter().filter_map(|(id, value)| {
        let f: DisplayFile = serde_json::from_value(value).ok()?;
        Some((id, DisplaySettings { day: f.day.into(), night: f.night.into(), this_pc_input: f.this_pc_input.map(|b| b.0) }))
    }).collect())
}

fn text_lenient<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(serde_json::Value::deserialize(d)?.as_str().unwrap_or_default().to_string())
}

fn on_lenient<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(serde_json::Value::deserialize(d)?.as_bool().unwrap_or_default())
}

fn target_name(target: Target) -> &'static str {
    match target {
        Target::Chosen => "Chosen",
        Target::All => "All",
        Target::Pointer => "Pointer",
    }
}

fn target_named(name: &str) -> Option<Target> {
    [Target::Chosen, Target::All, Target::Pointer].into_iter().find(|t| target_name(*t) == name)
}

fn target_chosen() -> Target {
    Target::Chosen
}

fn target_all() -> Target {
    Target::All
}

fn shortcut_target_lenient<'de, D: Deserializer<'de>>(d: D) -> Result<Target, D::Error> {
    Ok(target_named(&text_lenient(d)?).unwrap_or(Target::Chosen))
}

fn auto_target_lenient<'de, D: Deserializer<'de>>(d: D) -> Result<Target, D::Error> {
    Ok(target_named(&text_lenient(d)?).unwrap_or(Target::All))
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct SettingsFileOut<'a> {
    hotkeys: Hotkeys<'a>,
    day: PresetFile,
    night: PresetFile,
    this_machine_input: HexByte,
    start_with_windows: bool,
    background_mode: bool,
    auto_day_night: AutoFileOut,
    displays: BTreeMap<&'a str, DisplayFile>,
    selected_display: &'a str,
    shortcut_target: &'static str,
    auto_target: &'static str,
    follow_laptop: bool,
}

fn default_input() -> HexByte {
    HexByte(0x11)
}

fn yes() -> bool {
    true
}

/// `"AutoDayNight"` as loaded: the active mode plus the remembered times and place.
struct AutoLoaded {
    mode: AutoMode,
    times: (u16, u16),
    location: Option<(f64, f64)>,
}

impl Default for AutoLoaded {
    fn default() -> Self {
        Self { mode: AutoMode::Off, times: DEFAULT_AUTO_TIMES, location: None }
    }
}

/// Reads any JSON: unknown modes, bad times or an invalid place fall back to Off and the defaults.
fn auto_lenient<'de, D: Deserializer<'de>>(d: D) -> Result<AutoLoaded, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    let field = |name: &str| value.get(name);
    let time = |name: &str| field(name).and_then(serde_json::Value::as_str).and_then(parse_hhmm);
    let number = |name: &str| match field(name)? {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => s.trim().parse().ok(),
        _ => None,
    };
    let (day, night) = (time("Day"), time("Night"));
    let location = match (number("Latitude"), number("Longitude")) {
        (Some(lat), Some(lon)) if valid_place(lat, lon) => Some((lat, lon)),
        _ => None,
    };
    let mode_name = field("Mode").and_then(serde_json::Value::as_str).unwrap_or("").trim().to_ascii_lowercase();
    let mode = match (mode_name.as_str(), day, night, location) {
        ("times", Some(day), Some(night), _) => AutoMode::Times { day, night },
        ("sun", _, _, Some((lat, lon))) => AutoMode::Sun { lat, lon },
        _ => AutoMode::Off,
    };
    let times = (day.unwrap_or(DEFAULT_AUTO_TIMES.0), night.unwrap_or(DEFAULT_AUTO_TIMES.1));
    Ok(AutoLoaded { mode, times, location })
}

fn valid_place(lat: f64, lon: f64) -> bool {
    (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)
}

/// `"HH:MM"` (24-hour, one or two hour digits) → minutes after midnight.
fn parse_hhmm(s: &str) -> Option<u16> {
    let (h, m) = s.trim().split_once(':')?;
    let digits = |p: &str, max: u16| -> Option<u16> {
        if !(1..=2).contains(&p.len()) || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        p.parse().ok().filter(|v| *v <= max)
    };
    Some(digits(h, 23)? * 60 + digits(m, 59)?)
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct AutoFileOut {
    mode: &'static str,
    day: String,
    night: String,
    latitude: Option<f64>,
    longitude: Option<f64>,
}

impl From<&Settings> for AutoFileOut {
    /// The active mode's values, else the remembered ones.
    fn from(s: &Settings) -> Self {
        let hhmm = |m: u16| format!("{:02}:{:02}", m % 1440 / 60, m % 60);
        let (mode, (day, night), location) = match s.auto_day_night {
            AutoMode::Off => ("Off", s.auto_times, s.auto_location),
            AutoMode::Times { day, night } => ("Times", (day, night), s.auto_location),
            AutoMode::Sun { lat, lon } => ("Sun", s.auto_times, Some((lat, lon))),
        };
        Self { mode, day: hhmm(day), night: hhmm(night), latitude: location.map(|l| l.0), longitude: location.map(|l| l.1) }
    }
}

/// Writes the hotkeys in action order (a JSON map would sort them).
struct Hotkeys<'a>(&'a BTreeMap<Action, String>);

impl Serialize for Hotkeys<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(self.0.len()))?;
        for (action, gesture) in self.0 {
            map.serialize_entry(action.key(), gesture)?;
        }
        map.end()
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PresetFile {
    name: String,
    #[serde(default)]
    brightness: u32,
    #[serde(default)]
    contrast: u32,
    #[serde(default)]
    colour_mode: Option<HexByte>,
}

impl From<PresetFile> for Preset {
    fn from(p: PresetFile) -> Self {
        Self { name: p.name, brightness: p.brightness, contrast: p.contrast, colour_mode: p.colour_mode.map(|b| b.0) }
    }
}

impl From<&Preset> for PresetFile {
    fn from(p: &Preset) -> Self {
        Self { name: p.name.clone(), brightness: p.brightness, contrast: p.contrast, colour_mode: p.colour_mode.map(HexByte) }
    }
}

/// Written as `"0xNN"`; read from a number, a `"0x"` hex string or a decimal string.
#[derive(Clone, Copy)]
struct HexByte(u8);

impl Serialize for HexByte {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&hex(self.0))
    }
}

impl<'de> Deserialize<'de> for HexByte {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let byte = match serde_json::Value::deserialize(d)? {
            serde_json::Value::Number(n) => n.as_u64().and_then(|n| u8::try_from(n).ok()),
            serde_json::Value::String(s) if s.starts_with("0x") || s.starts_with("0X") => parse_hex(&s),
            serde_json::Value::String(s) if s.bytes().all(|b| b.is_ascii_digit()) => s.parse().ok(),
            _ => None,
        };
        byte.map(HexByte).ok_or_else(|| D::Error::custom("invalid byte"))
    }
}

/// `capabilities.txt` in a display's folder: the last capability string the monitor reported, so controls render offline.
#[derive(Clone, Debug)]
pub struct CapabilitiesCache {
    dir: PathBuf,
}

impl CapabilitiesCache {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn load(&self) -> Option<String> {
        std::fs::read_to_string(self.dir.join("capabilities.txt")).ok()
    }

    pub fn save(&self, raw: &str) {
        let result = std::fs::create_dir_all(&self.dir).and_then(|_| std::fs::write(self.dir.join("capabilities.txt"), raw));
        if let Err(e) = result {
            crate::log::write(&format!("Capabilities cache save failed: {e}"));
        }
    }
}

/// Timestamped `backup-yyyyMMdd-HHmmss[-n].json` files of `{"0xNN": value}`.
#[derive(Clone, Debug)]
pub struct BackupStore {
    dir: PathBuf,
}

impl BackupStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// Returns the path written.
    pub fn save(&self, values: &BTreeMap<u8, u16>) -> io::Result<PathBuf> {
        std::fs::create_dir_all(&self.dir)?;
        let t = crate::clock::now();
        let stem = format!("backup-{:04}{:02}{:02}-{:02}{:02}{:02}", t.year, t.month, t.day, t.hour, t.minute, t.second);
        let mut path = self.dir.join(format!("{stem}.json"));
        let mut n = 1;
        while path.exists() {
            path = self.dir.join(format!("{stem}-{n}.json"));
            n += 1;
        }
        let json: serde_json::Map<String, serde_json::Value> = values.iter().map(|(&k, &v)| (hex(k), v.into())).collect();
        std::fs::write(&path, serde_json::to_string_pretty(&json).map_err(io::Error::other)?)?;
        Ok(path)
    }

    /// The newest backup by stamp, then suffix; `Ok(None)` when there is none.
    pub fn load_latest(&self) -> io::Result<Option<BTreeMap<u8, u16>>> {
        let Some((_, name)) = self.latest() else { return Ok(None) };
        read_backup(&self.dir.join(name)).map(Some)
    }

    /// When the newest backup was saved, as "2026-12-23 14:05".
    pub fn latest_time(&self) -> Option<String> {
        let ((stamp, _), _) = self.latest()?;
        Some(format!("{}-{}-{} {}:{}", &stamp[..4], &stamp[4..6], &stamp[6..8], &stamp[9..11], &stamp[11..13]))
    }

    fn latest(&self) -> Option<((String, u32), String)> {
        std::fs::read_dir(&self.dir)
            .ok()?
            .filter_map(|e| {
                let name = e.ok()?.file_name().into_string().ok()?;
                Some((backup_key(&name)?, name))
            })
            .max_by(|a, b| a.0.cmp(&b.0))
    }
}

fn read_backup(path: &Path) -> io::Result<BTreeMap<u8, u16>> {
    let json: BTreeMap<String, u32> = serde_json::from_str(&std::fs::read_to_string(path)?).map_err(io::Error::other)?;
    json.into_iter()
        .map(|(k, v)| match (parse_hex(&k), u16::try_from(v)) {
            (Some(code), Ok(value)) => Ok((code, value)),
            _ => Err(io::Error::new(io::ErrorKind::InvalidData, format!("Bad backup entry {k}."))),
        })
        .collect()
}

/// (stamp, suffix) for `backup-yyyyMMdd-HHmmss[-n].json`, else None.
fn backup_key(name: &str) -> Option<(String, u32)> {
    let rest = name.strip_prefix("backup-")?.strip_suffix(".json")?;
    let (stamp, suffix) = rest.split_at_checked(15)?;
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    let stamp_ok = stamp.as_bytes()[8] == b'-' && digits(&stamp[..8]) && digits(&stamp[9..]);
    let suffix = match suffix.strip_prefix('-') {
        None if suffix.is_empty() => 0,
        Some(n) if !n.is_empty() && digits(n) => n.parse().ok()?,
        _ => return None,
    };
    stamp_ok.then(|| (stamp.to_string(), suffix))
}

//! Monitor profiles, in layers. `profile/generic.json` has the standard MCCS controls and does most of the work. A brand
//! (`profile/brands/*.json`) holds only what differs, and may have variants for a family or model. A model we tested
//! ourselves (`profile/p32p20.json`) stands alone instead. The user overlay `profile.user.json` (0.0.4's camelCase
//! format) wins per code.
//!
//! A brand's names count only while its table has every value the monitor lists: otherwise the monitor uses the code in
//! another way. Its private codes are `Suggested`: never written until the user says so (`accept`).

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::display::DisplayInfo;
use crate::engine::Timing;
use crate::i18n::{tr, trf};
use crate::mccs::MonitorCapabilities;
use crate::{hex, parse_hex};

/// Models with their own definitions, by EDID id.
const MODELS: [(&str, &str); 1] = [(P32P20, include_str!("profile/p32p20.json"))];
const GENERIC: &str = include_str!("profile/generic.json");
/// From https://github.com/herostrat/hipp (MIT, see brands/LICENSE-hipp.txt), checked with scripts/check-profiles.py.
pub(crate) const BRANDS: [&str; 5] = [
    include_str!("profile/brands/dell.json"),
    include_str!("profile/brands/hp.json"),
    include_str!("profile/brands/lenovo.json"),
    include_str!("profile/brands/lg.json"),
    include_str!("profile/brands/samsung.json"),
];
const INPUT: u8 = 0x60;
/// A laptop's own panel, whatever the model.
const PANEL: &str = include_str!("profile/panel.json");
/// The one model versions before several displays supported; their files belong to it.
pub const P32P20: &str = "LEN62A2";
/// Shared colour names, in menu order.
const LOOKS: [&str; 4] = ["Warm", "Neutral", "Cool", "Custom"];
const OVERLAY_FILE: &str = "profile.user.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ControlKind {
    Range,
    Enum,
    Action,
}

/// Main = Display tab, Advanced = Monitor tab, Hidden = only the finder sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Section {
    Main,
    Advanced,
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SafetyClass {
    Normal,
    ConfirmRequired,
    NeverWrite,
    ReadOnlyUntilNamed,
    /// Known from other monitors of the brand; not written until the user accepts it for this one.
    Suggested,
}

/// Monitor-tab group of an Advanced control. `None` on a definition = "More settings".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Group {
    Picture,
    Ports,
    Osd,
    Reset,
}

/// One VCP code as the app knows it. The v2 presentation fields are `None` for codes named in the finder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControlDefinition {
    pub code: u8,
    pub name: String,
    pub kind: ControlKind,
    pub section: Section,
    pub safety: SafetyClass,
    pub value_labels: BTreeMap<u8, String>,
    /// Fallback confirm text (0.0.4 `confirm`); `confirm_title` takes precedence in the UI.
    pub confirm_message: Option<String>,
    pub group: Option<Group>,
    pub description: Option<String>,
    /// A glyph name from the UI's `Glyphs` global ("brightness", "reset",...).
    pub icon: Option<String>,
    /// May contain `{label}` (the target value's label), as the input confirm does.
    pub confirm_title: Option<String>,
    pub confirm_body: Option<String>,
    pub confirm_button: Option<String>,
    /// The brand whose other monitors this came from; kept once accepted.
    pub suggested_by: Option<String>,
    /// The name is a brand's or the user's own word, so it isn't translated.
    pub own_name: bool,
    /// The values whose labels aren't translated, for the same reason.
    pub own_labels: BTreeSet<u8>,
}

impl ControlDefinition {
    pub fn new(code: u8, name: impl Into<String>, kind: ControlKind, section: Section, safety: SafetyClass,
        value_labels: BTreeMap<u8, String>) -> Self {
        Self {
            code,
            name: name.into(),
            kind,
            section,
            safety,
            value_labels,
            confirm_message: None,
            group: None,
            description: None,
            icon: None,
            confirm_title: None,
            confirm_body: None,
            confirm_button: None,
            suggested_by: None,
            own_name: false,
            own_labels: BTreeSet::new(),
        }
    }

    /// The name to show, in the current language.
    pub fn shown_name(&self) -> String {
        if self.own_name { self.name.clone() } else { tr(&self.name) }
    }

    /// The value's label ("HDMI") to show, in the current language, else `0xNN`.
    pub fn shown_label(&self, value: u16) -> String {
        let label = u8::try_from(value).ok().and_then(|v| self.value_labels.get_key_value(&v));
        match label {
            Some((v, label)) if self.own_labels.contains(v) => label.clone(),
            Some((_, label)) => tr(label),
            None => format!("0x{value:02X}"),
        }
    }

    /// The description to show, in the current language; "" without one.
    pub fn shown_description(&self) -> String {
        match (&self.description, &self.suggested_by) {
            (Some(text), _) => tr(text),
            (None, Some(brand)) => trf("Other {0} monitors have this. Not confirmed on yours", &[brand]),
            (None, None) => String::new(),
        }
    }

    /// Whether the labels cover every value the monitor lists. False means the code does something else there.
    fn fits(&self, listed: Option<&Vec<u8>>) -> bool {
        self.kind != ControlKind::Enum || listed.is_none_or(|l| l.iter().all(|v| self.value_labels.contains_key(v)))
    }

    /// Shown as a card: not Hidden and writable once named.
    pub fn is_visible(&self) -> bool {
        self.section != Section::Hidden
            && !matches!(self.safety, SafetyClass::NeverWrite | SafetyClass::ReadOnlyUntilNamed | SafetyClass::Suggested)
    }
}

/// The display name of a model with its own definitions.
pub fn known_name(edid_id: &str) -> Option<String> {
    let (_, text) = MODELS.iter().find(|(id, _)| id.eq_ignore_ascii_case(edid_id))?;
    serde_json::from_str::<ProfileFile>(text).ok()?.display_name
}

/// One input button, in display order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputOption {
    pub code: u8,
    pub label: String,
    /// "hdmi", "dp", "usbc", "dvi", "vga" or "other".
    pub kind: String,
    /// The label is the brand's own word, so it isn't translated.
    pub own_label: bool,
}

impl InputOption {
    /// The label to show, in the current language.
    pub fn shown_label(&self) -> String {
        if self.own_label { self.label.clone() } else { tr(&self.label) }
    }
}

/// Monitor-level profile data the UI renders from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub edid_id: String,
    pub display_name: String,
    pub short_name: String,
    pub inputs: Vec<InputOption>,
    /// Colour-mode (0x14) display order; filter by the capability list.
    pub colour_mode_order: Vec<u8>,
    /// The colour mode that enables the RGB gains.
    pub custom_colour_mode: u8,
    /// Colour modes that mean the same on every monitor ("Neutral" → 0x05), for changing several at once.
    pub looks: Vec<(String, u8)>,
    /// The codes in the profile's own order.
    pub control_order: Vec<u8>,
    /// Appended to "Your monitor kept brightness at {n}".
    pub brightness_lock_note: String,
    pub timing: Timing,
    /// The model's own profile (`MODELS`), tested by hand. Brand, generic and panel profiles are not.
    pub verified: bool,
}

/// Embedded profile plus the user overlay in `user_dir`. Cheap to clone.
#[derive(Clone, Debug)]
pub struct ProfileStore {
    dir: PathBuf,
    profile: Arc<Profile>,
    /// Each code's definitions from the most general layer to the most specific.
    embedded: Arc<BTreeMap<u8, Vec<ControlDefinition>>>,
    /// Inputs to show before the monitor has said which it has.
    assumed_inputs: Vec<u8>,
}

impl ProfileStore {
    /// The definitions for the model `edid_id`, called `name` unless the model's own profile names it.
    pub fn new(user_dir: impl Into<PathBuf>, edid_id: &str, name: &str) -> Self {
        match MODELS.iter().find(|(id, _)| id.eq_ignore_ascii_case(edid_id)) {
            Some((_, text)) => Self::embedded(text, vec![], user_dir.into(), edid_id, name, true),
            None => Self::embedded(GENERIC, brand_layers(edid_id, name), user_dir.into(), edid_id, name, false),
        }
    }

    /// The definitions for an attached display; a laptop's own panel has only brightness.
    pub fn for_display(user_dir: impl Into<PathBuf>, info: &DisplayInfo) -> Self {
        if info.built_in {
            Self::embedded(PANEL, vec![], user_dir.into(), &info.edid_id, &info.name, false)
        } else {
            Self::new(user_dir, &info.edid_id, &info.name)
        }
    }

    fn embedded(text: &str, layers: Vec<(String, Layer)>, dir: PathBuf, edid_id: &str, name: &str, verified: bool) -> Self {
        let mut file: ProfileFile = serde_json::from_str(text).expect("embedded profile is valid");
        let codes = |list: Option<Vec<String>>| -> Vec<u8> { list.unwrap_or_default().iter().filter_map(|c| parse_hex(c)).collect() };
        let mut control_order: Vec<u8> = file.controls.iter().filter_map(|c| parse_hex(&c.code)).collect();
        let assumed_inputs = codes(file.assumed_inputs);
        let mut embedded: BTreeMap<u8, Vec<ControlDefinition>> =
            file.controls.iter().filter_map(to_definition).map(|d| (d.code, vec![d])).collect();
        let mut inputs: Vec<InputOption> = file.inputs.unwrap_or_default().iter().filter_map(to_input).collect();
        for (brand, layer) in layers {
            for input in layer.inputs.iter().filter_map(to_input) {
                let input = InputOption { own_label: true, ..input };
                match inputs.iter_mut().find(|i| i.code == input.code) {
                    Some(known) => *known = input,
                    None => inputs.push(input),
                }
            }
            for change in layer.controls {
                let Some(code) = parse_hex(&change.code) else { continue };
                let known = embedded.entry(code).or_default();
                known.push(change.apply(known.last(), code, &brand));
                if !control_order.contains(&code) {
                    control_order.push(code);
                }
            }
            file.looks = layer.looks.or(file.looks);
            file.custom_colour_mode = layer.custom_colour_mode.or(file.custom_colour_mode);
        }
        for def in embedded.get_mut(&INPUT).into_iter().flatten() {
            def.value_labels = inputs.iter().map(|i| (i.code, i.label.clone())).collect();
            def.own_labels = inputs.iter().filter(|i| i.own_label).map(|i| i.code).collect();
        }
        let timing = file.quirks.and_then(|q| q.timing).map(|t| Timing {
            gap: Duration::from_millis(t.gap_ms),
            settle: Duration::from_millis(t.settle_ms),
            retry: Duration::from_millis(t.retry_ms),
            attempts: t.attempts,
            ..Timing::default()
        });
        let profile = Profile {
            edid_id: edid_id.to_string(),
            display_name: file.display_name.unwrap_or_else(|| name.to_string()),
            short_name: file.short_name.unwrap_or_else(|| name.to_string()),
            inputs,
            colour_mode_order: codes(file.colour_mode_order),
            custom_colour_mode: file.custom_colour_mode.as_deref().and_then(parse_hex).unwrap_or(0x12),
            looks: LOOKS.iter().filter_map(|l| Some((l.to_string(), parse_hex(file.looks.as_ref()?.get(*l)?)?))).collect(),
            control_order,
            brightness_lock_note: file.brightness_lock_note.unwrap_or_default(),
            timing: timing.unwrap_or_default(),
            verified,
        };
        Self { dir, profile: Arc::new(profile), embedded: Arc::new(embedded), assumed_inputs }
    }

    pub fn profile(&self) -> &Arc<Profile> {
        &self.profile
    }

    /// A definition for every code in `caps`. Unknown codes become "Unknown 0xNN", Enum, Hidden, ReadOnlyUntilNamed.
    pub fn resolve(&self, caps: &MonitorCapabilities) -> BTreeMap<u8, ControlDefinition> {
        let known = self.known(Some(caps));
        caps.vcp.keys().map(|&code| {
            let def = known.get(&code).cloned().unwrap_or_else(|| ControlDefinition::new(
                code, format!("Unknown {}", hex(code)), ControlKind::Enum, Section::Hidden,
                SafetyClass::ReadOnlyUntilNamed, BTreeMap::new()));
            (code, def)
        }).collect()
    }

    /// Capabilities implied by the merged profile, for rendering before the monitor ever answered:
    /// Range is continuous, Enum allows its labelled values, Action allows 1.
    pub fn synthesize_capabilities(&self) -> MonitorCapabilities {
        let vcp = self.known(None).into_values().filter(|d| d.safety != SafetyClass::Suggested).map(|d| {
            let values = match d.kind {
                ControlKind::Range => None,
                ControlKind::Enum if d.code == 0x60 && !self.assumed_inputs.is_empty() => Some(self.assumed_inputs.clone()),
                ControlKind::Enum => Some(d.value_labels.keys().copied().collect()),
                ControlKind::Action => Some(vec![1]),
            };
            (d.code, values)
        }).collect();
        MonitorCapabilities { vcp, ..MonitorCapabilities::default() }
    }

    /// Adds or replaces one definition in the user overlay. Codes the embedded profile marks NeverWrite
    /// (0xCA, 0xD6) can't be overridden.
    pub fn save_overlay(&self, def: &ControlDefinition) -> io::Result<()> {
        if self.never_writes(def.code) {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, NeverWritten(def.code)));
        }
        let mut controls: Vec<ControlDefinition> =
            self.overlay_to_change()?.into_iter().filter(|d| d.code != def.code).collect();
        controls.push(def.clone());
        controls.sort_by_key(|d| d.code);
        self.write_overlay(&controls)
    }

    /// Makes a suggested setting usable on this monitor, until `drop_suggestions`.
    pub fn accept(&self, def: &ControlDefinition) -> io::Result<()> {
        self.save_overlay(&ControlDefinition { safety: SafetyClass::Normal, ..def.clone() })
    }

    /// Back to not using any suggested setting. What the user named stays.
    pub fn drop_suggestions(&self) -> io::Result<()> {
        let mut controls = self.overlay_to_change()?;
        controls.retain(|d| d.suggested_by.is_none());
        self.write_overlay(&controls)
    }

    fn never_writes(&self, code: u8) -> bool {
        self.embedded.get(&code).is_some_and(|l| l.iter().any(|d| d.safety == SafetyClass::NeverWrite))
    }

    fn write_overlay(&self, controls: &[ControlDefinition]) -> io::Result<()> {
        let file = ProfileFile {
            edid_id: self.profile.edid_id.clone(),
            controls: controls.iter().map(to_entry).collect(),
            ..ProfileFile::default()
        };
        std::fs::create_dir_all(&self.dir)?;
        crate::store::write_atomic(&self.dir.join(OVERLAY_FILE), &serde_json::to_string_pretty(&file).map_err(io::Error::other)?)
    }

    /// Embedded definitions with the overlay applied: for each code the most specific one that fits what the monitor
    /// lists. An overlay entry inherits the v2 presentation fields it lacks.
    fn known(&self, caps: Option<&MonitorCapabilities>) -> BTreeMap<u8, ControlDefinition> {
        let mut known: BTreeMap<u8, ControlDefinition> = self.embedded.iter().filter_map(|(code, layers)| {
            let listed = caps.and_then(|c| c.vcp.get(code)?.as_ref());
            let general = layers.first().filter(|d| d.safety != SafetyClass::Suggested);
            Some((*code, layers.iter().rev().find(|d| d.fits(listed)).or(general)?.clone()))
        }).collect();
        for mut def in self.load_overlay() {
            if self.never_writes(def.code) {
                continue;
            }
            if let Some(base) = known.get(&def.code) {
                def.group = def.group.or(base.group);
                def.description = def.description.or_else(|| base.description.clone());
                def.icon = def.icon.or_else(|| base.icon.clone());
                def.confirm_title = def.confirm_title.or_else(|| base.confirm_title.clone());
                def.confirm_body = def.confirm_body.or_else(|| base.confirm_body.clone());
                def.confirm_button = def.confirm_button.or_else(|| base.confirm_button.clone());
            }
            known.insert(def.code, def);
        }
        known
    }

    /// The overlay's definitions; a missing or corrupt file gives none.
    fn load_overlay(&self) -> Vec<ControlDefinition> {
        self.read_overlay().unwrap_or_else(|e| {
            crate::log::write(&format!("{OVERLAY_FILE} couldn't be read: {e}"));
            Vec::new()
        })
    }

    /// The overlay's definitions before saving it again. A corrupt file is kept as `profile.user.json.bak`; one that
    /// can't be read is an error, so it isn't overwritten.
    fn overlay_to_change(&self) -> io::Result<Vec<ControlDefinition>> {
        match self.read_overlay() {
            Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                let path = self.dir.join(OVERLAY_FILE);
                std::fs::rename(&path, self.dir.join(format!("{OVERLAY_FILE}.bak")))?;
                crate::log::write(&format!("{OVERLAY_FILE} is corrupt, kept as {OVERLAY_FILE}.bak: {e}"));
                Ok(Vec::new())
            }
            result => result,
        }
    }

    /// `InvalidData` when the file is corrupt; none when it's missing. An entry that doesn't parse is skipped.
    fn read_overlay(&self) -> io::Result<Vec<ControlDefinition>> {
        let bytes = match crate::store::read_unlocked(&self.dir.join(OVERLAY_FILE)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            result => result?,
        };
        let corrupt = |e: String| io::Error::new(io::ErrorKind::InvalidData, e);
        let text = std::str::from_utf8(&bytes).map_err(|e| corrupt(e.to_string()))?;
        let file: serde_json::Value =
            serde_json::from_str(text.strip_prefix('\u{feff}').unwrap_or(text)).map_err(|e| corrupt(e.to_string()))?;
        let Some(controls) = file.get("controls").and_then(serde_json::Value::as_array) else { return Ok(Vec::new()) };
        Ok(controls.iter().enumerate().filter_map(|(i, value)| {
            // An accepted suggestion has the brand's words, a setting from the finder the user's.
            let own = |def: ControlDefinition| ControlDefinition {
                own_name: true, own_labels: def.value_labels.keys().copied().collect(), ..def
            };
            let def = ControlEntry::deserialize(value).ok().as_ref().and_then(to_definition).map(own);
            if def.is_none() {
                crate::log::write(&format!("Skipped {OVERLAY_FILE} control {}: it doesn't parse.", i + 1));
            }
            def
        }).collect())
    }
}

/// The code can't be put in the overlay. Translated when it is printed, so the log can have it in English.
#[derive(Debug)]
struct NeverWritten(u8);

impl std::fmt::Display for NeverWritten {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&trf("{0} can't be changed.", &[&hex(self.0)]))
    }
}

impl std::error::Error for NeverWritten {}

/// The brand's layers for a monitor, the most specific last.
fn brand_layers(edid_id: &str, name: &str) -> Vec<(String, Layer)> {
    let maker = edid_id.get(..3).unwrap_or_default();
    let name = name.to_lowercase();
    BRANDS.iter()
        .map(|text| serde_json::from_str::<BrandFile>(text).expect("embedded brand is valid"))
        .filter(|b| b.makers.iter().any(|m| m.eq_ignore_ascii_case(maker)))
        .flat_map(|b| {
            let variants = b.variants.into_iter()
                .filter(|v| v.names.iter().any(|n| name.contains(&n.to_lowercase()))
                    || v.models.iter().any(|m| m.eq_ignore_ascii_case(edid_id)))
                .map(|v| v.layer);
            std::iter::once(b.layer).chain(variants).map(|l| (b.brand.clone(), l)).collect::<Vec<_>>()
        })
        .collect()
}

/// Makers without a brand file, for [`brand`].
const OTHER_MAKERS: [(&str, &str); 10] = [("ACR", "Acer"), ("AUS", "ASUS"), ("BNQ", "BenQ"), ("PHL", "Philips"),
    ("VSC", "ViewSonic"), ("AOC", "AOC"), ("MSI", "MSI"), ("GBT", "Gigabyte"), ("IVM", "iiyama"), ("APP", "Apple")];

/// The brand of the maker in an EDID id ("LEN62A2" → "Lenovo"); None for a maker not known here.
pub fn brand(edid_id: &str) -> Option<String> {
    let maker = edid_id.get(..3)?;
    BRANDS.iter()
        .map(|text| serde_json::from_str::<BrandFile>(text).expect("embedded brand is valid"))
        .find(|b| b.makers.iter().any(|m| m.eq_ignore_ascii_case(maker)))
        .map(|b| b.brand)
        .or_else(|| OTHER_MAKERS.iter().find(|(m, _)| m.eq_ignore_ascii_case(maker)).map(|(_, b)| b.to_string()))
}

fn to_input(i: &InputEntry) -> Option<InputOption> {
    Some(InputOption { code: parse_hex(&i.code)?, label: i.label.clone(), kind: i.kind.clone(), own_label: false })
}

impl ControlChange {
    /// This change on top of the layer below. A code no lower layer has is a private one of the brand.
    fn apply(self, base: Option<&ControlDefinition>, code: u8, brand: &str) -> ControlDefinition {
        let mut def = base.cloned().unwrap_or_else(|| ControlDefinition {
            suggested_by: Some(brand.to_string()),
            ..ControlDefinition::new(code, "", ControlKind::Enum, Section::Advanced, SafetyClass::Suggested, BTreeMap::new())
        });
        if let Some(values) = self.values {
            def.value_labels = values.into_iter().filter_map(|(k, v)| Some((parse_hex(&k)?, v))).collect();
            def.own_labels = def.value_labels.keys().copied().collect();
        }
        def.own_name |= self.name.is_some();
        def.name = self.name.unwrap_or(def.name);
        def.group = self.group.or(def.group);
        def.icon = self.icon.or(def.icon);
        def.description = self.description.or(def.description).filter(|d| !d.is_empty());
        def
    }
}

fn to_definition(e: &ControlEntry) -> Option<ControlDefinition> {
    let mut labels = BTreeMap::new();
    for (k, v) in e.values.iter().flatten() {
        labels.insert(parse_hex(k)?, v.clone());
    }
    Some(ControlDefinition {
        confirm_message: e.confirm.clone(),
        group: e.group,
        description: e.description.clone(),
        icon: e.icon.clone(),
        confirm_title: e.confirm_title.clone(),
        confirm_body: e.confirm_body.clone(),
        confirm_button: e.confirm_button.clone(),
        suggested_by: e.suggested_by.clone(),
        ..ControlDefinition::new(parse_hex(&e.code)?, e.name.clone(), e.kind, e.section, e.safety, labels)
    })
}

fn to_entry(d: &ControlDefinition) -> ControlEntry {
    ControlEntry {
        code: hex(d.code),
        name: d.name.clone(),
        kind: d.kind,
        section: d.section,
        safety: d.safety,
        values: Some(d.value_labels.iter().map(|(&k, v)| (hex(k), v.clone())).collect()),
        confirm: d.confirm_message.clone(),
        group: d.group,
        description: d.description.clone(),
        icon: d.icon.clone(),
        confirm_title: d.confirm_title.clone(),
        confirm_body: d.confirm_body.clone(),
        confirm_button: d.confirm_button.clone(),
        suggested_by: d.suggested_by.clone(),
    }
}

/// A brand's differences from the global profile. Later variants win over earlier ones.
#[derive(Deserialize)]
struct BrandFile {
    brand: String,
    /// The makers' three letters in an EDID id.
    makers: Vec<String>,
    #[serde(flatten)]
    layer: Layer,
    #[serde(default)]
    variants: Vec<Variant>,
}

/// A family (part of the name) or exact models (EDID ids).
#[derive(Deserialize)]
struct Variant {
    #[serde(default)]
    names: Vec<String>,
    #[serde(default)]
    models: Vec<String>,
    #[serde(flatten)]
    layer: Layer,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Layer {
    inputs: Vec<InputEntry>,
    custom_colour_mode: Option<String>,
    looks: Option<BTreeMap<String, String>>,
    controls: Vec<ControlChange>,
}

/// `values` replaces the whole table of the layer below; the other fields replace theirs when given.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ControlChange {
    code: String,
    name: Option<String>,
    values: Option<BTreeMap<String, String>>,
    group: Option<Group>,
    description: Option<String>,
    icon: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProfileFile {
    edid_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    short_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    inputs: Option<Vec<InputEntry>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    colour_mode_order: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    custom_colour_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    looks: Option<BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    assumed_inputs: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    brightness_lock_note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    quirks: Option<Quirks>,
    controls: Vec<ControlEntry>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ControlEntry {
    code: String,
    name: String,
    kind: ControlKind,
    section: Section,
    safety: SafetyClass,
    #[serde(default)]
    values: Option<BTreeMap<String, String>>,
    #[serde(default)]
    confirm: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    group: Option<Group>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    confirm_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    confirm_body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    confirm_button: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    suggested_by: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct InputEntry {
    code: String,
    label: String,
    kind: String,
}

#[derive(Serialize, Deserialize)]
struct Quirks {
    #[serde(default)]
    timing: Option<TimingEntry>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TimingEntry {
    gap_ms: u64,
    settle_ms: u64,
    retry_ms: u64,
    attempts: u32,
}

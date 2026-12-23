//! The displays attached to this PC, as the OS reports them (no DDC/CI needed), and their stable ids.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::profile;

/// How a display is plugged in, as the OS reports it. Windows and Linux report USB-C video as DisplayPort.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connection {
    Hdmi,
    DisplayPort,
    UsbC,
    Dvi,
    Vga,
    Wireless,
    Unknown,
}

impl Connection {
    pub fn label(self) -> &'static str {
        match self {
            Connection::Hdmi => "HDMI",
            Connection::DisplayPort => "DisplayPort",
            Connection::UsbC => "USB-C",
            Connection::Dvi => "DVI",
            Connection::Vga => "VGA",
            Connection::Wireless => "Wireless",
            Connection::Unknown => "",
        }
    }

    /// The input kinds (profile `inputs[].kind`) this PC can be on, likeliest first.
    pub fn input_kinds(self) -> &'static [&'static str] {
        match self {
            Connection::Hdmi => &["hdmi"],
            Connection::DisplayPort => &["dp", "usbc"],
            Connection::UsbC => &["usbc", "dp"],
            Connection::Dvi => &["dvi", "hdmi"],
            Connection::Vga => &["vga"],
            Connection::Wireless | Connection::Unknown => &[],
        }
    }
}

/// One attached display.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayInfo {
    /// Stable across restarts and ports; also its folder name under `displays/`.
    pub id: String,
    /// PNP maker plus product code: "HPN3469".
    pub edid_id: String,
    pub name: String,
    pub connection: Connection,
    /// The laptop's own panel: no DDC/CI, the OS sets its brightness.
    pub built_in: bool,
    /// False when the connection never carries DDC/CI (DisplayLink, Miracast, virtual screens).
    pub ddc: bool,
    /// The OS's address for it (device path, connector, display number).
    pub path: String,
}

/// A display as a backend found it, before ids are given out.
#[derive(Clone, Debug)]
pub struct Found {
    pub edid_id: String,
    pub serial: Option<String>,
    pub name: String,
    pub connection: Connection,
    pub built_in: bool,
    pub ddc: bool,
    pub path: String,
}

/// Which id each port's display got, for displays without a usable serial: unplugging one of two identical displays
/// must not hand its settings and backups to the other. Kept in [`KNOWN_FILE`] once [`remember_in`] says where.
static KNOWN: Mutex<Known> = Mutex::new(Known { ids: BTreeMap::new(), file: None });
const KNOWN_FILE: &str = "ports.json";

struct Known {
    ids: BTreeMap<String, String>,
    file: Option<PathBuf>,
}

/// Loads what earlier runs learned and keeps it in `data_dir` from now on.
pub fn remember_in(data_dir: &Path) {
    let file = data_dir.join(KNOWN_FILE);
    let saved = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    *KNOWN.lock().unwrap_or_else(|e| e.into_inner()) = Known { ids: saved, file: Some(file) };
}

/// [`identify_with`] and the ports remembered so far.
pub fn identify(found: Vec<Found>) -> Vec<DisplayInfo> {
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    let before = known.ids.clone();
    let displays = identify_with(found, &mut known.ids);
    if let Some(file) = known.file.as_ref().filter(|_| known.ids != before) {
        let saved = serde_json::to_string_pretty(&known.ids).map_err(std::io::Error::other).and_then(|t| std::fs::write(file, t));
        if let Err(e) = saved {
            crate::log::write(&format!("Saving {KNOWN_FILE} failed: {e}"));
        }
    }
    displays
}

/// Gives every display an id and a name of its own. The id is the EDID id plus a hash of the serial. Displays that
/// still collide (same model, no serial) keep the id `known` has for their port (`path`); new ones get the first free
/// number, in natural `path` order. External displays come first.
pub fn identify_with(mut found: Vec<Found>, known: &mut BTreeMap<String, String>) -> Vec<DisplayInfo> {
    found.sort_by(|a, b| a.built_in.cmp(&b.built_in).then_with(|| natural_cmp(&a.path, &b.path)));
    let bases: Vec<String> = found
        .iter()
        .map(|f| {
            let model: String = f.edid_id.chars().filter(char::is_ascii_alphanumeric).collect();
            match f.serial.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                Some(serial) => format!("{model}-{:08x}", fnv1a(serial)),
                None => model,
            }
        })
        .collect();
    let numbered = |base: &str, n: usize| if n == 1 { base.to_string() } else { format!("{base}-{n}") };
    let mut ids: Vec<Option<String>> = vec![None; found.len()];
    for (i, f) in found.iter().enumerate() {
        let own = |id: &&String| (1..=known.len()).any(|n| numbered(&bases[i], n) == **id);
        ids[i] = known.get(&f.path).filter(own).filter(|id| !ids.contains(&Some((*id).clone()))).cloned();
    }
    for (i, f) in found.iter().enumerate() {
        if ids[i].is_none() {
            ids[i] = (1..).map(|n| numbered(&bases[i], n)).find(|id| !ids.contains(&Some(id.clone())));
        }
        // A unique serial already tells displays apart, wherever they are plugged in.
        if bases.iter().filter(|b| **b == bases[i]).count() > 1 || f.serial.as_deref().is_none_or(|s| s.trim().is_empty()) {
            known.extend(ids[i].clone().map(|id| (f.path.clone(), id)));
        }
    }
    let mut displays: Vec<DisplayInfo> = found
        .into_iter()
        .zip(ids.into_iter().flatten())
        .map(|(f, id)| {
            let name = match (profile::known_name(&f.edid_id), f.name.trim()) {
                (Some(known), _) => known,
                (None, "") if f.built_in => "Built-in display".into(),
                (None, "") => format!("Display {}", f.edid_id),
                (None, name) => name.into(),
            };
            DisplayInfo { id, edid_id: f.edid_id, name, connection: f.connection, built_in: f.built_in, ddc: f.ddc, path: f.path }
        })
        .collect();
    let mut totals: BTreeMap<String, usize> = BTreeMap::new();
    for d in &displays {
        *totals.entry(d.name.clone()).or_default() += 1;
    }
    let mut nth: BTreeMap<String, usize> = BTreeMap::new();
    for d in displays.iter_mut().filter(|d| totals[&d.name] > 1) {
        let n = nth.entry(d.name.clone()).or_default();
        *n += 1;
        d.name = format!("{} ({n})", d.name);
    }
    displays
}

/// Compares runs of digits as numbers, so `DP-2` comes before `DP-10`.
fn natural_cmp(a: &str, b: &str) -> Ordering {
    let digits = |s: &str| s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (mut x, mut y) = (a, b);
    loop {
        let (dx, dy) = (digits(x), digits(y));
        let step = if dx > 0 && dy > 0 {
            let (nx, ny) = (x[..dx].trim_start_matches('0'), y[..dy].trim_start_matches('0'));
            (nx.len().cmp(&ny.len()).then_with(|| nx.cmp(ny)), dx, dy)
        } else {
            match (x.chars().next(), y.chars().next()) {
                (Some(cx), Some(cy)) => (cx.cmp(&cy), cx.len_utf8(), cy.len_utf8()),
                _ => return x.len().cmp(&y.len()).then_with(|| a.cmp(b)),
            }
        };
        if step.0 != Ordering::Equal {
            return step.0;
        }
        (x, y) = (&x[step.1..], &y[step.2..]);
    }
}

fn fnv1a(text: &str) -> u32 {
    text.bytes().fold(0x811C_9DC5, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
}

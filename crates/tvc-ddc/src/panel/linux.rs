//! Linux: `/sys/class/backlight`. A write goes to the file when the user may write it, else through logind's
//! `Session.SetBrightness` (systemd 243+), which any user may call for their own session.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use zbus::blocking::Connection;

/// `open`'s error when neither the file nor logind takes a write: the system blocks it.
pub(super) const DENIED: &str = "brightness writes are blocked (no write access, and logind refused)";
/// The caller's own session, or the user's graphical one when the caller has none (an autostart under systemd).
const LOGIND_SESSION: &str = "/org/freedesktop/login1/session/auto";

pub(super) struct Panel {
    dir: PathBuf,
    max: u32,
    /// The system bus when writes go through logind.
    logind: Option<Connection>,
    /// The percentages the backlight can show. Never 0: that turns some backlights off, and then nobody can see the
    /// slider to turn it back up.
    pub(super) steps: Vec<u16>,
}

impl Panel {
    /// The backlight below the panel's connector (`/sys/class/drm/card0-eDP-1/intel_backlight`) when there is one.
    /// Else the kernel's advice for several backlights: firmware first, then platform, then raw; never an external
    /// monitor's `ddcci*` backlight.
    pub(super) fn open(connector: &str) -> Result<Self, String> {
        let kind = |dir: &Path| fs::read_to_string(dir.join("type")).unwrap_or_default();
        let rank = |dir: &Path| ["firmware", "platform", "raw"].iter().position(|k| *k == kind(dir).trim()).unwrap_or(3);
        let name = |dir: &Path| dir.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_owned();
        let dirs: Vec<PathBuf> = fs::read_dir("/sys/class/backlight").map_err(|e| e.to_string())?.flatten().map(|e| e.path()).collect();
        let own = dirs.iter().find(|d| !name(d).is_empty() && Path::new(connector).join(name(d)).exists()).cloned();
        let dir = own
            .or_else(|| dirs.into_iter().filter(|d| !name(d).starts_with("ddcci")).min_by_key(|d| (rank(d), d.clone())))
            .ok_or("no backlight")?;
        let max = number(&dir, "max_brightness")?;
        if max == 0 {
            return Err("the backlight has no steps".into());
        }
        let mut steps: Vec<u16> = (1..=100).map(|p| percent(raw(p, max), max)).collect();
        steps.dedup();
        let logind = match fs::OpenOptions::new().write(true).open(dir.join("brightness")) {
            Ok(_) => None,
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                // Checked by writing the current value back, which changes nothing on screen.
                let current = number(&dir, "brightness")?;
                let bus = Connection::system().map_err(|_| DENIED)?;
                logind_set(&bus, &dir, current).map_err(|_| DENIED)?;
                Some(bus)
            }
            Err(e) => return Err(format!("brightness: {e}")),
        };
        Ok(Self { dir, max, logind, steps })
    }

    pub(super) fn read(&self) -> Result<u16, String> {
        Ok(percent(number(&self.dir, "brightness")?, self.max))
    }

    pub(super) fn write(&self, percent: u16) -> Result<(), String> {
        let raw = raw(percent, self.max);
        match &self.logind {
            Some(bus) => logind_set(bus, &self.dir, raw).map_err(|e| format!("logind: {e}")),
            None => fs::write(self.dir.join("brightness"), raw.to_string()).map_err(|e| format!("brightness: {e}")),
        }
    }
}

/// logind's `SetBrightness("backlight", name, raw)` on the user's session.
fn logind_set(bus: &Connection, dir: &Path, raw: u32) -> zbus::Result<()> {
    let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    bus.call_method(
        Some("org.freedesktop.login1"),
        LOGIND_SESSION,
        Some("org.freedesktop.login1.Session"),
        "SetBrightness",
        &("backlight", name, raw),
    )
    .map(drop)
}

fn raw(percent: u16, max: u32) -> u32 {
    ((u64::from(percent) * u64::from(max) + 50) / 100).max(1) as u32
}

fn percent(raw: u32, max: u32) -> u16 {
    ((u64::from(raw) * 100 + u64::from(max) / 2) / u64::from(max)).min(100) as u16
}

fn number(dir: &Path, file: &str) -> Result<u32, String> {
    let text = fs::read_to_string(dir.join(file)).map_err(|e| format!("{file}: {e}"))?;
    text.trim().parse().map_err(|e| format!("{file}: {e}"))
}

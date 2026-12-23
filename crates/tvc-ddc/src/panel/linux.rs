//! Linux: `/sys/class/backlight`, set through logind so no special rights are needed.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(super) struct Panel {
    dir: PathBuf,
    max: u32,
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
        Ok(Self { dir, max, steps })
    }

    pub(super) fn read(&self) -> Result<u16, String> {
        Ok(percent(number(&self.dir, "brightness")?, self.max))
    }

    pub(super) fn write(&self, percent: u16) -> Result<(), String> {
        let raw = raw(percent, self.max).to_string();
        if fs::write(self.dir.join("brightness"), &raw).is_ok() {
            return Ok(());
        }
        let name = self.dir.file_name().unwrap_or_default();
        let done = Command::new("busctl")
            .args(["call", "org.freedesktop.login1", "/org/freedesktop/login1/session/auto", "org.freedesktop.login1.Session"])
            .args(["SetBrightness", "ssu", "backlight"])
            .arg(name)
            .arg(&raw)
            .output()
            .map_err(|e| format!("busctl: {e}"))?;
        if done.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&done.stderr).trim().to_string()) }
    }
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

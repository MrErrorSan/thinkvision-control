//! A laptop's own panel. It has no DDC/CI, so the OS sets its brightness: WMI on Windows, the backlight class on Linux,
//! DisplayServices on macOS. To the engine it is a monitor whose only control is brightness, in percent.

use tvc_core::link::{LinkError, LinkFailure, MonitorLink, VcpReading, PANEL_CAPABILITIES};

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod os;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod os;
#[cfg(windows)]
#[path = "windows.rs"]
mod os;

const BRIGHTNESS: u8 = 0x10;

/// Whether [`watch`] works on this OS.
pub(crate) const CAN_WATCH: bool = cfg!(windows);

/// Calls `changed` with the panel's brightness whenever it changes, from its keys or anywhere else. Waits on its own
/// thread without polling, until the program ends.
pub(crate) fn watch(changed: impl Fn(u16) + Send + 'static) {
    #[cfg(windows)]
    std::thread::spawn(move || {
        if let Err(e) = os::watch(changed) {
            tvc_core::log::write(&format!("Watching the built-in screen's brightness failed: {e}"));
        }
    });
    #[cfg(not(windows))]
    drop(changed);
}

pub(crate) struct PanelLink {
    target: String,
    panel: Option<os::Panel>,
    /// The last percentage asked for and the one the panel then had. Panels with few steps take the nearest one; while
    /// the panel stays there, the brightness is what the user asked for.
    asked: Option<(u16, u16)>,
}

impl PanelLink {
    pub(crate) fn new(target: String) -> Self {
        Self { target, panel: None, asked: None }
    }
}

impl MonitorLink for PanelLink {
    fn connect(&mut self) -> Result<(), LinkFailure> {
        self.panel = None;
        let Some(display) = crate::find_by_id(&self.target) else { return Err(LinkFailure::NotFound) };
        match os::Panel::open(&display.path) {
            Ok(panel) => {
                self.panel = Some(panel);
                Ok(())
            }
            Err(e) => {
                tvc_core::log::write(&format!("Built-in screen: {e}"));
                #[cfg(target_os = "linux")]
                if e == os::DENIED {
                    return Err(LinkFailure::PermissionDenied);
                }
                Err(LinkFailure::UnsupportedPort) // attached, but the system offers no brightness for it
            }
        }
    }

    fn disconnect(&mut self) {
        self.panel = None;
    }

    fn capabilities(&mut self) -> Result<String, LinkError> {
        Ok(PANEL_CAPABILITIES.into())
    }

    fn read(&mut self, code: u8) -> Result<VcpReading, LinkError> {
        if code != BRIGHTNESS {
            return Err(LinkError::Unsupported("a built-in screen only has brightness".into()));
        }
        let panel = self.panel.as_ref().ok_or_else(crate::not_connected)?;
        let now = panel.read().map_err(LinkError::Transient)?;
        let current = match self.asked {
            Some((asked, got)) if got == now => asked,
            _ => now,
        };
        Ok(VcpReading { current, max: 100 })
    }

    fn write(&mut self, code: u8, value: u16) -> Result<(), LinkError> {
        if code != BRIGHTNESS {
            return Err(LinkError::Unsupported("a built-in screen only has brightness".into()));
        }
        let panel = self.panel.as_ref().ok_or_else(crate::not_connected)?;
        let step = nearest(&panel.steps, value.min(100));
        panel.write(step).map_err(LinkError::Transient)?;
        self.asked = Some((value, step));
        Ok(())
    }
}

/// The step closest to `value`; `value` itself when the panel doesn't say which it has.
fn nearest(steps: &[u16], value: u16) -> u16 {
    steps.iter().copied().min_by_key(|s| s.abs_diff(value)).unwrap_or(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A panel with eleven steps would otherwise "refuse" 47 and push the slider back.
    #[test]
    fn a_value_between_two_steps_takes_the_nearest() {
        assert_eq!(nearest(&[0, 10, 20, 30, 40, 50], 47), 50);
        assert_eq!(nearest(&[1, 50, 100], 0), 1);
        assert_eq!(nearest(&[], 47), 47);
    }
}

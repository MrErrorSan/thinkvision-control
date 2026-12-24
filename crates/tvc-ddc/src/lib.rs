//! Per-OS DDC/CI backends behind `tvc_core::link::MonitorLink`: dxva2 on Windows, i2c-dev on Linux, IOAVService on
//! macOS (Apple Silicon). [`displays`] lists what is attached and [`open`] talks to one of them.
//!
//! The pure parts (packet framing, EDID, Linux bus ordering, macOS service rules) compile everywhere so their tests run
//! on any OS; only the FFI modules are `cfg`-gated.

pub mod edid;
pub mod linux;
pub mod macos;
pub mod packet;

#[cfg(windows)]
mod dxva2;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod panel;

use tvc_core::display::{identify, DisplayInfo};
use tvc_core::link::{LinkError, LinkFailure, MonitorLink, VcpReading};

/// The displays attached now, external ones first. Quick, and never talks DDC/CI.
pub fn displays() -> Vec<DisplayInfo> {
    try_displays().unwrap_or_default()
}

/// For the NVIDIA setup card: a connected external display has no I²C bus of its own.
#[cfg(target_os = "linux")]
pub fn external_without_bus() -> bool {
    linux::external_without_bus()
}

/// [`displays`], or why the OS couldn't list them at all (which isn't "none attached").
pub fn try_displays() -> Result<Vec<DisplayInfo>, String> {
    #[cfg(windows)]
    let found = dxva2::find();
    #[cfg(target_os = "linux")]
    let found = linux::find()?;
    #[cfg(target_os = "macos")]
    let found = macos::find();
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    let found = Vec::new();
    Ok(identify(found))
}

/// The `path` of the display under the mouse pointer, where the OS says (Windows).
pub fn path_at_pointer() -> Option<String> {
    #[cfg(windows)]
    return dxva2::path_at_pointer();
    #[cfg(not(windows))]
    None
}

/// The work area (x, y, width, height in physical pixels) of the screen showing the display with this `path`, or of
/// the screen under the mouse pointer when None, where the OS says (Windows).
pub fn work_area(path: Option<&str>) -> Option<(i32, i32, i32, i32)> {
    #[cfg(windows)]
    return dxva2::work_area(path);
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}

/// Whether [`watch_built_in`] works on this OS.
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
pub const CAN_WATCH_BUILT_IN: bool = panel::CAN_WATCH;

/// Calls `changed`, on another thread, with the built-in screen's brightness in percent whenever it changes: by the
/// laptop's keys, in the system's settings, or by this app.
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
pub fn watch_built_in(changed: impl Fn(u16) + Send + 'static) {
    panel::watch(changed);
}

/// The attached display with this id. Looked up on every connect, so it is found again on another port.
#[allow(dead_code)]
pub(crate) fn find_by_id(id: &str) -> Option<DisplayInfo> {
    displays().into_iter().find(|d| d.id == id)
}

/// The link to a display from [`displays`]. Never fails: [`MonitorLink::connect`] reports what's wrong.
pub fn open(info: &DisplayInfo) -> Box<dyn MonitorLink> {
    let target = info.id.clone();
    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    if info.built_in {
        return Box::new(panel::PanelLink::new(target));
    }
    #[cfg(windows)]
    let link = dxva2::Dxva2Link::new(target);
    #[cfg(target_os = "linux")]
    let link = linux::I2cLink::new(target);
    #[cfg(target_os = "macos")]
    let link = macos::IoAvLink::new(target);
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    let link = {
        let _ = target;
        NoLink
    };
    Box::new(link)
}

/// The error every backend returns while it holds no connection.
pub(crate) fn not_connected() -> LinkError {
    LinkError::Gone("monitor not connected".into())
}

/// Bytes as `.NET Encoding.ASCII` decodes them (non-ASCII becomes '?'), for capability strings.
pub(crate) fn ascii(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| if b.is_ascii() { b as char } else { '?' }).collect()
}

/// The link on an OS without a backend: it never connects.
#[allow(dead_code)]
struct NoLink;

impl MonitorLink for NoLink {
    fn connect(&mut self) -> Result<(), LinkFailure> {
        Err(LinkFailure::NotFound)
    }
    fn disconnect(&mut self) {}
    fn capabilities(&mut self) -> Result<String, LinkError> {
        Err(not_connected())
    }
    fn read(&mut self, _code: u8) -> Result<VcpReading, LinkError> {
        Err(not_connected())
    }
    fn write(&mut self, _code: u8, _value: u16) -> Result<(), LinkError> {
        Err(not_connected())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_link_is_never_found() {
        let mut link = NoLink;
        assert_eq!(link.connect(), Err(LinkFailure::NotFound));
        assert!(matches!(link.read(0x10), Err(LinkError::Gone(_))));
    }

    #[test]
    fn ascii_replaces_non_ascii() {
        assert_eq!(ascii(b"ab\xFFc"), "ab?c");
    }
}

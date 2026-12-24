//! DDC/CI over dxva2. Displays are found with QueryDisplayConfig and matched by device interface path.

use std::mem::size_of;
use std::ptr::{null, null_mut};

use tvc_core::display::{Connection, Found};
use tvc_core::link::{LinkError, LinkFailure, MonitorLink, VcpReading};
use windows_sys::core::BOOL;
use windows_sys::Win32::Devices::Display::{
    CapabilitiesRequestAndCapabilitiesReply, DestroyPhysicalMonitors, DisplayConfigGetDeviceInfo,
    GetCapabilitiesStringLength, GetDisplayConfigBufferSizes, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, GetVCPFeatureAndVCPFeatureReply, QueryDisplayConfig, SetVCPFeature,
    DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
    DISPLAYCONFIG_TARGET_DEVICE_NAME, PHYSICAL_MONITOR, QDC_ONLY_ACTIVE_PATHS,
};
use windows_sys::Win32::Foundation::{
    GetLastError, ERROR_GRAPHICS_DDCCI_VCP_NOT_SUPPORTED, ERROR_GRAPHICS_INVALID_PHYSICAL_MONITOR_HANDLE,
    ERROR_GRAPHICS_MONITOR_NO_LONGER_EXISTS, ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_HANDLE, HANDLE, LPARAM, POINT,
    RECT,
};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, DISPLAY_DEVICEW, HDC, HMONITOR,
    MONITORINFO, MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_BINARY};
use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

use crate::{ascii, edid, not_connected};

/// `EDD_GET_DEVICE_INTERFACE_NAME`: report the monitor's device interface path (which carries the EDID id) as DeviceID.
const EDD_GET_DEVICE_INTERFACE_NAME: u32 = 1;
/// `DISPLAY_DEVICE_ACTIVE`: this monitor is in use on its adapter, not just remembered.
const DISPLAY_DEVICE_ACTIVE: u32 = 1;

/// The dxva2 link: one physical-monitor handle while connected.
pub(crate) struct Dxva2Link {
    /// The display's id.
    target: String,
    held: Option<Handle>,
}

/// An owned physical-monitor handle, destroyed on drop.
struct Handle(HANDLE);

// SAFETY: a physical-monitor handle is an opaque token dxva2 accepts from any thread; the engine uses it from one.
unsafe impl Send for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        destroy(&[physical(self.0)]);
    }
}

impl Dxva2Link {
    pub(crate) fn new(target: String) -> Self {
        Dxva2Link { target, held: None }
    }

    fn handle(&self) -> Result<HANDLE, LinkError> {
        self.held.as_ref().map(|h| h.0).ok_or_else(not_connected)
    }
}

impl MonitorLink for Dxva2Link {
    fn connect(&mut self) -> Result<(), LinkFailure> {
        self.held = None;

        let Some(display) = crate::find_by_id(&self.target).filter(|d| !d.built_in) else {
            return Err(LinkFailure::NotFound);
        };
        // Checked on every connect: the same monitor can move from a dock without DDC/CI to a direct cable.
        if !display.ddc {
            return Err(LinkFailure::UnsupportedPort);
        }
        let names:Vec<(String, String)> = target_names()
            .iter()
            .map(|t| (wide_to_string(&t.monitorDevicePath), wide_to_string(&t.monitorFriendlyDeviceName)))
            .collect();
        let friendly = |path: &str| names.iter().find(|(p, _)| p.eq_ignore_ascii_case(path)).map_or("", |(_, n)| n.as_str());
        let mut all: Vec<PHYSICAL_MONITOR> = Vec::new();
        let mut target = None;
        for monitor in enumerate_monitors() {
            // An HMONITOR has several displays when they mirror each other; nothing says its lists share an order.
            let ids = device_ids(monitor);
            if !ids.iter().any(|id| id.eq_ignore_ascii_case(&display.path)) {
                continue;
            }
            all = physical_monitors(monitor);
            let descriptions: Vec<String> = all.iter().map(description).collect();
            let targets: Vec<&str> = ids.iter().map(|id| friendly(id)).collect();
            target = pick_physical(&descriptions, &targets, friendly(&display.path));
            break;
        }

        if let Some(i) = target {
            self.held = Some(Handle(all.remove(i).hPhysicalMonitor));
        }
        destroy(&all);

        if self.held.is_some() {
            Ok(())
        } else {
            Err(LinkFailure::UnsupportedPort) // attached, but no DDC/CI channel could be matched to it (none offered, or an ambiguous clone)
        }
    }

    fn disconnect(&mut self) {
        self.held = None;
    }

    fn capabilities(&mut self) -> Result<String, LinkError> {
        let handle = self.handle()?;
        let mut length = 0u32;
        // SAFETY: a live physical-monitor handle and a valid out-pointer.
        if unsafe { GetCapabilitiesStringLength(handle, &mut length) } == 0 {
            return Err(failure("GetCapabilitiesStringLength", None));
        }
        let mut buffer = vec![0u8; length as usize];
        // SAFETY: the buffer holds exactly `length` bytes.
        if unsafe { CapabilitiesRequestAndCapabilitiesReply(handle, buffer.as_mut_ptr(), length) } == 0 {
            return Err(failure("CapabilitiesRequestAndCapabilitiesReply", None));
        }
        Ok(ascii(&buffer).trim_end_matches('\0').to_owned())
    }

    fn read(&mut self, code: u8) -> Result<VcpReading, LinkError> {
        let handle = self.handle()?;
        let (mut current, mut max) = (0u32, 0u32);
        // SAFETY: a live handle and valid out-pointers; the code-type pointer is optional.
        if unsafe { GetVCPFeatureAndVCPFeatureReply(handle, code, null_mut(), &mut current, &mut max) } == 0 {
            return Err(failure("GetVCPFeatureAndVCPFeatureReply", Some(code)));
        }
        let clamp = |v: u32| u16::try_from(v).unwrap_or(u16::MAX);
        Ok(VcpReading { current: clamp(current), max: clamp(max) })
    }

    fn write(&mut self, code: u8, value: u16) -> Result<(), LinkError> {
        let handle = self.handle()?;
        // SAFETY: a live physical-monitor handle.
        if unsafe { SetVCPFeature(handle, code, value.into()) } == 0 {
            return Err(failure("SetVCPFeature", Some(code)));
        }
        Ok(())
    }
}

/// The error for a failed dxva2 call, with GetLastError.
fn failure(call: &str, code: Option<u8>) -> LinkError {
    // SAFETY: no preconditions.
    let error = unsafe { GetLastError() };
    let code = code.map(|c| format!(" 0x{c:02X}")).unwrap_or_default();
    classify(error, format!("{call}{code} failed (Win32 error 0x{error:08X})"))
}

/// Sorts a dxva2 error (after PowerToys' `DdcErrorClassifier`, MIT):
/// - `Unsupported`: the monitor answered that it doesn't implement the code (`ERROR_GRAPHICS_DDCCI_VCP_NOT_SUPPORTED`).
/// - `Gone`: the physical-monitor handle is dead (invalid handle, monitor no longer exists); reconnect.
/// - `Transient`: everything else. That covers the I²C transmit/receive errors, the DDC/CI framing errors (invalid
///   data, message command, length, checksum), current > maximum (also what a corrupted reply produces),
///   `ERROR_TIMEOUT`, MCA internal/capabilities-string errors, and the connection-level codes
///   `I2C_NOT_SUPPORTED`, `I2C_DEVICE_DOES_NOT_EXIST` and `ONLY_CONSOLE_SESSION_SUPPORTED`. PowerToys stops on the
///   two I²C ones, but they describe the whole bus rather than one code (so not `Unsupported`), a reconnect finds the
///   same handle (so not `Gone`), and a sleeping monitor or a dock can raise them briefly; the engine's retry budget
///   and reconnect schedule bound the cost.
fn classify(error: u32, message: String) -> LinkError {
    const GONE: [u32; 3] = [
        ERROR_INVALID_HANDLE,
        ERROR_GRAPHICS_INVALID_PHYSICAL_MONITOR_HANDLE as u32,
        ERROR_GRAPHICS_MONITOR_NO_LONGER_EXISTS as u32,
    ];
    if error == ERROR_GRAPHICS_DDCCI_VCP_NOT_SUPPORTED as u32 {
        LinkError::Unsupported(message)
    } else if GONE.contains(&error) {
        LinkError::Gone(message)
    } else {
        LinkError::Transient(message)
    }
}

fn physical(handle: HANDLE) -> PHYSICAL_MONITOR {
    PHYSICAL_MONITOR { hPhysicalMonitor: handle, szPhysicalMonitorDescription: [0; 128] }
}

fn description(monitor: &PHYSICAL_MONITOR) -> String {
    let description = { monitor.szPhysicalMonitorDescription }; // copy out of the packed struct
    wide_to_string(&description)
}

/// Which of an HMONITOR's physical monitors (by `descriptions`) is the display named `own`, where `names` are the
/// friendly names of every display on that HMONITOR (a clone has several). One of each pairs directly; otherwise the
/// one description equal to the name, when no other display has that name. None: ambiguous, don't guess.
fn pick_physical(descriptions: &[String], names: &[&str], own: &str) -> Option<usize> {
    if descriptions.len() == 1 && names.len() == 1 {
        return Some(0);
    }
    let own = own.trim();
    if own.is_empty() || names.iter().filter(|n| n.trim().eq_ignore_ascii_case(own)).count() != 1 {
        return None;
    }
    let mut hits = descriptions.iter().enumerate().filter(|(_, d)| d.trim().eq_ignore_ascii_case(own)).map(|(i, _)| i);
    match (hits.next(), hits.next()) {
        (Some(i), None) => Some(i),
        _ => None,
    }
}

fn destroy(monitors: &[PHYSICAL_MONITOR]) {
    if !monitors.is_empty() {
        // SAFETY: every entry holds a handle we own and no longer use.
        unsafe { DestroyPhysicalMonitors(monitors.len() as u32, monitors.as_ptr()) };
    }
}

fn enumerate_monitors() -> Vec<HMONITOR> {
    unsafe extern "system" fn collect(monitor: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the `&mut Vec` passed below, alive for the whole enumeration.
        unsafe { (*(data as *mut Vec<HMONITOR>)).push(monitor) };
        1
    }
    let mut monitors: Vec<HMONITOR> = Vec::new();
    // SAFETY: the callback only pushes into `monitors`, which outlives the synchronous call.
    unsafe { EnumDisplayMonitors(null_mut(), null(), Some(collect), &mut monitors as *mut _ as LPARAM) };
    monitors
}

fn physical_monitors(monitor: HMONITOR) -> Vec<PHYSICAL_MONITOR> {
    let mut count = 0u32;
    // SAFETY: a monitor handle from EnumDisplayMonitors and a valid out-pointer.
    if unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(monitor, &mut count) } == 0 || count == 0 {
        return Vec::new();
    }
    let mut monitors = vec![physical(null_mut()); count as usize];
    // SAFETY: the array holds `count` entries.
    if unsafe { GetPhysicalMonitorsFromHMONITOR(monitor, count, monitors.as_mut_ptr()) } == 0 {
        return Vec::new();
    }
    monitors
}

/// The device interface paths of the monitors on this HMONITOR's adapter output, e.g.
/// `\\?\DISPLAY#LEN62A2#5&...#{e6f07b5f-...}`. Windows documents no order, so they're paired by name, not index.
fn device_ids(monitor: HMONITOR) -> Vec<String> {
    let mut ids = Vec::new();
    // SAFETY: zeroed POD structs with their size fields set; MONITORINFOEXW starts with MONITORINFO.
    unsafe {
        let mut info: MONITORINFOEXW = std::mem::zeroed();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(monitor, &mut info as *mut MONITORINFOEXW as *mut _) == 0 {
            return ids;
        }
        let mut device: DISPLAY_DEVICEW = std::mem::zeroed();
        device.cb = size_of::<DISPLAY_DEVICEW>() as u32;
        let mut index = 0;
        while EnumDisplayDevicesW(info.szDevice.as_ptr(), index, &mut device, EDD_GET_DEVICE_INTERFACE_NAME) != 0 {
            if device.StateFlags & DISPLAY_DEVICE_ACTIVE != 0 {
                ids.push(wide_to_string(&device.DeviceID));
            }
            index += 1;
        }
    }
    ids
}

/// The active displays: device path, name and connector from the display configuration, serial from the EDID that
/// Windows keeps in the registry.
pub(crate) fn find() -> Vec<Found> {
    target_names()
        .iter()
        .filter_map(|target| {
            let device = wide_to_string(&target.monitorDevicePath);
            let edid = stored_edid(&device).filter(|e| edid::checksum_ok(e)).unwrap_or_default();
            let technology = target.outputTechnology as u32;
            let (connection, built_in) = connector(technology);
            let name = wide_to_string(&target.monitorFriendlyDeviceName);
            Some(Found {
                edid_id: edid::model_id(&edid).or_else(|| edid_id_from_path(&device))?,
                serial: edid::serial(&edid),
                name: if name.trim().is_empty() { edid::name(&edid).unwrap_or_default() } else { name },
                connection,
                built_in,
                ddc: carries_ddc(technology),
                path: device,
            })
        })
        .collect()
}

/// What DisplayConfig names each active target: device path, friendly name, connector.
fn target_names() -> Vec<DISPLAYCONFIG_TARGET_DEVICE_NAME> {
    active_paths()
        .iter()
        .filter_map(|path| {
            // SAFETY: a zeroed POD request with its header filled in, as the API asks.
            unsafe {
                let mut t: DISPLAYCONFIG_TARGET_DEVICE_NAME = std::mem::zeroed();
                t.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
                t.header.size = size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
                t.header.adapterId = path.targetInfo.adapterId;
                t.header.id = path.targetInfo.id;
                (DisplayConfigGetDeviceInfo(&mut t.header) == 0).then_some(t)
            }
        })
        .collect()
}

/// "LEN62A2" from `\\?\DISPLAY#LEN62A2#5&2a1b&0&UID4352#{…}`: only three letters and four hex digits count.
fn edid_id_from_path(path: &str) -> Option<String> {
    let id = path.split('#').nth(1)?.to_ascii_uppercase();
    let (pnp, product) = id.split_at_checked(3)?;
    let valid = pnp.bytes().all(|b| b.is_ascii_uppercase()) && product.len() == 4 && product.bytes().all(|b| b.is_ascii_hexdigit());
    valid.then_some(id)
}

fn monitor_at_pointer() -> Option<HMONITOR> {
    let mut point = POINT { x: 0, y: 0 };
    // SAFETY: a valid out-pointer; MonitorFromPoint takes any point.
    unsafe {
        if GetCursorPos(&mut point) == 0 {
            return None;
        }
        Some(MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST))
    }
}

pub(crate) fn path_at_pointer() -> Option<String> {
    device_ids(monitor_at_pointer()?).into_iter().next()
}

pub(crate) fn work_area(path: Option<&str>) -> Option<(i32, i32, i32, i32)> {
    let monitor = match path {
        Some(path) => enumerate_monitors().into_iter().find(|m| device_ids(*m).iter().any(|id| id.eq_ignore_ascii_case(path)))?,
        None => monitor_at_pointer()?,
    };
    // SAFETY: a zeroed POD with its size field set, and a monitor handle Windows just gave us.
    let r = unsafe {
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        (GetMonitorInfoW(monitor, &mut info) != 0).then_some(info.rcWork)?
    };
    Some((r.left, r.top, r.right - r.left, r.bottom - r.top))
}

fn active_paths() -> Vec<DISPLAYCONFIG_PATH_INFO> {
    // The configuration can grow between the two calls; ask again then.
    for _ in 0..3 {
        let (mut paths, mut modes) = (0u32, 0u32);
        // SAFETY: valid out-pointers.
        if unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes) } != 0 {
            return Vec::new();
        }
        // SAFETY: plain C structs, valid when zeroed.
        let (mut path_list, mut mode_list): (Vec<DISPLAYCONFIG_PATH_INFO>, Vec<DISPLAYCONFIG_MODE_INFO>) =
            unsafe { (vec![std::mem::zeroed(); paths as usize], vec![std::mem::zeroed(); modes as usize]) };
        // SAFETY: the arrays hold as many entries as the counts say.
        let error = unsafe {
            QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut paths, path_list.as_mut_ptr(), &mut modes,
                mode_list.as_mut_ptr(), null_mut())
        };
        if error == 0 {
            path_list.truncate(paths as usize);
            return path_list;
        }
        if error != ERROR_INSUFFICIENT_BUFFER {
            return Vec::new();
        }
    }
    Vec::new()
}

/// `DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY` → the connector, and whether it is a built-in panel.
fn connector(technology: u32) -> (Connection, bool) {
    match technology {
        0 => (Connection::Vga, false),
        4 => (Connection::Dvi, false),
        5 => (Connection::Hdmi, false),
        10 => (Connection::DisplayPort, false),
        18 => (Connection::UsbC, false), // DisplayPort tunnelled over USB4
        15 => (Connection::Wireless, false),
        6 | 11 | 13 | 0x8000_0000 => (Connection::Unknown, true), // LVDS, embedded DisplayPort, embedded UDI, internal
        _ => (Connection::Unknown, false),
    }
}

/// False for Miracast and indirect displays (DisplayLink, IddCx virtual screens): Windows gives them no DDC/CI.
fn carries_ddc(technology: u32) -> bool {
    !matches!(technology, 15..=17)
}

/// The EDID of `\\?\DISPLAY#HPN3469#5&…#{…}`, from `HKLM\SYSTEM\CurrentControlSet\Enum\DISPLAY`.
fn stored_edid(device_path: &str) -> Option<Vec<u8>> {
    let mut parts = device_path.split('#');
    let (_, model, instance) = (parts.next()?, parts.next()?, parts.next()?);
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain([0]).collect() };
    let key = wide(&format!(r"SYSTEM\CurrentControlSet\Enum\DISPLAY\{model}\{instance}\Device Parameters"));
    let mut edid = vec![0u8; 1024];
    let mut size = edid.len() as u32;
    // SAFETY: NUL-terminated names and a buffer of `size` bytes.
    let error = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), wide("EDID").as_ptr(), RRF_RT_REG_BINARY, null_mut(),
            edid.as_mut_ptr().cast(), &mut size)
    };
    (error == 0).then(|| {
        edid.truncate(size as usize);
        edid
    })
}

fn wide_to_string(wide: &[u16]) -> String {
    let end = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Foundation::{
        ERROR_GRAPHICS_DDCCI_CURRENT_CURRENT_VALUE_GREATER_THAN_MAXIMUM_VALUE, ERROR_GRAPHICS_DDCCI_INVALID_DATA,
        ERROR_GRAPHICS_DDCCI_INVALID_MESSAGE_CHECKSUM, ERROR_GRAPHICS_DDCCI_INVALID_MESSAGE_COMMAND,
        ERROR_GRAPHICS_DDCCI_INVALID_MESSAGE_LENGTH, ERROR_GRAPHICS_I2C_DEVICE_DOES_NOT_EXIST,
        ERROR_GRAPHICS_I2C_ERROR_RECEIVING_DATA, ERROR_GRAPHICS_I2C_ERROR_TRANSMITTING_DATA,
        ERROR_GRAPHICS_I2C_NOT_SUPPORTED, ERROR_GRAPHICS_MCA_INTERNAL_ERROR,
        ERROR_GRAPHICS_ONLY_CONSOLE_SESSION_SUPPORTED, ERROR_TIMEOUT,
    };

    fn kind(error: u32) -> &'static str {
        match classify(error, String::new()) {
            LinkError::Transient(_) => "transient",
            LinkError::Unsupported(_) => "unsupported",
            LinkError::Gone(_) => "gone",
        }
    }

    fn strings(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn one_physical_monitor_for_one_display_pairs_directly() {
        assert_eq!(pick_physical(&strings(&["Generic PnP Monitor"]), &["P32p-20"], "P32p-20"), Some(0));
        assert_eq!(pick_physical(&strings(&["Generic PnP Monitor"]), &[""], ""), Some(0));
    }

    #[test]
    fn a_clone_pairs_by_its_unique_description() {
        let descriptions = strings(&["DELL U2720Q", "P32p-20"]);
        assert_eq!(pick_physical(&descriptions, &["DELL U2720Q", "P32p-20"], "P32p-20"), Some(1));
        assert_eq!(pick_physical(&descriptions, &["DELL U2720Q", "P32p-20"], "DELL U2720Q"), Some(0));
        assert_eq!(pick_physical(&strings(&["dell u2720q ", "p32p-20"]), &["DELL U2720Q", " P32p-20"], " P32P-20 "), Some(1));
    }

    /// Pairing by index could hold one monitor's handle and write to the other.
    #[test]
    fn an_ambiguous_clone_gives_none() {
        let twins = strings(&["P32p-20", "P32p-20"]);
        assert_eq!(pick_physical(&twins, &["P32p-20", "P32p-20"], "P32p-20"), None);
        assert_eq!(pick_physical(&twins, &["P32p-20", "DELL U2720Q"], "P32p-20"), None);
        let generic = strings(&["Generic PnP Monitor", "Generic PnP Monitor"]);
        assert_eq!(pick_physical(&generic, &["P32p-20", "DELL U2720Q"], "P32p-20"), None);
        assert_eq!(pick_physical(&strings(&["A", "B"]), &["", "B"], ""), None);
        assert_eq!(pick_physical(&[], &["P32p-20"], "P32p-20"), None);
    }

    #[test]
    fn the_edid_id_from_a_path_must_look_like_one() {
        assert_eq!(edid_id_from_path(r"\\?\display#len62a2#5&1&0&UID1#{x}").as_deref(), Some("LEN62A2"));
        assert_eq!(edid_id_from_path(r"\\?\DISPLAY#Default_Monitor#1&2&0&UID0#{x}"), None);
        assert_eq!(edid_id_from_path(r"\\?\DISPLAY#LEN62G2#1&2&0&UID0#{x}"), None);
        assert_eq!(edid_id_from_path(r"\\?\DISPLAY#LE162A2#1&2&0&UID0#{x}"), None);
        assert_eq!(edid_id_from_path(r"\\?\DISPLAY#LEN62A20#1&2&0&UID0#{x}"), None);
        assert_eq!(edid_id_from_path("garbage"), None);
    }

    #[test]
    fn miracast_and_indirect_displays_have_no_ddc() {
        assert!([15, 16, 17].into_iter().all(|t| !carries_ddc(t)));
        assert!([0, 5, 10, 11, 18].into_iter().all(carries_ddc));
    }

    #[test]
    fn vcp_not_supported_is_final() {
        assert_eq!(ERROR_GRAPHICS_DDCCI_VCP_NOT_SUPPORTED as u32, 0xC026_2584);
        assert_eq!(kind(ERROR_GRAPHICS_DDCCI_VCP_NOT_SUPPORTED as u32), "unsupported");
    }

    #[test]
    fn dead_handles_are_gone() {
        assert_eq!(kind(ERROR_INVALID_HANDLE), "gone");
        assert_eq!(kind(ERROR_GRAPHICS_INVALID_PHYSICAL_MONITOR_HANDLE as u32), "gone");
        assert_eq!(kind(ERROR_GRAPHICS_MONITOR_NO_LONGER_EXISTS as u32), "gone");
    }

    #[test]
    fn bus_and_framing_errors_are_transient() {
        let transient = [
            ERROR_GRAPHICS_I2C_ERROR_TRANSMITTING_DATA,
            ERROR_GRAPHICS_I2C_ERROR_RECEIVING_DATA,
            ERROR_GRAPHICS_I2C_NOT_SUPPORTED,
            ERROR_GRAPHICS_I2C_DEVICE_DOES_NOT_EXIST,
            ERROR_GRAPHICS_DDCCI_INVALID_DATA,
            ERROR_GRAPHICS_DDCCI_INVALID_MESSAGE_COMMAND,
            ERROR_GRAPHICS_DDCCI_INVALID_MESSAGE_LENGTH,
            ERROR_GRAPHICS_DDCCI_INVALID_MESSAGE_CHECKSUM,
            ERROR_GRAPHICS_DDCCI_CURRENT_CURRENT_VALUE_GREATER_THAN_MAXIMUM_VALUE,
            ERROR_GRAPHICS_MCA_INTERNAL_ERROR,
            ERROR_GRAPHICS_ONLY_CONSOLE_SESSION_SUPPORTED,
        ];
        for error in transient {
            assert_eq!(kind(error as u32), "transient", "0x{:08X}", error as u32);
        }
        assert_eq!(kind(ERROR_TIMEOUT), "transient");
        assert_eq!(kind(0), "transient");
    }
}

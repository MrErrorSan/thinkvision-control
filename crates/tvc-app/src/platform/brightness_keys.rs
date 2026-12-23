//! The brightness keys of a keyboard, wherever the focus is. They aren't ordinary keys: the keyboard sends the USB HID
//! consumer codes "Brightness Increment" and "Decrement", which Windows uses for a laptop's own screen only. Raw input
//! lets any program listen; it can't keep them from Windows. Keys that a laptop's firmware handles never get here.

/// A key went down (`Some(true)` = brighter) or was let go (`None`).
pub type Key = Option<bool>;

/// Whether [`listen`] works on this OS.
pub const SUPPORTED: bool = cfg!(windows);

/// Calls `on_key` from a thread of its own for each press and release, until the program ends.
pub fn listen(on_key: impl Fn(Key) + Send + 'static) {
    #[cfg(windows)]
    imp::listen(Box::new(on_key));
    #[cfg(not(windows))]
    drop(on_key);
}

/// The brightness key among the consumer codes a keyboard says are down.
#[cfg_attr(not(windows), allow(dead_code))]
fn key_of(usages: &[u16]) -> Key {
    const UP: u16 = 0x6F;
    const DOWN: u16 = 0x70;
    usages.iter().find_map(|u| match *u {
        UP => Some(true),
        DOWN => Some(false),
        _ => None,
    })
}

#[cfg(windows)]
mod imp {
    use super::{key_of, Key};
    use crate::platform::wide;
    use std::cell::{Cell, RefCell};
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Devices::HumanInterfaceDevice::{
        HidP_GetUsages, HidP_Input, HidP_MaxUsageListLength, HIDP_STATUS_SUCCESS,
    };
    use windows_sys::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Input::{
        GetRawInputData, GetRawInputDeviceInfoW, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE,
        RAWINPUTHEADER, RIDEV_INPUTSINK, RIDI_PREPARSEDDATA, RID_INPUT, RIM_TYPEHID,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW, HWND_MESSAGE, MSG, WM_INPUT,
        WNDCLASSW,
    };

    const CONSUMER_PAGE: u16 = 0x0C;
    const CONSUMER_CONTROL: u16 = 0x01;

    type Handler = Box<dyn Fn(Key) + Send>;

    thread_local! {
        static HANDLER: RefCell<Option<Handler>> = const { RefCell::new(None) };
        static HELD: Cell<Key> = const { Cell::new(None) };
    }

    pub fn listen(handler: Handler) {
        let _ = std::thread::Builder::new().name("tvc-brightness-keys".into()).spawn(move || {
            HANDLER.set(Some(handler));
            let class = wide("ThinkVisionControl.BrightnessKeys");
            // SAFETY: a standard message-only window and loop, owned by this thread; the class name outlives its use.
            unsafe {
                let instance = GetModuleHandleW(null());
                let wc = WNDCLASSW { lpfnWndProc: Some(wnd_proc), hInstance: instance, lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
                RegisterClassW(&wc);
                let hwnd = CreateWindowExW(0, class.as_ptr(), null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), instance, null());
                // INPUTSINK: also while another program has the focus.
                let device =
                    RAWINPUTDEVICE { usUsagePage: CONSUMER_PAGE, usUsage: CONSUMER_CONTROL, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd };
                if hwnd.is_null() || RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32) == 0 {
                    tvc_core::log::write("Brightness keys: Windows refused to report them");
                    return;
                }
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                    DispatchMessageW(&msg);
                }
            }
        });
    }

    unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if msg == WM_INPUT {
            // SAFETY: for WM_INPUT, lParam is a raw input handle, valid during this call.
            for key in unsafe { keys(lparam as HRAWINPUT) } {
                if HELD.replace(key) != key {
                    HANDLER.with_borrow(|h| h.iter().for_each(|h| h(key)));
                }
            }
        }
        // SAFETY: the unchanged arguments of this call; WM_INPUT needs the default handling for its clean-up.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    /// What each report in a raw input message says about the brightness keys. Reports about something else are left out.
    unsafe fn keys(input: HRAWINPUT) -> Vec<Key> {
        let header = size_of::<RAWINPUTHEADER>() as u32;
        let mut size = 0;
        // SAFETY: sizes come from Windows and the buffers (u64 for alignment) are at least that long; every read below
        // stays inside the size Windows reported.
        unsafe {
            GetRawInputData(input, RID_INPUT, null_mut(), &mut size, header);
            let mut buffer = vec![0u64; (size as usize).max(size_of::<RAWINPUT>()).div_ceil(8)];
            if size == 0 || GetRawInputData(input, RID_INPUT, buffer.as_mut_ptr().cast(), &mut size, header) != size {
                return vec![];
            }
            let raw = buffer.as_ptr().cast::<RAWINPUT>();
            if (*raw).header.dwType != RIM_TYPEHID {
                return vec![];
            }
            let Some(device) = preparsed((*raw).header.hDevice) else { return vec![] };
            let device = device.as_ptr() as isize;
            let (length, count) = ((*raw).data.hid.dwSizeHid as usize, (*raw).data.hid.dwCount as usize);
            let first = std::ptr::addr_of!((*raw).data.hid.bRawData).cast::<u8>();
            let end = buffer.as_ptr().cast::<u8>().add(size as usize);
            if first.add(length * count) > end {
                return vec![];
            }
            let most = HidP_MaxUsageListLength(HidP_Input, CONSUMER_PAGE, device);
            (0..count)
                .filter_map(|i| {
                    let mut usages = vec![0u16; most as usize];
                    let mut found = most;
                    let report = first.add(i * length).cast_mut();
                    let status = HidP_GetUsages(HidP_Input, CONSUMER_PAGE, 0, usages.as_mut_ptr(), &mut found, device, report, length as u32);
                    (status == HIDP_STATUS_SUCCESS).then(|| key_of(&usages[..found as usize]))
                })
                .collect()
        }
    }

    /// How a device lays out its reports.
    unsafe fn preparsed(device: HANDLE) -> Option<Vec<u64>> {
        let mut size = 0;
        // SAFETY: the buffer is as long as Windows asked for.
        unsafe {
            GetRawInputDeviceInfoW(device, RIDI_PREPARSEDDATA, null_mut(), &mut size);
            let mut data = vec![0u64; (size as usize).div_ceil(8)];
            let got = GetRawInputDeviceInfoW(device, RIDI_PREPARSEDDATA, data.as_mut_ptr().cast(), &mut size);
            (size > 0 && got != 0 && got != u32::MAX).then_some(data)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A swapped code would dim on "brighter"; volume keys come through the same channel.
    #[test]
    fn only_brightness_codes_count() {
        assert_eq!(key_of(&[0x6F]), Some(true));
        assert_eq!(key_of(&[0xE9, 0x70]), Some(false));
        assert_eq!(key_of(&[0xE9, 0xEA, 0xCD]), None);
        assert_eq!(key_of(&[]), None);
    }
}

//! macOS: the private DisplayServices framework (there is no public call), found at run time so its absence only means
//! no brightness control.

use std::ffi::{c_char, c_int, c_void};

const LIBRARY: &std::ffi::CStr = c"/System/Library/PrivateFrameworks/DisplayServices.framework/DisplayServices";

extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}
const RTLD_LAZY: c_int = 1;

type CanChange = unsafe extern "C" fn(u32) -> bool;
type Get = unsafe extern "C" fn(u32, *mut f32) -> c_int;
type Set = unsafe extern "C" fn(u32, f32) -> c_int;

pub(super) struct Panel {
    display: u32,
    get: Get,
    set: Set,
    /// Empty: any percentage.
    pub(super) steps: Vec<u16>,
}

impl Panel {
    /// `path` is the CoreGraphics display id.
    pub(super) fn open(path: &str) -> Result<Self, String> {
        let display = path.parse().map_err(|_| "unexpected display id")?;
        // SAFETY: the signatures are the ones MonitorControl and others use for these functions; the library stays loaded.
        unsafe {
            let library = dlopen(LIBRARY.as_ptr(), RTLD_LAZY);
            let find = |name: &std::ffi::CStr| -> Result<*mut c_void, String> {
                let found = if library.is_null() { std::ptr::null_mut() } else { dlsym(library, name.as_ptr()) };
                if found.is_null() { Err("DisplayServices is missing".into()) } else { Ok(found) }
            };
            let can_change: CanChange = std::mem::transmute(find(c"DisplayServicesCanChangeBrightness")?);
            let get: Get = std::mem::transmute(find(c"DisplayServicesGetBrightness")?);
            let set: Set = std::mem::transmute(find(c"DisplayServicesSetBrightness")?);
            if !can_change(display) {
                return Err("macOS offers no brightness control for it".into());
            }
            Ok(Self { display, get, set, steps: Vec::new() })
        }
    }

    pub(super) fn read(&self) -> Result<u16, String> {
        let mut value = 0f32;
        // SAFETY: a valid out-pointer.
        match unsafe { (self.get)(self.display, &mut value) } {
            0 => Ok((value.clamp(0.0, 1.0) * 100.0).round() as u16),
            e => Err(format!("DisplayServices error {e}")),
        }
    }

    pub(super) fn write(&self, percent: u16) -> Result<(), String> {
        // SAFETY: a plain call.
        match unsafe { (self.set)(self.display, f32::from(percent) / 100.0) } {
            0 => Ok(()),
            e => Err(format!("DisplayServices error {e}")),
        }
    }
}

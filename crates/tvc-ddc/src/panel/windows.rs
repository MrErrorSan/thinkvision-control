//! Windows: `WmiMonitorBrightness` and `WmiMonitorBrightnessMethods` in `root\wmi`.

use windows::core::{w, BSTR, PCWSTR};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, EOAC_NONE,
    RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::{VariantGetElementCount, VariantGetInt32Elem, VariantToInt32, VARIANT};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY,
    WBEM_FLAG_RETURN_WBEM_COMPLETE, WBEM_GENERIC_FLAG_TYPE, WBEM_INFINITE,
};

const WAIT_MS: i32 = 2000;

pub(super) struct Panel {
    services: IWbemServices,
    /// `DISPLAY\AUODF87\5&…&UID256`, the start of the panel's WMI instance name.
    instance: String,
    /// The percentages the panel can show.
    pub(super) steps: Vec<u16>,
}

// SAFETY: created in the multithreaded apartment, whose objects any thread of it may use; `open` puts the engine's
// thread in it, and only that thread touches the panel afterwards.
unsafe impl Send for Panel {}

impl Panel {
    pub(super) fn open(device_path: &str) -> Result<Self, String> {
        let instance = instance_name(device_path).ok_or("unexpected device path")?;
        let services = connect().map_err(|e| format!("WMI: {e}"))?;
        let mut panel = Self { services, instance, steps: Vec::new() };
        let now = panel.object(w!("WmiMonitorBrightness"))?;
        panel.steps = property(&now, w!("Level")).map(|v| numbers(&v)).unwrap_or_default();
        panel.object(w!("WmiMonitorBrightnessMethods"))?; // reading alone isn't control
        Ok(panel)
    }

    pub(super) fn read(&self) -> Result<u16, String> {
        let value = property(&self.object(w!("WmiMonitorBrightness"))?, w!("CurrentBrightness"))?;
        // SAFETY: a valid VARIANT.
        let value = unsafe { VariantToInt32(&value) }.map_err(|e| e.to_string())?;
        u16::try_from(value).map_err(|e| e.to_string())
    }

    pub(super) fn write(&self, percent: u16) -> Result<(), String> {
        let class = w!("WmiMonitorBrightnessMethods");
        let path = text(&property(&self.object(class)?, w!("__PATH"))?)?;
        self.set(class, &path, percent).map_err(|e| e.to_string())
    }

    fn set(&self, class: PCWSTR, path: &BSTR, percent: u16) -> windows::core::Result<()> {
        let method = w!("WmiSetBrightness");
        // SAFETY: COM calls on live interfaces with valid out-pointers.
        unsafe {
            let mut definition = None;
            let name = BSTR::from_wide(class.as_wide());
            self.services.GetObject(&name, WBEM_FLAG_RETURN_WBEM_COMPLETE, None, Some(&mut definition), None)?;
            let mut signature = None;
            let definition = definition.ok_or_else(windows::core::Error::empty)?;
            definition.GetMethod(method, 0, &mut signature, std::ptr::null_mut())?;
            let input = signature.ok_or_else(windows::core::Error::empty)?.SpawnInstance(0)?;
            input.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
            input.Put(w!("Brightness"), 0, &VARIANT::from(percent as u8), 0)?;
            let method = BSTR::from_wide(method.as_wide());
            self.services.ExecMethod(path, &method, WBEM_FLAG_RETURN_WBEM_COMPLETE, None, &input, None, None)
        }
    }

    /// The panel's instance of a class.
    fn object(&self, class: PCWSTR) -> Result<IWbemClassObject, String> {
        let query = BSTR::from(format!("SELECT * FROM {} WHERE Active=TRUE", unsafe { class.display() }));
        // SAFETY: COM calls on live interfaces with valid out-pointers.
        unsafe {
            let flags = WBEM_GENERIC_FLAG_TYPE(WBEM_FLAG_FORWARD_ONLY.0 | WBEM_FLAG_RETURN_IMMEDIATELY.0);
            let rows = self.services.ExecQuery(&BSTR::from("WQL"), &query, flags, None).map_err(|e| e.to_string())?;
            loop {
                let mut row = [None];
                let mut count = 0;
                rows.Next(WAIT_MS, &mut row, &mut count).ok().map_err(|e| e.to_string())?;
                let Some(object) = row[0].take() else { return Err("Windows offers no brightness control for it".into()) };
                let name = text(&property(&object, w!("InstanceName"))?)?.to_string();
                if name.to_ascii_uppercase().starts_with(&self.instance) {
                    return Ok(object);
                }
            }
        }
    }
}

/// Reports each change of a built-in screen's brightness; returns only when WMI fails.
pub(super) fn watch(changed: impl Fn(u16)) -> Result<(), String> {
    let services = connect().map_err(|e| e.to_string())?;
    let flags = WBEM_GENERIC_FLAG_TYPE(WBEM_FLAG_FORWARD_ONLY.0 | WBEM_FLAG_RETURN_IMMEDIATELY.0);
    let query = BSTR::from("SELECT * FROM WmiMonitorBrightnessEvent WHERE Active=TRUE");
    // SAFETY: COM calls on live interfaces with valid out-pointers.
    unsafe {
        let events = services.ExecNotificationQuery(&BSTR::from("WQL"), &query, flags, None).map_err(|e| e.to_string())?;
        loop {
            let mut row = [None];
            let mut count = 0;
            events.Next(WBEM_INFINITE, &mut row, &mut count).ok().map_err(|e| e.to_string())?;
            let Some(event) = row[0].take() else { continue };
            let level = VariantToInt32(&property(&event, w!("Brightness"))?).map_err(|e| e.to_string())?;
            changed(level.clamp(0, 100) as u16);
        }
    }
}

/// `\\?\DISPLAY#AUODF87#5&…&UID256#{…}` → `DISPLAY\AUODF87\5&…&UID256_`, in upper case.
fn instance_name(device_path: &str) -> Option<String> {
    let mut parts = device_path.split('#');
    let (_, model, instance) = (parts.next()?, parts.next()?, parts.next()?);
    Some(format!("DISPLAY\\{model}\\{instance}_").to_ascii_uppercase())
}

fn connect() -> windows::core::Result<IWbemServices> {
    // SAFETY: standard COM start-up and calls on live interfaces. The apartment ends with the thread.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let none = BSTR::new();
        let services = locator.ConnectServer(&BSTR::from(r"root\wmi"), &none, &none, &none, 0, &none, None)?;
        CoSetProxyBlanket(&services, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, None, RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)?;
        Ok(services)
    }
}

fn property(object: &IWbemClassObject, name: PCWSTR) -> Result<VARIANT, String> {
    let mut value = VARIANT::default();
    // SAFETY: a live object and a valid out-pointer.
    unsafe { object.Get(name, 0, &mut value, None, None) }.map_err(|e| e.to_string())?;
    Ok(value)
}

fn text(value: &VARIANT) -> Result<BSTR, String> {
    BSTR::try_from(value).map_err(|e| e.to_string())
}

fn numbers(array: &VARIANT) -> Vec<u16> {
    // SAFETY: a valid VARIANT; elements are read within its count.
    unsafe { (0..VariantGetElementCount(array)).filter_map(|i| u16::try_from(VariantGetInt32Elem(array, i).ok()?).ok()).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wrong match would dim the other built-in screen, or find none.
    #[test]
    fn device_path_to_instance_name() {
        let path = r"\\?\DISPLAY#AUODF87#5&19396927&0&UID256#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}";
        assert_eq!(instance_name(path).unwrap(), r"DISPLAY\AUODF87\5&19396927&0&UID256_");
        assert_eq!(instance_name("demo"), None);
    }
}

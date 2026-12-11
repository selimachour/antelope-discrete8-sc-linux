//! Shared Windows HID input through upstream HIDAPI. No driver replacement or output writes.
use crate::{Error, REPORT_LEN, Report, Result, Transport};
use hidapi::{HidApi, HidDevice};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeviceInfo {
    pub path: PathBuf,
    pub name: String,
}
fn api() -> Result<HidApi> {
    HidApi::new().map_err(|e| Error::Device(format!("Windows HID enumeration failed: {e}")))
}
pub fn discover_devices() -> Result<Vec<DeviceInfo>> {
    Ok(matching_devices(&api()?))
}
fn matching_devices(api: &HidApi) -> Vec<DeviceInfo> {
    let mut devices: Vec<_> = api
        .device_list()
        .filter(|d| d.vendor_id() == 0x23e5 && d.product_id() == 0xa2b4)
        .map(|d| DeviceInfo {
            path: PathBuf::from(d.path().to_string_lossy().as_ref()),
            name: d
                .product_string()
                .unwrap_or("Antelope Discrete 8 SC")
                .into(),
        })
        .collect();
    devices.sort_by(|a, b| a.path.cmp(&b.path));
    devices.dedup_by(|a, b| a.path == b.path);
    devices
}
pub const WINDOWS_HID_BACKEND: &str = "hidapi-windows-c";
/// Unfiltered metadata for Antelope-looking collections, for discovery diagnosis.
/// Path hints are diagnostic only; device access still requires verified VID/PID.
#[derive(Clone, Debug)]
pub struct WindowsHidCandidate {
    pub path: PathBuf,
    pub vendor_id: u16,
    pub product_id: u16,
    pub usage_page: u16,
    pub usage: u16,
    pub interface_number: i32,
}
pub struct WindowsHidInventory {
    pub total_collections: usize,
    pub devices: Vec<DeviceInfo>,
    pub candidates: Vec<WindowsHidCandidate>,
}
pub fn windows_hid_inventory() -> Result<WindowsHidInventory> {
    let api = api()?;
    let total_collections = api.device_list().count();
    let devices = matching_devices(&api);
    let candidates = api
        .device_list()
        .filter(|d| {
            d.vendor_id() == 0x23e5
                || d.path()
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .contains("vid_23e5")
        })
        .map(|d| WindowsHidCandidate {
            path: PathBuf::from(d.path().to_string_lossy().as_ref()),
            vendor_id: d.vendor_id(),
            product_id: d.product_id(),
            usage_page: d.usage_page(),
            usage: d.usage(),
            interface_number: d.interface_number(),
        })
        .collect();
    Ok(WindowsHidInventory {
        total_collections,
        devices,
        candidates,
    })
}
pub struct HidTransport {
    device: HidDevice,
    path: PathBuf,
}
impl HidTransport {
    pub fn open(requested: Option<&Path>) -> Result<Self> {
        let api = api()?;
        let mut matches: Vec<_> = api
            .device_list()
            .filter(|d| d.vendor_id() == 0x23e5 && d.product_id() == 0xa2b4)
            .collect();
        if let Some(path) = requested {
            matches.retain(|d| {
                d.path()
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&path.to_string_lossy())
            });
        }
        // USB interface3 is the HID control interface in the captured D8 setup.
        // Do not guess among other collections if Windows omits that metadata.
        if requested.is_none() && matches.iter().any(|d| d.interface_number() == 3) {
            matches.retain(|d| d.interface_number() == 3);
        }
        if matches.len() != 1 {
            return Err(Error::Device(if matches.is_empty() {
                format!(
                    "No matching Windows HID collection for Discrete 8 SC (23e5:a2b4), backend {WINDOWS_HID_BACKEND}, {} HID collections enumerated. Run diagnose-usb.bat for driver/discovery details.",
                    api.device_list().count()
                )
            } else {
                "Multiple Discrete 8 HID collections found; use d8ctl devices and select --device PATH".into()
            }));
        }
        let info = matches[0];
        let device=api.open_path(info.path()).map_err(|e|Error::Device(format!("Cannot open shared Windows HID input ({WINDOWS_HID_BACKEND}): {e}. Run diagnose-usb.bat to distinguish discovery from access failures.")))?;
        device
            .set_blocking_mode(false)
            .map_err(|e| Error::Device(e.to_string()))?;
        Ok(Self {
            device,
            path: PathBuf::from(info.path().to_string_lossy().as_ref()),
        })
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
}
impl Transport for HidTransport {
    fn ready_to_write(&mut self) -> Result<bool> {
        Err(Error::Device(
            "Windows hardware access is observation-only".into(),
        ))
    }
    fn write_report(&mut self, _: &Report) -> Result<()> {
        Err(Error::Device(
            "Windows observation mode never sends USB queries or settings".into(),
        ))
    }
    fn read_report(&mut self) -> Result<Option<Report>> {
        let mut bytes = [0; REPORT_LEN + 1];
        match self
            .device
            .read_timeout(&mut bytes, 0)
            .map_err(|e| Error::Device(format!("Windows HID read failed: {e}")))?
        {
            0 => Ok(None),
            REPORT_LEN => Ok(Some(bytes[..REPORT_LEN].try_into().unwrap())),
            n if n == REPORT_LEN + 1 && bytes[0] == 0 => Ok(Some(bytes[1..].try_into().unwrap())),
            n => Err(Error::Device(format!(
                "Unexpected HID report length {n}; expected {REPORT_LEN}"
            ))),
        }
    }
}

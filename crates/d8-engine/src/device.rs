use crate::{Error, REPORT_LEN, Report, Result, Transport};
use std::{
    collections::VecDeque,
    fs::{self, File, OpenOptions},
    io::{ErrorKind, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeviceInfo {
    pub path: PathBuf,
    pub name: String,
}

/// Inspect sysfs only. No device is opened and no USB traffic is generated.
pub fn discover_devices() -> Result<Vec<DeviceInfo>> {
    discover_in(Path::new("/sys/class/hidraw"), Path::new("/dev"))
}

fn matches_device(uevent: &str) -> bool {
    uevent.lines().any(|line| {
        let Some(value) = line.strip_prefix("HID_ID=") else {
            return false;
        };
        let parts: Vec<_> = value.split(':').collect();
        parts.len() == 3
            && u32::from_str_radix(parts[0], 16) == Ok(3)
            && u32::from_str_radix(parts[1], 16) == Ok(0x23e5)
            && u32::from_str_radix(parts[2], 16) == Ok(0xa2b4)
    })
}

fn discover_in(sys_root: &Path, dev_root: &Path) -> Result<Vec<DeviceInfo>> {
    let entries = match fs::read_dir(sys_root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let mut devices = Vec::new();
    for entry in entries {
        let entry = entry?;
        let path = entry.path().join("device/uevent");
        let uevent = match fs::read_to_string(&path) {
            Ok(text) => text,
            // Devices can disappear during enumeration.
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        if matches_device(&uevent) {
            devices.push(DeviceInfo {
                path: dev_root.join(entry.file_name()),
                name: uevent
                    .lines()
                    .find_map(|line| line.strip_prefix("HID_NAME="))
                    .unwrap_or("Antelope Discrete 8 SC")
                    .into(),
            });
        }
    }
    devices.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(devices)
}

pub struct HidTransport {
    file: File,
    path: PathBuf,
    control: crate::control_lock::ControlLock,
    buffered: VecDeque<Report>,
}

impl HidTransport {
    /// Validate the node against sysfs even for an explicit path, then open it.
    /// Merely opening the node does not set any hardware parameters.
    pub fn open(requested: Option<&Path>) -> Result<Self> {
        let devices = discover_devices()?;
        let device = match requested {
            Some(path) => {
                let canonical = fs::canonicalize(path).map_err(|error| {
                    Error::Device(format!("cannot resolve {}: {error}", path.display()))
                })?;
                devices
                    .into_iter()
                    .find(|device| device.path == canonical)
                    .ok_or_else(|| {
                        Error::Device(format!(
                            "{} is not a detected USB Discrete 8 SC (23e5:a2b4)",
                            path.display()
                        ))
                    })?
            }
            None => {
                if devices.len() > 1 {
                    return Err(Error::Device(
                        "multiple Discrete 8 devices found; choose one with --device".into(),
                    ));
                }
                devices.into_iter().next().ok_or_else(|| Error::Device("Discrete 8 not found; check USB connection and release it from the Windows VM".into()))?
            }
        };
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32)
            .open(&device.path)
            .map_err(|error| {
                Error::Device(format!(
                    "cannot open {}: {error}. Check hidraw access permissions; see README.md",
                    device.path.display()
                ))
            })?;
        Ok(Self {
            file,
            path: device.path,
            control: crate::control_lock::ControlLock::default(),
            buffered: VecDeque::new(),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl HidTransport {
    fn read_raw(&mut self) -> Result<Option<Report>> {
        let mut bytes = [0; REPORT_LEN + 1];
        match self.file.read(&mut bytes) {
            Ok(REPORT_LEN) => Ok(Some(
                bytes[..REPORT_LEN].try_into().expect("complete report"),
            )),
            Ok(0) => Err(Error::Device(
                "HID device disconnected (end of stream)".into(),
            )),
            Ok(length) => Err(Error::Device(format!(
                "invalid HID read length: {length}, expected {REPORT_LEN}"
            ))),
            Err(error)
                if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) =>
            {
                Ok(None)
            }
            Err(error) => Err(error.into()),
        }
    }
    fn discard_stale_replies(&mut self) -> Result<()> {
        for _ in 0..256 {
            let Some(report) = self.read_raw()? else {
                return Ok(());
            };
            if report[0] != 0x75 {
                if self.buffered.len() == 64 {
                    self.buffered.pop_front();
                }
                self.buffered.push_back(report);
            }
        }
        Err(Error::Device(
            "HID input did not drain before a control transaction".into(),
        ))
    }
}
impl Transport for HidTransport {
    fn ready_to_write(&mut self) -> Result<bool> {
        self.control.ready(&self.file, Instant::now())
    }
    fn read_report(&mut self) -> Result<Option<Report>> {
        self.control.tick(&self.file, Instant::now())?;
        if let Some(report) = self.buffered.pop_front() {
            return Ok(Some(report));
        }
        let report = self.read_raw()?;
        if let Some(report) = &report {
            self.control.observe(report, Instant::now());
        }
        Ok(report)
    }
    fn write_report(&mut self, report: &Report) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !self.ready_to_write()? {
            if Instant::now() >= deadline {
                return Err(Error::Device(
                    "Timed out waiting for the shared HID control channel".into(),
                ));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        // Exclude old replies before starting a newly reserved transaction.
        self.discard_stale_replies()?;
        // Exactly one OS write. Never retry a partial/failed setting command.
        match self.file.write(report) {
            Ok(REPORT_LEN) => self.control.written(report, Instant::now()),
            Ok(length) => {
                self.control.failed_or_setting(Instant::now());
                return Err(Error::Device(format!(
                    "short HID write: {length} of {REPORT_LEN} bytes; command outcome is unknown"
                )));
            }
            Err(error) => {
                self.control.failed_or_setting(Instant::now());
                return Err(error.into());
            }
        }
        if report[0] != 0x74 {
            std::thread::sleep(crate::control_lock::QUIET);
            self.control.tick(&self.file, Instant::now())?;
        }
        Ok(())
    }
}
impl Drop for HidTransport {
    fn drop(&mut self) {
        std::thread::sleep(self.control.closing_delay(Instant::now()));
        let _ = self.control.release(&self.file);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_exact_usb_identity_only() {
        assert!(matches_device(
            "HID_ID=0003:000023E5:0000A2B4\nHID_NAME=Discrete8"
        ));
        assert!(!matches_device("HID_ID=0005:000023E5:0000A2B4"));
        assert!(!matches_device("HID_ID=0003:000023E5:0000A2B5"));
        assert!(!matches_device("HID_NAME=000023E5:0000A2B4"));
    }
}

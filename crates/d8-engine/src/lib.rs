//! Discrete 8 commands and Linux HID transport, independent of any user interface.
//!
//! A successful send means the OS accepted a report, not that the device confirmed
//! its setting. Readback is obtained separately from periodic reports and queries.

mod auraverb;
pub use auraverb::{AuraConfig, AuraReturn, AuraSend};
#[cfg(target_os = "linux")]
mod control_lock;
#[cfg(target_os = "linux")]
mod device;
#[cfg(windows)]
#[path = "device_windows.rs"]
mod device;
mod settings;
pub use settings::{DeviceSetting, DeviceSettings, Monitor2Mode, SCREEN_METERS};
mod diagnostics;
pub use diagnostics::{UnknownField, unknown_fields, unknown_status_fields};
mod meter;
pub use meter::{
    MeterLevel, MeterSnapshot, RawMeterFrame, UNMAPPED_METER_COUNT, is_unknown_meter,
    unmapped_meter_address,
};
mod mixer;
mod output;
pub use output::{Output, OutputLevel, OutputSetting, OutputState};
mod preamp_controls;
pub use preamp_controls::{PreampPair, SampleRate, link_plan};
mod protocol;
mod readback;
mod routing;
mod simulator;
pub use readback::{DeviceSnapshot, Incoming, PreampState, Query, decode_report, startup_commands};
pub use simulator::SimulatedTransport;

pub use device::{DeviceInfo, HidTransport, discover_devices};
#[cfg(windows)]
pub use device::{
    WINDOWS_HID_BACKEND, WindowsHidCandidate, WindowsHidInventory, windows_hid_inventory,
};
pub use mixer::{Mix, MixerSlot, MixerState};
pub use protocol::{
    Channel, Command, CommandKey, CommandKind, Gain, InputType, REPORT_LEN, Report, Setting,
};
pub use routing::{MixerSource, RoutingLayout, RoutingTable, SourceGroup};

use std::{fmt, io};

#[derive(Debug)]
pub enum Error {
    InvalidValue(String),
    Device(String),
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidValue(message) | Self::Device(message) => f.write_str(message),
            Self::Io(error) => write!(f, "USB I/O failed: {error}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Implement this to substitute recording or simulated transports for USB.
pub trait Transport: Send {
    /// Reserve the output channel without blocking. False has no write/log side effect.
    fn ready_to_write(&mut self) -> Result<bool> {
        Ok(true)
    }
    fn write_report(&mut self, report: &Report) -> Result<()>;
    /// Nonblocking: None means no complete report is available yet.
    fn read_report(&mut self) -> Result<Option<Report>> {
        Ok(None)
    }
}

impl<T: Transport + ?Sized> Transport for Box<T> {
    fn ready_to_write(&mut self) -> Result<bool> {
        (**self).ready_to_write()
    }
    fn write_report(&mut self, report: &Report) -> Result<()> {
        (**self).write_report(report)
    }
    fn read_report(&mut self) -> Result<Option<Report>> {
        (**self).read_report()
    }
}

pub struct Engine<T: Transport> {
    transport: T,
}

impl<T: Transport> Engine<T> {
    pub fn new(transport: T) -> Self {
        Self { transport }
    }

    /// Send exactly one command. This does not claim device acknowledgement.
    pub fn send(&mut self, command: Command) -> Result<()> {
        self.send_observed(command, |_, _| {})
    }

    /// Observe the exact report passed to the transport and its write result.
    /// Called once per attempt, including failed writes; no automatic retries.
    pub fn send_observed(
        &mut self,
        command: Command,
        observe: impl FnOnce(&Report, &Result<()>),
    ) -> Result<()> {
        let report = command.report();
        let result = self.transport.write_report(&report);
        observe(&report, &result);
        result
    }

    /// A busy shared control channel is deferred, not treated as a failed write.
    pub fn try_send_observed(
        &mut self,
        command: Command,
        observe: impl FnOnce(&Report, &Result<()>),
    ) -> Result<bool> {
        if !self.transport.ready_to_write()? {
            return Ok(false);
        }
        self.send_observed(command, observe)?;
        Ok(true)
    }

    pub fn receive(&mut self) -> Result<Option<Incoming>> {
        self.transport
            .read_report()?
            .map(|report| decode_report(&report))
            .transpose()
    }

    /// Read a fresh complete snapshot, emitting only nine read-only queries.
    pub fn synchronize(
        &mut self,
        timeout: std::time::Duration,
        mut observe: impl FnMut(Command, &Report, &Result<()>),
    ) -> Result<DeviceSnapshot> {
        use std::{
            thread,
            time::{Duration, Instant},
        };
        let deadline = Instant::now() + timeout;
        let mut collector = readback::Collector::default();
        for command in startup_commands() {
            if Instant::now() >= deadline {
                return Err(Error::Device(
                    "initial state read timed out; controls remain unavailable".into(),
                ));
            }
            let CommandKind::Query(query) = command.kind() else {
                unreachable!()
            };
            self.send_observed(command, |report, result| observe(command, report, result))
                .map_err(|error| Error::Device(format!(
                    "State read failed while sending {query}: {error}. No setting commands were sent."
                )))?;
            let sent = Instant::now();
            loop {
                if Instant::now() >= deadline {
                    return Err(Error::Device(format!(
                        "timed out waiting for {query}; no settings were applied"
                    )));
                }
                if let Some(incoming) = self.receive()? {
                    let answered = incoming.answers(query);
                    collector.accept(incoming);
                    if answered {
                        break;
                    }
                } else {
                    thread::sleep(Duration::from_millis(2));
                }
            }
            // Keep draining while spacing requests; no settings are written.
            while sent.elapsed() < Duration::from_millis(20) {
                if let Some(incoming) = self.receive()? {
                    collector.accept(incoming);
                } else {
                    thread::sleep(Duration::from_millis(2));
                }
            }
        }
        loop {
            if let Some(snapshot) = collector.complete() {
                return Ok(snapshot);
            }
            if Instant::now() >= deadline {
                return Err(Error::Device(
                    "timed out waiting for preamp state; no settings were applied".into(),
                ));
            }
            if let Some(incoming) = self.receive()? {
                collector.accept(incoming);
            } else {
                thread::sleep(Duration::from_millis(2));
            }
        }
    }

    pub fn into_transport(self) -> T {
        self.transport
    }
}

/// A preview transport that never opens or discovers hardware.
#[derive(Default)]
pub struct PreviewTransport;

impl Transport for PreviewTransport {
    fn write_report(&mut self, _report: &Report) -> Result<()> {
        Ok(())
    }
}

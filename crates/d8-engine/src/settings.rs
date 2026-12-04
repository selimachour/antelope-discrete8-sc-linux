use crate::{Error, Result};

/// Raw periodic settings; unknown packed bits remain available for edits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeviceSettings {
    pub oscillators: u8,
    pub monitor_trim: u8,
    pub brightness: u8,
    pub line_out: u8,
}
impl DeviceSettings {
    pub const PREVIEW: Self = Self {
        oscillators: 0xc0,
        monitor_trim: 1,
        brightness: 70,
        line_out: 96,
    };
    pub fn from_report(r: &crate::Report) -> Self {
        Self {
            oscillators: r[20],
            monitor_trim: r[25],
            brightness: r[26],
            line_out: r[31],
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeviceSetting {
    Oscillators(u8),
    MonitorTrim(u8),
    Brightness(u8),
    LineLevel(u8),
}
impl DeviceSetting {
    pub fn index(self) -> usize {
        match self {
            Self::Oscillators(_) => 0,
            Self::MonitorTrim(_) => 1,
            Self::Brightness(_) => 2,
            Self::LineLevel(_) => 3,
        }
    }
    pub(crate) fn validate(self) -> Result<()> {
        let valid = match self {
            Self::Oscillators(_) => true,
            Self::MonitorTrim(v) => (14..=20).contains(&v),
            Self::Brightness(v) => v <= 100,
            Self::LineLevel(v) => v <= 96,
        };
        if valid {
            Ok(())
        } else {
            Err(Error::InvalidValue(
                "device setting outside captured range".into(),
            ))
        }
    }
    pub(crate) fn encode(self, r: &mut crate::Report) {
        r[4] = 0x12;
        match self {
            Self::Oscillators(v) => {
                r[16] = 0x0a;
                r[17] = v;
            }
            Self::Brightness(v) => {
                r[16] = 0x0e;
                r[17] = v;
            }
            Self::MonitorTrim(v) => {
                r[4] = 0x54;
                r[16] = 0xcb;
                r[17] = 0x42;
                r[19] = 1;
                r[20] = 20 - v;
            }
            Self::LineLevel(v) => {
                r[4] = 0x13;
                r[16] = 0x47;
                r[17] = 3;
                r[18] = v;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Engine, SimulatedTransport};
    use std::time::Duration;
    #[test]
    fn settings_roundtrip_and_reject_outside_captured_ranges() {
        let mut engine = Engine::new(SimulatedTransport::default());
        for setting in [
            DeviceSetting::Oscillators(0x9b),
            DeviceSetting::MonitorTrim(15),
            DeviceSetting::Brightness(40),
            DeviceSetting::LineLevel(20),
        ] {
            engine.send(Command::device(setting).unwrap()).unwrap();
        }
        let state = engine
            .synchronize(Duration::from_secs(1), |_, _, _| {})
            .unwrap()
            .settings;
        assert_eq!(
            state,
            DeviceSettings {
                oscillators: 0x9b,
                monitor_trim: 21,
                brightness: 40,
                line_out: 20
            }
        );
        for setting in [
            DeviceSetting::MonitorTrim(13),
            DeviceSetting::MonitorTrim(21),
            DeviceSetting::Brightness(101),
            DeviceSetting::LineLevel(97),
        ] {
            assert!(Command::device(setting).is_err());
        }
    }
}

use crate::{Error, Result};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Monitor2Mode {
    Reamp,
    Monitor2,
}
impl Monitor2Mode {
    pub const ALL: [Self; 2] = [Self::Monitor2, Self::Reamp];
    pub fn name(self) -> &'static str {
        match self {
            Self::Reamp => "Reamp",
            Self::Monitor2 => "Monitor 2",
        }
    }
    pub fn code(self) -> u8 {
        match self {
            Self::Reamp => 0,
            Self::Monitor2 => 1,
        }
    }
}

impl std::str::FromStr for Monitor2Mode {
    type Err = Error;
    fn from_str(value: &str) -> Result<Self> {
        match value.to_ascii_lowercase().as_str() {
            "monitor2" | "monitor-2" => Ok(Self::Monitor2),
            "reamp" => Ok(Self::Reamp),
            _ => Err(Error::InvalidValue("mode must be monitor2 or reamp".into())),
        }
    }
}

/// Raw periodic settings; unknown packed bits remain available for edits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeviceSettings {
    pub oscillators: u8,
    pub monitor_trim: u8,
    pub brightness: u8,
    pub line_out: u8,
    pub screen_meter: u8,
    pub talkback: u8,
}
impl DeviceSettings {
    pub const PREVIEW: Self = Self {
        oscillators: 0xc0,
        monitor_trim: 1,
        brightness: 70,
        line_out: 96,
        screen_meter: 0,
        talkback: 0,
    };
    pub fn talkback_active(self) -> bool {
        self.talkback & 8 != 0
    }
    pub fn talkback_source(self) -> Option<u8> {
        let code = self.talkback >> 4;
        (code <= 8).then_some(code)
    }
    pub fn monitor2_mode(self) -> Monitor2Mode {
        if self.monitor_trim & 1 == 0 {
            Monitor2Mode::Reamp
        } else {
            Monitor2Mode::Monitor2
        }
    }
    pub fn from_report(r: &crate::Report) -> Self {
        Self {
            oscillators: r[20],
            monitor_trim: r[25],
            brightness: r[26],
            line_out: r[31],
            screen_meter: r[112],
            talkback: r[67],
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeviceSetting {
    Oscillators(u8),
    Monitor2Mode(Monitor2Mode),
    MonitorTrim(u8),
    Brightness(u8),
    LineLevel(u8),
    ScreenMeter(u8),
    TalkbackSource(u8),
    TalkbackButton(bool),
}
impl DeviceSetting {
    pub fn index(self) -> usize {
        match self {
            Self::Oscillators(_) => 0,
            Self::Monitor2Mode(_) => 4,
            Self::MonitorTrim(_) => 1,
            Self::Brightness(_) => 2,
            Self::LineLevel(_) => 3,
            Self::ScreenMeter(_) => 5,
            Self::TalkbackSource(_) => 6,
            Self::TalkbackButton(_) => 7,
        }
    }
    pub(crate) fn validate(self) -> Result<()> {
        let valid = match self {
            Self::Oscillators(_) | Self::Monitor2Mode(_) => true,
            Self::MonitorTrim(v) => (14..=20).contains(&v),
            Self::Brightness(v) => v <= 100,
            Self::LineLevel(v) => v <= 96,
            Self::ScreenMeter(v) => v <= 11,
            Self::TalkbackSource(v) => v <= 8,
            Self::TalkbackButton(_) => true,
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
            // Write encodings are sibling-derived; D8 owners confirmed the readback fields.
            Self::ScreenMeter(source) => {
                r[4] = 0x13;
                r[16] = 0x49;
                r[17] = 0;
                r[18] = source;
            }
            Self::TalkbackSource(source) => {
                r[16] = 0x27;
                r[17] = source;
            }
            Self::TalkbackButton(on) => {
                r[16] = 0x1f;
                r[17] = u8::from(on);
            }
            Self::Monitor2Mode(mode) => {
                r[16] = 0x21;
                r[17] = mode.code();
            }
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

/// Display labels established by the D8 owner; these are screen meters, not routing.
pub const SCREEN_METERS: [&str; 12] = [
    "Preamp",
    "Computer Play",
    "ADAT In",
    "S/PDIF In",
    "Line Out",
    "Headphones 1 Out",
    "Headphones 2 Out",
    "Monitor Out",
    "Reamp / Monitor 2",
    "ADAT Out",
    "S/PDIF Out",
    "Mixer In",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Engine, SimulatedTransport};
    use std::time::Duration;
    #[test]
    fn owner_mappings_and_sibling_commands_preserve_packed_state() {
        let mut report = [0; 320];
        report[67] = 0x8d;
        report[68] = 40;
        report[112] = 11;
        let state = DeviceSettings::from_report(&report);
        assert_eq!(state.talkback_source(), Some(8));
        assert!(state.talkback_active());
        assert_eq!(state.screen_meter, 11);
        let mut initial = SimulatedTransport::default().snapshot();
        initial.settings.talkback = 0x25;
        let mut simulated = SimulatedTransport::from_snapshot(initial);
        for (setting, length, opcode, value) in [
            (DeviceSetting::ScreenMeter(11), 0x13, 0x49, 0),
            (DeviceSetting::TalkbackSource(8), 0x12, 0x27, 8),
            (DeviceSetting::TalkbackButton(true), 0x12, 0x1f, 1),
            (DeviceSetting::TalkbackButton(false), 0x12, 0x1f, 0),
        ] {
            let packet = Command::device(setting).unwrap().report();
            assert_eq!(
                [packet[0], packet[4], packet[16], packet[17]],
                [0x70, length, opcode, value]
            );
            assert_eq!(packet[18], if opcode == 0x49 { 11 } else { 0 });
            // This tests the sibling-derived recipe, not capture verification.
            crate::Transport::write_report(&mut simulated, &packet).unwrap();
        }
        assert_eq!(simulated.snapshot().settings.screen_meter, 11);
        assert_eq!(simulated.snapshot().settings.talkback, 0x85);
        assert!(Command::device(DeviceSetting::ScreenMeter(12)).is_err());
        assert!(Command::device(DeviceSetting::TalkbackSource(9)).is_err());
        let state = DeviceSettings {
            talkback: 0xf8,
            ..state
        };
        assert_eq!(state.talkback_source(), None);
    }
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
                line_out: 20,
                ..DeviceSettings::PREVIEW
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

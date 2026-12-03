use crate::{Error, Result};

/// Hardware main outputs. Their IDs are distinct from internal mix IDs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Output {
    Monitor1,
    Monitor2,
    Headphones1,
    Headphones2,
}

impl Output {
    pub const ALL: [Self; 4] = [
        Self::Monitor1,
        Self::Monitor2,
        Self::Headphones1,
        Self::Headphones2,
    ];
    pub const fn index(self) -> usize {
        match self {
            Self::Monitor1 => 0,
            Self::Monitor2 => 1,
            Self::Headphones1 => 2,
            Self::Headphones2 => 3,
        }
    }
    pub const fn level_id(self) -> u8 {
        match self {
            Self::Monitor1 => 0,
            Self::Monitor2 => 4,
            Self::Headphones1 => 1,
            Self::Headphones2 => 2,
        }
    }
    pub const fn dim_id(self) -> u8 {
        match self {
            Self::Monitor1 => 2,
            Self::Monitor2 => 4,
            Self::Headphones1 => 0,
            Self::Headphones2 => 1,
        }
    }
    pub const fn status_offset(self) -> usize {
        match self {
            Self::Monitor1 => 28,
            Self::Monitor2 => 32,
            Self::Headphones1 => 29,
            Self::Headphones2 => 30,
        }
    }
    pub const fn dim_mask(self) -> u8 {
        1 << self.dim_id()
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Monitor1 => "Monitor 1",
            Self::Monitor2 => "Monitor 2",
            Self::Headphones1 => "Headphones 1",
            Self::Headphones2 => "Headphones 2",
        }
    }
    pub fn slug(self) -> &'static str {
        match self {
            Self::Monitor1 => "monitor1",
            Self::Monitor2 => "monitor2",
            Self::Headphones1 => "headphones1",
            Self::Headphones2 => "headphones2",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OutputLevel(i8);
impl OutputLevel {
    pub const MIN: i16 = -96;
    pub const MAX: i16 = 0;
    pub fn new(db: i16) -> Result<Self> {
        if (Self::MIN..=Self::MAX).contains(&db) {
            Ok(Self(db as i8))
        } else {
            Err(Error::InvalidValue(
                "output level must be a whole number from -96 to 0 dB".into(),
            ))
        }
    }
    pub fn db(self) -> i8 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OutputSetting {
    Level(OutputLevel),
    Mute(bool),
    Dim(bool),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OutputState {
    pub level: Option<OutputLevel>,
    pub muted: bool,
    pub dimmed: bool,
    pub raw_level: u8,
    pub raw_dim_flags: u8,
}
impl OutputState {
    pub fn from_raw(output: Output, raw_level: u8, raw_dim_flags: u8) -> Self {
        Self {
            level: OutputLevel::new(-i16::from(raw_level & 0x7f)).ok(),
            muted: raw_level & 0x80 != 0,
            dimmed: raw_dim_flags & output.dim_mask() != 0,
            raw_level,
            raw_dim_flags,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Engine, SimulatedTransport};
    use std::time::Duration;

    #[test]
    fn invalid_levels_remain_unknown_and_simulated_scalar_edits_preserve_companions() {
        assert!(OutputLevel::new(-97).is_err());
        assert!(OutputLevel::new(1).is_err());
        let unknown = OutputState::from_raw(Output::Monitor1, 127, 0x80);
        assert!(unknown.level.is_none());
        assert_eq!(unknown.raw_dim_flags, 0x80);
        let mut snapshot = SimulatedTransport::default().snapshot();
        snapshot.outputs = Output::ALL.map(|output| OutputState::from_raw(output, 60, 0x80));
        let original = snapshot;
        let mut engine = Engine::new(SimulatedTransport::from_snapshot(snapshot));
        engine
            .send(Command::output_level(
                Output::Monitor2,
                OutputLevel::new(-30).unwrap(),
            ))
            .unwrap();
        engine
            .send(Command::output_mute(Output::Monitor2, true))
            .unwrap();
        engine
            .send(Command::output_dim(Output::Monitor2, true))
            .unwrap();
        engine
            .send(Command::output_dim(Output::Headphones2, true))
            .unwrap();
        let observed = engine
            .synchronize(Duration::from_secs(2), |_, _, _| {})
            .unwrap();
        assert_eq!(observed.preamps, original.preamps);
        assert_eq!(observed.mixes, original.mixes);
        assert_eq!(observed.routing, original.routing);
        let monitor = observed.outputs[Output::Monitor2.index()];
        assert_eq!(monitor.level.unwrap().db(), -30);
        assert!(monitor.muted && monitor.dimmed);
        assert_eq!(monitor.raw_dim_flags, 0x80 | 0x10 | 0x02);
        assert!(observed.outputs[Output::Headphones2.index()].dimmed);
        for output in [Output::Monitor1, Output::Headphones1] {
            let state = observed.outputs[output.index()];
            assert_eq!(state.level.unwrap().db(), -60);
            assert!(!state.muted && !state.dimmed);
        }
    }
}

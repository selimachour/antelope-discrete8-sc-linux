use crate::{Error, Result};

/// Complete AuraVerb send pair. The shared input routing is a separate setting.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuraSend {
    level_db: i16,
    companion: u8,
}

impl AuraSend {
    pub const MIN: i16 = -96;
    /// Construct a raw send pair, preserving out-of-range pan readback verbatim.
    pub fn new(level_db: i16, companion: u8) -> Result<Self> {
        if !(Self::MIN..=0).contains(&level_db) {
            return Err(Error::InvalidValue(
                "AuraVerb send must be -96..0 dB".into(),
            ));
        }
        Ok(Self {
            level_db,
            companion,
        })
    }
    pub fn level_db(self) -> i16 {
        self.level_db
    }
    pub fn companion(self) -> u8 {
        self.companion
    }
    /// Pan is encoded as an unsigned value with centre at 32.
    /// Unrecognised raw values remain preserved until an explicit valid edit.
    pub fn pan(self) -> Option<i16> {
        let pan = i16::from(self.companion) - 32;
        (-30..=30).contains(&pan).then_some(pan)
    }
    pub fn with_pan(self, pan: i16) -> Result<Self> {
        if !(-30..=30).contains(&pan) {
            return Err(Error::InvalidValue("AuraVerb pan must be -30..30".into()));
        }
        Self::new(self.level_db, (pan + 32) as u8)
    }
    pub fn with_level(self, level_db: i16) -> Result<Self> {
        Self::new(level_db, self.companion)
    }
}

/// Raw whole configuration, including selector and the preserved density byte.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuraConfig([u8; 11]);
impl AuraConfig {
    pub const FIELDS: [(&'static str, usize, u8, u8); 8] = [
        ("Color", 2, 0, 100),
        ("Predelay", 3, 0, 150),
        ("Early Ref Gain", 5, 0, 100),
        ("Late Ref Delay", 6, 0, 150),
        ("Richness", 7, 0, 100),
        ("Reverb Time", 8, 0, 100),
        ("Room Size", 1, 0, 100),
        ("Reverb Level", 9, 1, 100),
    ];
    pub fn from_bytes(raw: [u8; 11]) -> Result<Self> {
        if raw[0] != 0
            || raw[10] > 1
            || Self::FIELDS
                .iter()
                .any(|(_, i, lo, hi)| !(*lo..=*hi).contains(&raw[*i]))
        {
            return Err(Error::InvalidValue("invalid AuraVerb configuration".into()));
        }
        Ok(Self(raw))
    }
    pub fn bytes(self) -> [u8; 11] {
        self.0
    }
    pub fn enabled(self) -> bool {
        self.0[10] != 0
    }
    pub fn with_enabled(mut self, enabled: bool) -> Self {
        self.0[10] = u8::from(enabled);
        self
    }
    pub fn with_field(mut self, index: usize, value: u8) -> Result<Self> {
        if !Self::FIELDS
            .iter()
            .any(|(_, i, lo, hi)| *i == index && (*lo..=*hi).contains(&value))
        {
            return Err(Error::InvalidValue(
                "invalid AuraVerb parameter/value".into(),
            ));
        }
        self.0[index] = value;
        Ok(self)
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuraReturn(u8);
impl AuraReturn {
    pub fn from_raw(raw: u8) -> Result<Self> {
        if raw & 127 > 96 {
            return Err(Error::InvalidValue("invalid AuraVerb return level".into()));
        }
        Ok(Self(raw))
    }
    pub fn raw(self) -> u8 {
        self.0
    }
    pub fn level_db(self) -> i16 {
        -i16::from(self.0 & 127)
    }
    pub fn muted(self) -> bool {
        self.0 & 128 != 0
    }
    pub fn with_mute(self, muted: bool) -> Self {
        Self((self.0 & 127) | (u8::from(muted) << 7))
    }
    pub fn with_level(self, db: i16) -> Result<Self> {
        if !(-90..=0).contains(&db) {
            return Err(Error::InvalidValue(
                "AuraVerb return must be -90..0 dB".into(),
            ));
        }
        Ok(Self((self.0 & 128) | ((-db) as u8)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Engine, MixerSlot, SimulatedTransport};
    use std::time::Duration;
    #[test]
    fn pan_roundtrips_and_preserves_unrecognised_readback() {
        for pan in -30..=30 {
            let state = AuraSend::new(-42, 255).unwrap().with_pan(pan).unwrap();
            assert_eq!(state.pan(), Some(pan));
            assert_eq!(state.companion(), (pan + 32) as u8);
            assert_eq!(state.level_db(), -42);
            assert_eq!(state.with_level(-20).unwrap().pan(), Some(pan));
        }
        let raw = AuraSend::new(-42, 255).unwrap();
        assert_eq!(raw.pan(), None);
        assert_eq!(raw.with_level(-20).unwrap().companion(), 255);
        for pan in [-31, 31, i16::MIN, i16::MAX] {
            assert!(raw.with_pan(pan).is_err());
        }
    }
    #[test]
    fn config_and_returns_roundtrip_and_preserve_density_and_companions() {
        let mut engine = Engine::new(SimulatedTransport::default());
        let mut expected = engine
            .synchronize(Duration::from_secs(1), |_, _, _| {})
            .unwrap();
        let mut raw = expected.aura_config.bytes();
        raw[4] = 77;
        let config = AuraConfig::from_bytes(raw)
            .unwrap()
            .with_field(7, 83)
            .unwrap()
            .with_enabled(false);
        engine.send(Command::aura_config(config)).unwrap();
        expected.aura_config = config;
        for index in 0..4 {
            let state = expected.aura_returns[index]
                .with_level(-10 * (index as i16 + 1))
                .unwrap()
                .with_mute(index == 1);
            engine
                .send(Command::aura_return(index as u8, state).unwrap())
                .unwrap();
            expected.aura_returns[index] = state;
        }
        assert_eq!(
            engine
                .synchronize(Duration::from_secs(1), |_, _, _| {})
                .unwrap(),
            expected
        );
        assert_eq!(expected.aura_config.bytes()[4], 77);
        assert!(Command::aura_return(4, expected.aura_returns[0]).is_err());
    }
    #[test]
    fn sends_roundtrip_without_changing_mixes_routing_or_other_sends() {
        let mut engine = Engine::new(SimulatedTransport::default());
        let original = engine
            .synchronize(Duration::from_secs(1), |_, _, _| {})
            .unwrap();
        let mut expected = original;
        for (slot, level, companion) in [(1, -96, 2), (2, -60, 32), (32, 0, 255)] {
            let original_send = AuraSend::new(-96, companion).unwrap();
            let state = original_send.with_level(level).unwrap();
            assert_eq!(state.companion(), companion);
            engine
                .send(Command::aura_send(MixerSlot::new(slot).unwrap(), state))
                .unwrap();
            expected.aura_sends[usize::from(slot - 1)] = state;
        }
        assert_eq!(
            engine
                .synchronize(Duration::from_secs(1), |_, _, _| {})
                .unwrap(),
            expected
        );
        for (level, companion) in [(-97, 0), (1, 255)] {
            assert!(AuraSend::new(level, companion).is_err());
        }
    }
}

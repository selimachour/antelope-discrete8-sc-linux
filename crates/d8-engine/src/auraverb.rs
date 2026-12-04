use crate::{Error, Result};

/// Complete AuraVerb send pair. The shared input routing is a separate setting.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuraSend {
    level_db: i16,
    pan: i16,
}

impl AuraSend {
    pub const MIN: i16 = -96;
    pub fn new(level_db: i16, pan: i16) -> Result<Self> {
        if !(Self::MIN..=0).contains(&level_db) || !(-30..=30).contains(&pan) {
            return Err(Error::InvalidValue(
                "AuraVerb send must be -96..0 dB with pan -30..30".into(),
            ));
        }
        Ok(Self { level_db, pan })
    }
    pub fn level_db(self) -> i16 {
        self.level_db
    }
    pub fn pan(self) -> i16 {
        self.pan
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Engine, MixerSlot, SimulatedTransport};
    use std::time::Duration;
    #[test]
    fn sends_roundtrip_without_changing_mixes_routing_or_other_sends() {
        let mut engine = Engine::new(SimulatedTransport::default());
        let original = engine
            .synchronize(Duration::from_secs(1), |_, _, _| {})
            .unwrap();
        let mut expected = original;
        for (slot, level, pan) in [(1, -96, -30), (2, -60, 0), (32, 0, 30)] {
            let state = AuraSend::new(level, pan).unwrap();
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
        for (level, pan) in [(-97, 0), (1, 0), (-20, -31), (-20, 31)] {
            assert!(AuraSend::new(level, pan).is_err());
        }
    }
}

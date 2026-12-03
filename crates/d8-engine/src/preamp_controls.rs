use crate::{Channel, Command, Error, InputType, PreampState, Result};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SampleRate(u8);
impl SampleRate {
    pub const ALL: [Self; 7] = [
        Self(0),
        Self(1),
        Self(2),
        Self(3),
        Self(4),
        Self(5),
        Self(6),
    ];
    pub fn from_code(code: u8) -> Option<Self> {
        (code < 7).then_some(Self(code))
    }
    pub fn from_hz(hz: u32) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|rate| rate.hz() == hz)
            .ok_or_else(|| {
                Error::InvalidValue(
                    "sample rate must be 32000, 44100, 48000, 88200, 96000, 176400 or 192000 Hz"
                        .into(),
                )
            })
    }
    pub fn code(self) -> u8 {
        self.0
    }
    pub fn hz(self) -> u32 {
        [32000, 44100, 48000, 88200, 96000, 176400, 192000][self.0 as usize]
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PreampPair(u8);
impl PreampPair {
    pub const ALL: [Self; 4] = [Self(0), Self(1), Self(2), Self(3)];
    pub fn new(first: u8) -> Result<Self> {
        if [1, 3, 5, 7].contains(&first) {
            Ok(Self((first - 1) / 2))
        } else {
            Err(Error::InvalidValue(
                "pair starts at preamp 1, 3, 5 or 7".into(),
            ))
        }
    }
    pub fn index(self) -> usize {
        self.0 as usize
    }
    pub fn first(self) -> Channel {
        Channel::new(self.0 * 2 + 1).expect("valid pair")
    }
    pub fn second(self) -> Channel {
        Channel::new(self.0 * 2 + 2).expect("valid pair")
    }
}

/// Reproduce the captured Windows enable sequence, validating before any writes.
pub fn link_plan(
    pair: PreampPair,
    enabled: bool,
    preamps: &[PreampState; 8],
) -> Result<Vec<Command>> {
    let mut commands = vec![Command::preamp_link(pair, enabled)];
    if enabled {
        let left = preamps[pair.index() * 2];
        let right = preamps[pair.index() * 2 + 1];
        let input = left
            .input
            .ok_or_else(|| Error::InvalidValue("cannot link an unknown input mode".into()))?;
        let gain = left
            .gain
            .ok_or_else(|| Error::InvalidValue("cannot link an unknown gain".into()))?;
        if input == InputType::Instrument && pair.index() != 0 {
            return Err(Error::InvalidValue(
                "unsupported linked instrument mode".into(),
            ));
        }
        if right.input != Some(input) {
            commands.push(Command::input(pair.second(), input)?);
        }
        if right.gain != Some(gain) {
            commands.push(Command::gain(pair.second(), gain));
        }
    }
    Ok(commands)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Engine, SimulatedTransport};
    use std::time::Duration;
    #[test]
    fn rate_and_phase_readback_preserve_companion_state() {
        let mut engine = Engine::new(SimulatedTransport::default());
        let before = engine
            .synchronize(Duration::from_secs(2), |_, _, _| {})
            .unwrap();
        let ch = Channel::new(8).unwrap();
        engine.send(Command::phantom(ch, true)).unwrap();
        engine.send(Command::phase(ch, true)).unwrap();
        engine
            .send(Command::sample_rate(SampleRate::from_hz(96000).unwrap()))
            .unwrap();
        let after = engine
            .synchronize(Duration::from_secs(2), |_, _, _| {})
            .unwrap();
        assert_eq!(after.sample_rate.unwrap().hz(), 96000);
        assert!(after.preamps[7].phase_inverted() && after.preamps[7].phantom_power());
        assert_eq!(after.preamps[7].input, Some(InputType::Mic));
        assert_eq!(&before.preamps[..7], &after.preamps[..7]);
        assert_eq!(before.mixes, after.mixes);
        assert!(SampleRate::from_hz(12345).is_err());
        assert!(SampleRate::from_code(7).is_none());
        for n in [0, 2, 4, 6, 8, 255] {
            assert!(PreampPair::new(n).is_err());
        }
    }
}

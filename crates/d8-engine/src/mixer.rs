use crate::{Error, Result};
use std::{fmt, str::FromStr};

/// Captured strip-write IDs; independent of the master-output IDs.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Mix {
    #[default]
    Monitor1,
    Monitor2,
    Headphones1,
    Headphones2,
}

impl Mix {
    pub const ALL: [Self; 4] = [
        Self::Monitor1,
        Self::Monitor2,
        Self::Headphones1,
        Self::Headphones2,
    ];
    pub const fn id(self) -> u8 {
        match self {
            Self::Monitor1 => 0,
            Self::Headphones1 => 1,
            Self::Headphones2 => 2,
            Self::Monitor2 => 3,
        }
    }
    pub const fn index(self) -> usize {
        self.id() as usize
    }
    pub fn from_id(id: u8) -> Result<Self> {
        match id {
            0 => Ok(Self::Monitor1),
            1 => Ok(Self::Headphones1),
            2 => Ok(Self::Headphones2),
            3 => Ok(Self::Monitor2),
            _ => Err(Error::InvalidValue("mixer ID must be 0..3".into())),
        }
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

impl fmt::Display for Mix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Mix {
    type Err = Error;
    fn from_str(value: &str) -> Result<Self> {
        match value.to_ascii_lowercase().as_str() {
            "monitor1" | "mon1" => Ok(Self::Monitor1),
            "monitor2" | "mon2" => Ok(Self::Monitor2),
            "headphones1" | "headphone1" | "hp1" => Ok(Self::Headphones1),
            "headphones2" | "headphone2" | "hp2" => Ok(Self::Headphones2),
            _ => Err(Error::InvalidValue(
                "mix must be monitor1, monitor2, headphones1 or headphones2".into(),
            )),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MixerSlot(u8);

impl MixerSlot {
    pub fn new(slot: u8) -> Result<Self> {
        if (1..=32).contains(&slot) {
            Ok(Self(slot))
        } else {
            Err(Error::InvalidValue(
                "mixer slot must be between 1 and 32".into(),
            ))
        }
    }

    pub fn number(self) -> u8 {
        self.0
    }
}

/// Complete strip state: volume, pan, mute and solo are written together.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MixerState {
    volume_db: i8,
    pan: i8,
    mute: bool,
    solo: bool,
}

impl MixerState {
    pub const VOLUME_MIN: i16 = -90;
    pub const VOLUME_MAX: i16 = 0;
    pub const PAN_MIN: i16 = -30;
    pub const PAN_MAX: i16 = 30;

    pub fn new(volume_db: i16, pan: i16) -> Result<Self> {
        if !(Self::VOLUME_MIN..=Self::VOLUME_MAX).contains(&volume_db) {
            return Err(Error::InvalidValue(
                "mixer volume must be a whole number from -90 to 0 dB".into(),
            ));
        }
        if !(Self::PAN_MIN..=Self::PAN_MAX).contains(&pan) {
            return Err(Error::InvalidValue(
                "pan must be a whole number from -30 to +30".into(),
            ));
        }
        Ok(Self {
            volume_db: volume_db as i8,
            pan: pan as i8,
            mute: false,
            solo: false,
        })
    }

    pub fn volume_db(self) -> i8 {
        self.volume_db
    }
    pub fn pan(self) -> i8 {
        self.pan
    }
    pub fn with_mute(mut self, mute: bool) -> Self {
        self.mute = mute;
        self
    }
    pub fn with_solo(mut self, solo: bool) -> Self {
        self.solo = solo;
        self
    }
    pub fn mute(self) -> bool {
        self.mute
    }
    pub fn solo(self) -> bool {
        self.solo
    }
}

#[cfg(test)]
mod endpoint_tests {
    use super::*;
    use crate::{Command, Incoming, decode_report};
    #[test]
    fn pan_values_roundtrip_without_colliding_with_mute_or_solo() {
        for pan in -30..=30 {
            for mute in [false, true] {
                for solo in [false, true] {
                    let state = MixerState::new(-20, pan)
                        .unwrap()
                        .with_mute(mute)
                        .with_solo(solo);
                    let wire =
                        Command::mixer(Mix::Monitor1, MixerSlot::new(1).unwrap(), state).report();
                    assert_eq!(wire[21] & 63, (pan + 32) as u8);
                    assert_eq!(wire[21] & 64 != 0, mute);
                    assert_eq!(wire[21] & 128 != 0, solo);
                    let mut reply = [0; 320];
                    reply[0] = 0x75;
                    reply[4] = 0x40;
                    reply[5] = 1;
                    reply[8] = 4;
                    for i in 0..32 {
                        reply[18 + 2 * i] = 90;
                        reply[19 + 2 * i] = 32;
                    }
                    reply[18..20].copy_from_slice(&wire[20..22]);
                    let Incoming::Mixer { states, .. } = decode_report(&reply).unwrap() else {
                        panic!("mixer")
                    };
                    assert_eq!(states[0], state);
                }
            }
        }
        assert!(MixerState::new(-20, 31).is_err());
        assert!(MixerState::new(-20, -31).is_err());
    }
}

use crate::{Error, Result};
use std::{fmt, str::FromStr};

/// Only mixes with a captured address can be selected.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mix {
    Monitor1,
}

impl Mix {
    pub fn slug(self) -> &'static str {
        match self {
            Self::Monitor1 => "monitor1",
        }
    }
}

impl fmt::Display for Mix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Monitor1 => f.write_str("Monitor 1"),
        }
    }
}

impl FromStr for Mix {
    type Err = Error;
    fn from_str(value: &str) -> Result<Self> {
        match value.to_ascii_lowercase().as_str() {
            "monitor1" | "mon1" => Ok(Self::Monitor1),
            _ => Err(Error::InvalidValue(
                "only monitor1 is decoded and supported".into(),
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

use crate::Report;

/// Approximately negative dBFS encoded as positive attenuation. The raw byte is
/// retained: 96 is floor/silence, and larger codes have no established meaning.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MeterLevel(u8);
impl MeterLevel {
    pub const FLOOR: Self = Self(96);
    pub const fn from_raw(raw: u8) -> Self {
        Self(raw)
    }
    pub const fn raw(self) -> u8 {
        self.0
    }
    pub const fn dbfs(self) -> Option<i16> {
        if self.0 < 96 {
            Some(-(self.0 as i16))
        } else {
            None
        }
    }
    pub const fn at_floor(self) -> bool {
        self.0 == 96
    }
}

/// Physical preamp levels, shared logical inputs before per-mix fader/pan, and the independently
/// mapped Monitor 1 stereo bus. Other output pairs and clip flags remain unknown.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MeterSnapshot {
    /// Physical preamp raw levels; negative-dB convention is provisional, not calibrated.
    pub preamps: [MeterLevel; 8],
    pub inputs: [MeterLevel; 32],
    pub monitor1: [MeterLevel; 2],
}
impl MeterSnapshot {
    pub const SILENT: Self = Self {
        preamps: [MeterLevel::FLOOR; 8],
        inputs: [MeterLevel::FLOOR; 32],
        monitor1: [MeterLevel::FLOOR; 2],
    };
    pub(crate) fn from_report(report: &Report) -> Self {
        Self {
            preamps: std::array::from_fn(|index| MeterLevel::from_raw(report[116 + index])),
            inputs: std::array::from_fn(|index| MeterLevel::from_raw(report[208 + index])),
            monitor1: [
                MeterLevel::from_raw(report[204]),
                MeterLevel::from_raw(report[205]),
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_scale_is_a_level_floor_is_not_a_measurement_and_reserved_is_retained() {
        for raw in 0..=255 {
            let level = MeterLevel::from_raw(raw);
            assert_eq!(level.raw(), raw);
            assert_eq!(level.at_floor(), raw == 96);
            assert_eq!(level.dbfs(), (raw < 96).then_some(-i16::from(raw)));
        }
    }
}

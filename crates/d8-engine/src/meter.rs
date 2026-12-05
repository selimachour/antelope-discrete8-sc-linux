use crate::{Output, Report};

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
/// mapped four stereo mix buses. Physical post-master taps and clip flags remain unknown.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MeterSnapshot {
    /// Physical preamp raw levels; negative-dB convention is provisional, not calibrated.
    pub preamps: [MeterLevel; 8],
    pub inputs: [MeterLevel; 32],
    pub aura_input: MeterLevel,
    pub aura_output: [MeterLevel; 2],
    pub monitor1: [MeterLevel; 2],
    pub monitor2: [MeterLevel; 2],
    pub headphones1: [MeterLevel; 2],
    pub headphones2: [MeterLevel; 2],
}
impl MeterSnapshot {
    pub const SILENT: Self = Self {
        preamps: [MeterLevel::FLOOR; 8],
        inputs: [MeterLevel::FLOOR; 32],
        aura_input: MeterLevel::FLOOR,
        aura_output: [MeterLevel::FLOOR; 2],
        monitor1: [MeterLevel::FLOOR; 2],
        monitor2: [MeterLevel::FLOOR; 2],
        headphones1: [MeterLevel::FLOOR; 2],
        headphones2: [MeterLevel::FLOOR; 2],
    };
    pub fn output(self, output: Output) -> [MeterLevel; 2] {
        match output {
            Output::Monitor1 => self.monitor1,
            Output::Monitor2 => self.monitor2,
            Output::Headphones1 => self.headphones1,
            Output::Headphones2 => self.headphones2,
        }
    }
    pub(crate) fn from_report(report: &Report) -> Self {
        Self {
            aura_input: MeterLevel::from_raw(report[240]),
            aura_output: [
                MeterLevel::from_raw(report[242]),
                MeterLevel::from_raw(report[243]),
            ],
            preamps: std::array::from_fn(|index| MeterLevel::from_raw(report[116 + index])),
            inputs: std::array::from_fn(|index| MeterLevel::from_raw(report[208 + index])),
            monitor2: [
                MeterLevel::from_raw(report[206]),
                MeterLevel::from_raw(report[207]),
            ],
            headphones1: [
                MeterLevel::from_raw(report[200]),
                MeterLevel::from_raw(report[201]),
            ],
            headphones2: [
                MeterLevel::from_raw(report[202]),
                MeterLevel::from_raw(report[203]),
            ],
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

/// A cyclic payload retained for meter identification, without assigning units or taps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RawMeterFrame {
    pub family: u8,
    pub payload: [u8; 304],
}
impl RawMeterFrame {
    pub fn from_report(report: &Report) -> Option<Self> {
        if !matches!(report[0], 0x73 | 0x83)
            || report[1..4] != [0; 3]
            || report[4..8] != [0x40, 1, 0, 0]
        {
            return None;
        }
        Some(Self {
            family: report[0],
            payload: report[16..].try_into().ok()?,
        })
    }
    pub fn byte(&self, offset: usize) -> Option<u8> {
        offset
            .checked_sub(16)
            .and_then(|i| self.payload.get(i))
            .copied()
    }
}
/// Stable exploration IDs, independent of signal, installed FX and packet arrival order.
/// These are candidate bytes, not a claim that every field is a meter.
pub const UNMAPPED_METER_COUNT: usize = 452;
pub fn is_unknown_meter(number: usize) -> bool {
    (1..=UNMAPPED_METER_COUNT).contains(&number) && !matches!(number, 69 | 71 | 72)
}
pub fn unmapped_meter_address(number: usize) -> Option<(u8, usize)> {
    match number {
        1..=68 => Some((0x73, 123 + number)),
        69..=148 => Some((0x73, 171 + number)),
        149..=UNMAPPED_METER_COUNT => Some((0x83, number - 133)),
        _ => None,
    }
}

#[cfg(test)]
mod diagnostic_tests {
    use super::*;
    #[test]
    fn stable_ids_cover_every_unmapped_byte_once_without_reclassifying_known_meters() {
        let addresses: std::collections::BTreeSet<_> = (1..=UNMAPPED_METER_COUNT)
            .map(|n| unmapped_meter_address(n).unwrap())
            .collect();
        assert_eq!(addresses.len(), 452);
        assert_eq!((1..=452).filter(|&n| is_unknown_meter(n)).count(), 449);
        for n in [69, 71, 72] {
            assert!(!is_unknown_meter(n));
        }
        assert!(is_unknown_meter(70));
        let mut report = [0; 320];
        report[0] = 0x73;
        report[4..8].copy_from_slice(&[0x40, 1, 0, 0]);
        report[240] = 20;
        report[241] = 99;
        report[242] = 30;
        report[243] = 40;
        let known = MeterSnapshot::from_report(&report);
        assert_eq!(known.aura_input.raw(), 20);
        assert_eq!(known.aura_output.map(|m| m.raw()), [30, 40]);
        assert_eq!(unmapped_meter_address(1), Some((0x73, 124)));
        assert_eq!(unmapped_meter_address(3), Some((0x73, 126)));
        assert_eq!(unmapped_meter_address(68), Some((0x73, 191)));
        assert_eq!(unmapped_meter_address(69), Some((0x73, 240)));
        assert_eq!(unmapped_meter_address(148), Some((0x73, 319)));
        assert_eq!(unmapped_meter_address(149), Some((0x83, 16)));
        assert_eq!(unmapped_meter_address(452), Some((0x83, 319)));
        assert!(unmapped_meter_address(0).is_none());
        assert!(unmapped_meter_address(453).is_none());
        assert!(addresses.iter().all(|&(family, offset)| family == 0x83
            || (124..192).contains(&offset)
            || (240..320).contains(&offset)));
    }
    #[test]
    fn diagnostic_frames_retain_all_bytes_and_reject_other_or_malformed_reports() {
        let mut report = [0; 320];
        report[4..8].copy_from_slice(&[0x40, 1, 0, 0]);
        for (i, byte) in report[16..].iter_mut().enumerate() {
            *byte = (i % 256) as u8;
        }
        for family in [0x73, 0x83] {
            report[0] = family;
            let raw = RawMeterFrame::from_report(&report).unwrap();
            for (offset, &byte) in report.iter().enumerate().skip(16) {
                assert_eq!(raw.byte(offset), Some(byte));
            }
            assert_eq!(raw.family, family);
            assert_eq!(raw.byte(15), None);
            assert_eq!(raw.byte(320), None);
            assert_eq!(raw.byte(usize::MAX), None);
        }
        report[0] = 0x75;
        assert!(RawMeterFrame::from_report(&report).is_none());
        report[0] = 0x83;
        report[4] = 0;
        assert!(RawMeterFrame::from_report(&report).is_none());
        report[4] = 0x40;
        report[1] = 1;
        assert!(RawMeterFrame::from_report(&report).is_none());
    }
}

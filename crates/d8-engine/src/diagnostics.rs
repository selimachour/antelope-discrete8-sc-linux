//! Unassigned cyclic payload fields. Masks exclude established meanings.
use crate::RawMeterFrame;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnknownField {
    pub family: u8,
    pub number: usize,
    pub offset: usize,
    pub mask: u8,
}
fn original_unknown_mask(offset: usize) -> u8 {
    match offset {
        18 | 20 | 26 | 28..=40 => 0, // rate, oscillators, brightness, output levels/mutes, gains
        25 => 0xe2,                  // known: mode bit0, trim bits2..4
        41..=42 => 0xac,             // known: input bits0..1, phantom bit4, polarity bit6
        43..=48 => 0xae,             // input mode2 is not established on preamps3..8
        69 => 0xe8,                  // known Dim flags0,1,2,4
        16..=115 => 0xff,
        _ => 0,
    }
}
fn unknown_mask(offset: usize) -> u8 {
    match offset {
        67 => 0x07,
        112 => 0,
        _ => original_unknown_mask(offset),
    }
}
pub fn unknown_status_fields() -> impl Iterator<Item = UnknownField> {
    // Number against the original catalogue before excluding newly identified fields.
    (16..116)
        .filter(|&offset| original_unknown_mask(offset) != 0)
        .enumerate()
        .filter_map(|(index, offset)| {
            let mask = unknown_mask(offset);
            (mask != 0).then_some(UnknownField {
                family: 0x73,
                number: index + 1,
                offset,
                mask,
            })
        })
}
/// Preserve original 73 IDs; 83#1..304 address payload bytes16..319.
pub fn unknown_fields(family: u8) -> impl Iterator<Item = UnknownField> {
    unknown_status_fields()
        .filter(move |_| family == 0x73)
        .chain(
            (16..320)
                .filter(move |_| family == 0x83)
                .map(|offset| UnknownField {
                    family: 0x83,
                    number: offset - 15,
                    offset,
                    mask: 0xff,
                }),
        )
}
impl UnknownField {
    pub fn value(self, frame: &RawMeterFrame) -> Option<u8> {
        (frame.family == self.family)
            .then(|| frame.byte(self.offset).map(|v| v & self.mask))
            .flatten()
    }
    /// Alternative LE interpretations are allowed only across wholly unknown adjacent bytes.
    pub fn unsigned_le(self, frame: &RawMeterFrame, width: usize) -> Option<u32> {
        if frame.family != self.family || !matches!(width, 2 | 4) {
            return None;
        }
        let mut value = 0;
        for i in 0..width {
            if self.mask != 0xff || (self.family == 0x73 && unknown_mask(self.offset + i) != 0xff) {
                return None;
            }
            value |= u32::from(frame.byte(self.offset + i)?) << (i * 8);
        }
        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn afx_fields_cover_whole_payload_with_family_local_ids_and_bounded_numeric_views() {
        let fields = unknown_fields(0x83).collect::<Vec<_>>();
        assert_eq!(fields.len(), 304);
        for (i, field) in fields.iter().enumerate() {
            assert_eq!(
                (field.family, field.number, field.offset, field.mask),
                (0x83, i + 1, i + 16, 255)
            );
        }
        let frame = RawMeterFrame {
            family: 0x83,
            payload: [255; 304],
        };
        assert_eq!(fields[29].value(&frame), Some(255));
        assert_eq!(fields[0].unsigned_le(&frame, 4), Some(u32::MAX));
        assert_eq!(fields[303].unsigned_le(&frame, 2), None);
        assert_eq!(fields[302].unsigned_le(&frame, 2), Some(65535));
        assert_eq!(
            fields[0].value(&RawMeterFrame {
                family: 0x73,
                ..frame
            }),
            None
        );
        assert_eq!(unknown_fields(0x75).count(), 0);
    }
    #[test]
    fn catalog_excludes_known_values_and_limits_grouped_numbers_to_unknown_bytes() {
        let fields: Vec<_> = unknown_status_fields().collect();
        assert_eq!(fields.len(), 83);
        assert!(!fields.iter().any(|f| f.number == 81));
        let tb = fields.iter().find(|f| f.number == 36).unwrap();
        assert_eq!((tb.offset, tb.mask), (67, 7));
        let neighbor = fields.iter().find(|f| f.number == 37).unwrap();
        assert_eq!((neighbor.offset, neighbor.mask), (68, 255));
        assert_eq!(fields.last().unwrap().number, 84);
        for field in &fields {
            assert!((16..116).contains(&field.offset));
            assert_ne!(field.mask, 0);
        }
        for offset in [18, 20, 26, 28, 29, 30, 31, 32, 33, 40] {
            assert!(!fields.iter().any(|f| f.offset == offset));
        }
        let mut frame = RawMeterFrame {
            family: 0x73,
            payload: [0; 304],
        };
        frame.payload[25 - 16] = 0xff;
        let trim = fields.iter().find(|f| f.offset == 25).unwrap();
        assert_eq!(trim.value(&frame), Some(0xe2));
        assert_eq!(trim.unsigned_le(&frame, 2), None);
        frame.payload[21 - 16..25 - 16].copy_from_slice(&[1, 2, 3, 4]);
        let first = *fields.iter().find(|f| f.offset == 21).unwrap();
        assert_eq!(first.unsigned_le(&frame, 2), Some(0x0201));
        assert_eq!(first.unsigned_le(&frame, 4), Some(0x04030201));
        let neighbor = *fields.iter().find(|f| f.offset == 17).unwrap();
        assert_eq!(neighbor.unsigned_le(&frame, 2), None);
        frame.family = 0x83;
        assert_eq!(first.value(&frame), None);
    }
}

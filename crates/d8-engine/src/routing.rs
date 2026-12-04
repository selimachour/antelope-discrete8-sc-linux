use crate::{Error, MixerSlot, Result};
use std::{fmt, str::FromStr};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SourceGroup {
    Preamp,
    EmuMic,
    ComputerPlay,
    Adat,
    Spdif,
    Mute,
    Oscillator,
}

impl SourceGroup {
    pub const ALL: [Self; 7] = [
        Self::Preamp,
        Self::EmuMic,
        Self::ComputerPlay,
        Self::Adat,
        Self::Spdif,
        Self::Mute,
        Self::Oscillator,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Preamp => "PREAMP",
            Self::EmuMic => "EMU MIC",
            Self::ComputerPlay => "COMPUTER PLAY",
            Self::Adat => "ADAT IN",
            Self::Spdif => "SPDIF IN",
            Self::Mute => "MUTE",
            Self::Oscillator => "OSCILLATOR",
        }
    }
    pub fn slug(self) -> &'static str {
        match self {
            Self::Preamp => "preamp",
            Self::EmuMic => "emu-mic",
            Self::ComputerPlay => "computer-play",
            Self::Adat => "adat",
            Self::Spdif => "spdif",
            Self::Mute => "mute",
            Self::Oscillator => "oscillator",
        }
    }
    pub fn count(self) -> u8 {
        match self {
            Self::Preamp | Self::EmuMic => 8,
            Self::ComputerPlay => 24,
            Self::Adat => 16,
            Self::Spdif | Self::Oscillator => 2,
            Self::Mute => 1,
        }
    }
    pub fn code(self) -> u8 {
        match self {
            Self::Preamp => 0,
            Self::EmuMic => 0x0b,
            Self::ComputerPlay => 1,
            Self::Adat => 2,
            Self::Spdif => 3,
            Self::Mute => 9,
            Self::Oscillator => 0x0a,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MixerSource {
    group: SourceGroup,
    channel: u8,
}

impl MixerSource {
    pub fn new(group: SourceGroup, channel: u8) -> Result<Self> {
        if !(1..=group.count()).contains(&channel) {
            return Err(Error::InvalidValue(format!(
                "{} source must be 1..{}",
                group.label(),
                group.count()
            )));
        }
        Ok(Self { group, channel })
    }
    pub fn group(self) -> SourceGroup {
        self.group
    }
    pub fn channel(self) -> u8 {
        self.channel
    }
    pub fn label(self) -> String {
        if self.group == SourceGroup::Mute {
            "MUTE".into()
        } else {
            format!("{} {}", self.group.label(), self.channel)
        }
    }
    pub fn wire(self) -> [u8; 2] {
        [self.group.code(), self.channel - 1]
    }
    pub fn from_wire(pair: [u8; 2]) -> Result<Self> {
        let group = SourceGroup::ALL
            .into_iter()
            .find(|g| g.code() == pair[0])
            .ok_or_else(|| {
                Error::InvalidValue(format!("unknown mixer source group {:02x}", pair[0]))
            })?;
        let channel = pair[1]
            .checked_add(1)
            .ok_or_else(|| Error::InvalidValue("source index out of range".into()))?;
        Self::new(group, channel)
    }
}

impl fmt::Display for MixerSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.group == SourceGroup::Mute {
            f.write_str("mute")
        } else {
            write!(f, "{}:{}", self.group.slug(), self.channel)
        }
    }
}

impl FromStr for MixerSource {
    type Err = Error;
    fn from_str(value: &str) -> Result<Self> {
        let value = value.trim().to_ascii_lowercase();
        if value == "mute" {
            return Self::new(SourceGroup::Mute, 1);
        }
        let (name, number) = value.split_once(':').ok_or_else(|| {
            Error::InvalidValue("source must be GROUP:NUMBER (for example preamp:1) or mute".into())
        })?;
        let group = SourceGroup::ALL
            .into_iter()
            .find(|g| g.slug() == name)
            .ok_or_else(|| Error::InvalidValue(format!("unknown source group {name}")))?;
        if group == SourceGroup::Mute {
            return Err(Error::InvalidValue(
                "use mute without a channel number".into(),
            ));
        }
        let channel = number
            .parse()
            .map_err(|_| Error::InvalidValue("source channel must be a whole number".into()))?;
        Self::new(group, channel)
    }
}

/// One captured internal routing table, including opaque entries we must preserve.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RoutingTable {
    bank: u8,
    entries: [[u8; 2]; 32],
}

impl RoutingTable {
    pub fn new(bank: u8, entries: [[u8; 2]; 32]) -> Result<Self> {
        if bank != 4 && bank != 6 && !(0x08..=0x0c).contains(&bank) {
            return Err(Error::InvalidValue(
                "routing bank must be 04, 06 or 08..0c".into(),
            ));
        }
        Ok(Self { bank, entries })
    }
    pub fn reamp_source(&self, channel: u8) -> Result<MixerSource> {
        if self.bank != 4 || !(1..=2).contains(&channel) {
            return Err(Error::InvalidValue(
                "Reamp feed must be 1..2 in bank 04".into(),
            ));
        }
        MixerSource::from_wire(self.entries[usize::from(channel - 1)])
    }
    pub fn set_reamp_source(&mut self, channel: u8, source: MixerSource) -> Result<()> {
        if self.bank != 4 || !(1..=2).contains(&channel) {
            return Err(Error::InvalidValue(
                "Reamp feed must be 1..2 in bank 04".into(),
            ));
        }
        self.entries[usize::from(channel - 1)] = source.wire();
        Ok(())
    }
    pub fn adat_source(&self, channel: u8) -> Result<MixerSource> {
        if self.bank != 6 || !(1..=16).contains(&channel) {
            return Err(Error::InvalidValue(
                "ADAT output must be 1..16 in bank 06".into(),
            ));
        }
        MixerSource::from_wire(self.entries[usize::from(channel - 1)])
    }
    pub fn set_adat_source(&mut self, channel: u8, source: MixerSource) -> Result<()> {
        if self.bank != 6 || !(1..=16).contains(&channel) {
            return Err(Error::InvalidValue(
                "ADAT output must be 1..16 in bank 06".into(),
            ));
        }
        self.entries[usize::from(channel - 1)] = source.wire();
        Ok(())
    }
    pub fn bank(self) -> u8 {
        self.bank
    }
    pub fn entries(&self) -> &[[u8; 2]; 32] {
        &self.entries
    }
    pub fn from_report(report: &crate::Report) -> Result<Self> {
        if report[0] != 0x70
            || report[4] != 0x53
            || report[16..18] != [0xd3, 0x41]
            || report[1..4]
                .iter()
                .chain(&report[5..16])
                .chain(&report[83..])
                .any(|b| *b != 0)
        {
            return Err(Error::InvalidValue(
                "not a captured routing-table report".into(),
            ));
        }
        let mut entries = [[0; 2]; 32];
        for (index, entry) in entries.iter_mut().enumerate() {
            entry.copy_from_slice(&report[19 + index * 2..21 + index * 2]);
        }
        Self::new(report[18], entries)
    }
}

/// One shared source model backed by all five observed internal tables.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RoutingLayout {
    tables: [RoutingTable; 5],
}

impl RoutingLayout {
    pub fn new(mut tables: [RoutingTable; 5]) -> Result<Self> {
        tables.sort_by_key(|table| table.bank);
        if tables
            .iter()
            .enumerate()
            .any(|(i, table)| table.bank != 8 + i as u8)
        {
            return Err(Error::InvalidValue(
                "layout needs exactly one table for each bank 08..0c".into(),
            ));
        }
        Ok(Self { tables })
    }
    pub fn tables(&self) -> &[RoutingTable; 5] {
        &self.tables
    }
    pub fn replace(&mut self, table: RoutingTable) {
        self.tables[usize::from(table.bank - 8)] = table;
    }

    // In the combined capture CH1/2 retain downstream 04:00/04:01 entries
    // while table 08 changes; CH32 changes directly in tables 09..0c.
    // Resolve the observed indirection rather than guessing a channel boundary.
    fn upstream(&self, slot: MixerSlot) -> Result<Option<usize>> {
        let i = usize::from(slot.number() - 1);
        let pairs: Vec<_> = self.tables[1..]
            .iter()
            .map(|table| table.entries[i])
            .collect();
        if pairs.iter().any(|pair| pair[0] == 4) {
            if pairs.iter().all(|pair| *pair == pairs[0]) && pairs[0][0] == 4 && pairs[0][1] < 32 {
                Ok(Some(usize::from(pairs[0][1])))
            } else {
                Err(Error::InvalidValue(format!(
                    "inconsistent or unsupported internal source path for slot {}",
                    slot.number()
                )))
            }
        } else {
            Ok(None)
        }
    }
    pub fn get(&self, slot: MixerSlot) -> Result<MixerSource> {
        let i = usize::from(slot.number() - 1);
        let pair = if let Some(upstream) = self.upstream(slot)? {
            self.tables[0].entries[upstream]
        } else {
            let pair = self.tables[1].entries[i];
            if self.tables[2..]
                .iter()
                .any(|table| table.entries[i] != pair)
            {
                return Err(Error::InvalidValue(format!(
                    "routing tables disagree for slot {}",
                    slot.number()
                )));
            }
            pair
        };
        MixerSource::from_wire(pair)
    }
    /// Change a logical source and return just the affected complete table(s).
    pub fn set(&mut self, slot: MixerSlot, source: MixerSource) -> Result<Vec<RoutingTable>> {
        if let Some(upstream) = self.upstream(slot)? {
            self.tables[0].entries[upstream] = source.wire();
            Ok(vec![self.tables[0]])
        } else {
            let i = usize::from(slot.number() - 1);
            for table in &mut self.tables[1..] {
                table.entries[i] = source.wire();
            }
            Ok(self.tables[1..].to_vec())
        }
    }
    pub fn load(path: &std::path::Path) -> Result<Self> {
        std::fs::read_to_string(path)?.parse()
    }
    /// Retain acknowledged table writes atomically; this is still not readback.
    pub fn save(&self, path: &std::path::Path) -> Result<()> {
        use std::{
            fs,
            io::Write,
            sync::atomic::{AtomicU64, Ordering},
        };
        static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
        let name = path
            .file_name()
            .ok_or_else(|| Error::InvalidValue("routing layout needs a filename".into()))?;
        let temporary = path.with_file_name(format!(
            ".{}.{}.{}.tmp",
            name.to_string_lossy(),
            std::process::id(),
            NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
        ));
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        let result = (|| -> Result<()> {
            file.write_all(self.to_string().as_bytes())?;
            file.sync_all()?;
            fs::rename(&temporary, path)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        result
    }
}

impl FromStr for RoutingLayout {
    type Err = Error;
    fn from_str(text: &str) -> Result<Self> {
        let mut tables = Vec::new();
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let (bank, hex) = line.split_once(':').ok_or_else(|| {
                Error::InvalidValue("layout lines must be BANK: HEX_TABLE".into())
            })?;
            let bank = u8::from_str_radix(bank.trim(), 16)
                .map_err(|_| Error::InvalidValue("invalid routing bank".into()))?;
            let hex = hex.trim();
            if !hex.is_ascii() || hex.len() != 128 {
                return Err(Error::InvalidValue(
                    "each routing table must contain exactly 64 hex-encoded bytes".into(),
                ));
            }
            let mut entries = [[0; 2]; 32];
            for (i, entry) in entries.iter_mut().enumerate() {
                for (j, byte) in entry.iter_mut().enumerate() {
                    let start = i * 4 + j * 2;
                    *byte = u8::from_str_radix(&hex[start..start + 2], 16)
                        .map_err(|_| Error::InvalidValue("invalid hex in routing layout".into()))?;
                }
            }
            tables.push(RoutingTable::new(bank, entries)?);
        }
        let tables = tables.try_into().map_err(|_| {
            Error::InvalidValue("layout requires five complete tables (08..0c)".into())
        })?;
        Self::new(tables)
    }
}

impl fmt::Display for RoutingLayout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "# Shared mixer routing; saved layout, not device readback."
        )?;
        for table in self.tables {
            write!(f, "{:02x}: ", table.bank)?;
            for pair in table.entries {
                write!(f, "{:02x}{:02x}", pair[0], pair[1])?;
            }
            writeln!(f)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> RoutingLayout {
        include_str!("../../../routing-captured.d8routes")
            .parse()
            .unwrap()
    }

    #[test]
    fn all_source_groups_validate_and_round_trip() {
        let mut count = 0;
        for group in SourceGroup::ALL {
            assert!(MixerSource::new(group, 0).is_err());
            assert!(MixerSource::new(group, group.count() + 1).is_err());
            for channel in 1..=group.count() {
                let source = MixerSource::new(group, channel).unwrap();
                assert_eq!(source.to_string().parse::<MixerSource>().unwrap(), source);
                assert_eq!(MixerSource::from_wire(source.wire()).unwrap(), source);
                count += 1;
            }
        }
        assert_eq!(count, 61);
        for invalid in [
            "preamp:0",
            "preamp:9",
            "computer-play:25",
            "adat:17",
            "spdif:3",
            "oscillator:3",
            "mute:1",
            "preamp:1.5",
            "unknown:1",
        ] {
            assert!(invalid.parse::<MixerSource>().is_err(), "{invalid}");
        }
    }

    #[test]
    fn shared_routing_preserves_other_channels_and_allows_duplicates() {
        let mut layout = layout();
        let before = layout;
        let slot1 = MixerSlot::new(1).unwrap();
        let slot32 = MixerSlot::new(32).unwrap();
        let source: MixerSource = "computer-play:24".parse().unwrap();
        let first = layout.set(slot1, source).unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].bank(), 8);
        assert_eq!(layout.tables[1..], before.tables[1..]);
        let last = layout.set(slot32, source).unwrap();
        assert_eq!(
            last.iter().map(|t| t.bank()).collect::<Vec<_>>(),
            vec![9, 10, 11, 12]
        );
        assert_eq!(layout.get(slot1).unwrap(), source);
        assert_eq!(layout.get(slot32).unwrap(), source);
        for n in 2..32 {
            let slot = MixerSlot::new(n).unwrap();
            assert_eq!(layout.get(slot).unwrap(), before.get(slot).unwrap());
        }
        for i in 1..5 {
            assert_eq!(
                layout.tables[i].entries[..31],
                before.tables[i].entries[..31]
            );
        }
        assert_eq!(layout.tables[0].entries[1..], before.tables[0].entries[1..]);
    }

    #[test]
    fn invalid_or_inconsistent_reference_paths_fail_without_mutation() {
        let mut layout = layout();
        layout.tables[2].entries[0] = [0, 1];
        let before = layout;
        assert!(
            layout
                .set(MixerSlot::new(1).unwrap(), "preamp:8".parse().unwrap())
                .is_err()
        );
        assert_eq!(layout, before);
        layout.tables[2].entries[0] = [4, 255];
        assert!(layout.get(MixerSlot::new(1).unwrap()).is_err());
    }

    #[test]
    fn layouts_keep_opaque_entries_and_require_all_five_unique_tables() {
        let original = layout();
        assert_eq!(
            original.to_string().parse::<RoutingLayout>().unwrap(),
            original
        );
        assert_eq!(original.tables[1].entries[0], [4, 0]);
        let mut duplicate = original.tables;
        duplicate[4] = duplicate[3];
        assert!(RoutingLayout::new(duplicate).is_err());
        assert!("08: 0000".parse::<RoutingLayout>().is_err());
        assert!(
            original
                .to_string()
                .lines()
                .take(5)
                .collect::<Vec<_>>()
                .join("\n")
                .parse::<RoutingLayout>()
                .is_err()
        );
    }

    #[test]
    fn routing_layout_is_saved_atomically_and_loads_after_an_edit() {
        let path =
            std::env::temp_dir().join(format!("d8-routing-layout-{}.d8routes", std::process::id()));
        let mut layout = layout();
        layout.save(&path).unwrap();
        layout
            .set(MixerSlot::new(32).unwrap(), "oscillator:2".parse().unwrap())
            .unwrap();
        layout.save(&path).unwrap();
        assert_eq!(RoutingLayout::load(&path).unwrap(), layout);
        std::fs::remove_file(path).unwrap();
    }
}

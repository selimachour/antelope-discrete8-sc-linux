use crate::{Error, Mix, MixerSlot, MixerState, Result, RoutingTable};
use crate::{Output, OutputLevel, OutputSetting, PreampPair, Query, SampleRate};
use std::{fmt, str::FromStr};

pub const REPORT_LEN: usize = 320;
pub type Report = [u8; REPORT_LEN];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Channel(u8);

impl Channel {
    pub fn new(number: u8) -> Result<Self> {
        if (1..=8).contains(&number) {
            Ok(Self(number))
        } else {
            Err(Error::InvalidValue(
                "channel must be between 1 and 8".into(),
            ))
        }
    }

    pub fn number(self) -> u8 {
        self.0
    }

    pub fn all() -> impl Iterator<Item = Self> {
        (1..=8).map(Self)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Gain(i8);

impl Gain {
    pub const MIN: i16 = -12;
    pub const MAX: i16 = 65;

    pub fn new(db: i16) -> Result<Self> {
        if (Self::MIN..=Self::MAX).contains(&db) {
            Ok(Self(db as i8))
        } else {
            Err(Error::InvalidValue(
                "gain must be a whole number from -12 to +65 dB".into(),
            ))
        }
    }

    pub fn db(self) -> i8 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InputType {
    Mic,
    Line,
    Instrument,
}

impl InputType {
    fn byte(self) -> u8 {
        match self {
            Self::Mic => 0,
            Self::Line => 1,
            Self::Instrument => 2,
        }
    }
}

impl fmt::Display for InputType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Mic => "mic",
            Self::Line => "line",
            Self::Instrument => "inst",
        })
    }
}

impl FromStr for InputType {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self> {
        match value.to_ascii_lowercase().as_str() {
            "mic" => Ok(Self::Mic),
            "line" => Ok(Self::Line),
            "inst" | "instrument" | "hi-z" | "hiz" | "di" => Ok(Self::Instrument),
            _ => Err(Error::InvalidValue(
                "input must be mic, line or inst".into(),
            )),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Setting {
    Gain(Gain),
    Input(InputType),
    Phantom(bool),
    Phase(bool),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Command {
    kind: CommandKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CommandKind {
    AuraConfig(crate::AuraConfig),
    AuraReturn {
        index: u8,
        state: crate::AuraReturn,
    },
    AuraSend {
        slot: MixerSlot,
        state: crate::AuraSend,
    },
    Device(crate::DeviceSetting),
    SampleRate(SampleRate),
    PreampLink {
        pair: PreampPair,
        enabled: bool,
    },
    Query(Query),
    Preamp {
        channel: Channel,
        setting: Setting,
    },
    Mixer {
        mix: Mix,
        slot: MixerSlot,
        state: MixerState,
    },
    Routing {
        table: RoutingTable,
    },
    Output {
        output: Output,
        setting: OutputSetting,
    },
}

/// Commands sharing a key replace one another in a pending-write queue.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CommandKey {
    AuraConfig,
    AuraReturn(u8),
    AuraSend(MixerSlot),
    Device(usize),
    SampleRate,
    PreampLink(PreampPair),
    Phase(Channel),
    Query(Query),
    Gain(Channel),
    Input(Channel),
    Phantom(Channel),
    OutputLevel(Output),
    OutputMute(Output),
    OutputDim(Output),
    Mixer { mix: Mix, slot: MixerSlot },
    Routing { bank: u8 },
}

impl Command {
    pub fn aura_config(state: crate::AuraConfig) -> Self {
        Self {
            kind: CommandKind::AuraConfig(state),
        }
    }
    pub fn aura_return(index: u8, state: crate::AuraReturn) -> Result<Self> {
        if index > 3 {
            return Err(Error::InvalidValue(
                "AuraVerb return index must be 0..3".into(),
            ));
        }
        Ok(Self {
            kind: CommandKind::AuraReturn { index, state },
        })
    }

    pub fn aura_send(slot: MixerSlot, state: crate::AuraSend) -> Self {
        Self {
            kind: CommandKind::AuraSend { slot, state },
        }
    }
    pub fn device(setting: crate::DeviceSetting) -> Result<Self> {
        setting.validate()?;
        Ok(Self {
            kind: CommandKind::Device(setting),
        })
    }
    pub fn sample_rate(rate: SampleRate) -> Self {
        Self {
            kind: CommandKind::SampleRate(rate),
        }
    }
    pub fn preamp_link(pair: PreampPair, enabled: bool) -> Self {
        Self {
            kind: CommandKind::PreampLink { pair, enabled },
        }
    }
    pub fn phase(channel: Channel, enabled: bool) -> Self {
        Self {
            kind: CommandKind::Preamp {
                channel,
                setting: Setting::Phase(enabled),
            },
        }
    }

    pub fn output_level(output: Output, level: OutputLevel) -> Self {
        Self {
            kind: CommandKind::Output {
                output,
                setting: OutputSetting::Level(level),
            },
        }
    }
    pub fn output_mute(output: Output, enabled: bool) -> Self {
        Self {
            kind: CommandKind::Output {
                output,
                setting: OutputSetting::Mute(enabled),
            },
        }
    }
    pub fn output_dim(output: Output, enabled: bool) -> Self {
        Self {
            kind: CommandKind::Output {
                output,
                setting: OutputSetting::Dim(enabled),
            },
        }
    }
    pub fn query(query: Query) -> Self {
        Self {
            kind: CommandKind::Query(query),
        }
    }
    pub fn gain(channel: Channel, gain: Gain) -> Self {
        Self {
            kind: CommandKind::Preamp {
                channel,
                setting: Setting::Gain(gain),
            },
        }
    }

    pub fn input(channel: Channel, input: InputType) -> Result<Self> {
        // Instrument mode has only been captured on inputs 1 and 2.
        if input == InputType::Instrument && channel.number() > 2 {
            return Err(Error::InvalidValue(
                "instrument mode is only supported on channels 1 and 2 in this version".into(),
            ));
        }
        Ok(Self {
            kind: CommandKind::Preamp {
                channel,
                setting: Setting::Input(input),
            },
        })
    }

    pub fn phantom(channel: Channel, enabled: bool) -> Self {
        Self {
            kind: CommandKind::Preamp {
                channel,
                setting: Setting::Phantom(enabled),
            },
        }
    }

    pub fn mixer(mix: Mix, slot: MixerSlot, state: MixerState) -> Self {
        Self {
            kind: CommandKind::Mixer { mix, slot, state },
        }
    }

    pub fn kind(self) -> CommandKind {
        self.kind
    }

    pub fn routing(table: RoutingTable) -> Self {
        Self {
            kind: CommandKind::Routing { table },
        }
    }

    pub fn key(self) -> CommandKey {
        match self.kind {
            CommandKind::AuraConfig(_) => CommandKey::AuraConfig,
            CommandKind::AuraReturn { index, .. } => CommandKey::AuraReturn(index),
            CommandKind::AuraSend { slot, .. } => CommandKey::AuraSend(slot),
            CommandKind::Device(setting) => CommandKey::Device(setting.index()),
            CommandKind::SampleRate(_) => CommandKey::SampleRate,
            CommandKind::PreampLink { pair, .. } => CommandKey::PreampLink(pair),
            CommandKind::Preamp {
                channel,
                setting: Setting::Phase(_),
            } => CommandKey::Phase(channel),
            CommandKind::Output { output, setting } => match setting {
                OutputSetting::Level(_) => CommandKey::OutputLevel(output),
                OutputSetting::Mute(_) => CommandKey::OutputMute(output),
                OutputSetting::Dim(_) => CommandKey::OutputDim(output),
            },
            CommandKind::Query(query) => CommandKey::Query(query),
            CommandKind::Preamp {
                channel,
                setting: Setting::Gain(_),
            } => CommandKey::Gain(channel),
            CommandKind::Preamp {
                channel,
                setting: Setting::Input(_),
            } => CommandKey::Input(channel),
            CommandKind::Preamp {
                channel,
                setting: Setting::Phantom(_),
            } => CommandKey::Phantom(channel),
            CommandKind::Mixer { mix, slot, .. } => CommandKey::Mixer { mix, slot },
            CommandKind::Routing { table } => CommandKey::Routing { bank: table.bank() },
        }
    }

    pub fn report(self) -> Report {
        let mut report = [0; REPORT_LEN];
        report[0] = 0x70;
        match self.kind {
            CommandKind::AuraConfig(state) => {
                report[4] = 29;
                report[16..18].copy_from_slice(&[0xda, 11]);
                report[18..29].copy_from_slice(&state.bytes());
            }
            CommandKind::AuraReturn { index, state } => {
                report[4] = 19;
                report[16..19].copy_from_slice(&[0x68, index, state.raw()]);
            }
            CommandKind::AuraSend { slot, state } => {
                report[4] = 0x16;
                report[16..22].copy_from_slice(&[
                    0xe9,
                    4,
                    0,
                    slot.number(),
                    (-state.level_db()) as u8,
                    state.companion(),
                ]);
            }
            CommandKind::Device(setting) => setting.encode(&mut report),
            CommandKind::SampleRate(rate) => {
                report[4] = 0x12;
                report[16] = 3;
                report[17] = rate.code();
            }
            CommandKind::PreampLink { pair, enabled } => {
                report[4] = 0x14;
                report[16] = 0xa2;
                report[18] = pair.index() as u8;
                report[19] = u8::from(enabled);
            }
            CommandKind::Output { output, setting } => {
                report[4] = 0x13;
                (report[16], report[17], report[18]) = match setting {
                    OutputSetting::Level(level) => (0x47, output.level_id(), (-level.db()) as u8),
                    OutputSetting::Mute(enabled) => (0x48, output.level_id(), u8::from(enabled)),
                    OutputSetting::Dim(enabled) => (0x66, output.dim_id(), u8::from(enabled)),
                };
            }
            CommandKind::Query(query) => {
                report[0] = 0x74;
                report[4] = 0x10;
                report[8] = query.selector();
                report[12] = query.argument();
            }
            CommandKind::Preamp { channel, setting } => {
                report[4] = 0x13;
                report[17] = channel.number() - 1;
                (report[16], report[18]) = match setting {
                    Setting::Gain(gain) => (0x50, gain.db() as u8),
                    Setting::Input(input) => (0x4f, input.byte()),
                    Setting::Phantom(enabled) => (0x51, u8::from(enabled)),
                    Setting::Phase(enabled) => (0x52, u8::from(enabled)),
                };
            }
            CommandKind::Mixer { mix, slot, state } => {
                report[4] = 0x16;
                let prefix = [0xd4, 0x04, mix.id()];
                report[16..19].copy_from_slice(&prefix);
                report[19] = slot.number();
                report[20] = (-state.volume_db()) as u8;
                report[21] = (state.pan() + 32) as u8
                    | (u8::from(state.mute()) << 6)
                    | (u8::from(state.solo()) << 7);
            }
            CommandKind::Routing { table } => {
                report[4] = 0x53;
                report[16..19].copy_from_slice(&[0xd3, 0x41, table.bank()]);
                for (index, pair) in table.entries().iter().enumerate() {
                    report[19 + index * 2..21 + index * 2].copy_from_slice(pair);
                }
            }
        }
        report
    }
}

impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            CommandKind::AuraConfig(state) => {
                write!(f, "AuraVerb configuration {:?}", state.bytes())
            }
            CommandKind::AuraReturn { index, state } => write!(
                f,
                "AuraVerb return {}: {} dB, mute {}",
                index,
                state.level_db(),
                state.muted()
            ),
            CommandKind::AuraSend { slot, state } => write!(
                f,
                "AuraVerb send {}: level {} dB, preserved companion 0x{:02x}",
                slot.number(),
                state.level_db(),
                state.companion()
            ),
            CommandKind::Device(setting) => write!(f, "{setting:?}"),
            CommandKind::SampleRate(rate) => write!(f, "sample rate {} Hz", rate.hz()),
            CommandKind::PreampLink { pair, enabled } => write!(
                f,
                "preamp {}–{} link {}",
                pair.first().number(),
                pair.second().number(),
                if enabled { "on" } else { "off" }
            ),
            CommandKind::Output { output, setting } => {
                write!(f, "{}: ", output.name())?;
                match setting {
                    OutputSetting::Level(level) => write!(f, "output level {} dB", level.db()),
                    OutputSetting::Mute(enabled) => write!(f, "output mute {enabled}"),
                    OutputSetting::Dim(enabled) => write!(f, "output Dim {enabled}"),
                }
            }
            CommandKind::Query(query) => write!(f, "{query}"),
            CommandKind::Preamp { channel, setting } => {
                write!(f, "channel {}: ", channel.number())?;
                match setting {
                    Setting::Phase(enabled) => {
                        write!(f, "phase {}°", if enabled { 180 } else { 0 })
                    }
                    Setting::Gain(gain) => write!(f, "gain {:+} dB", gain.db()),
                    Setting::Input(input) => write!(f, "input {input}"),
                    Setting::Phantom(enabled) => {
                        write!(f, "48V {}", if enabled { "on" } else { "off" })
                    }
                }
            }
            CommandKind::Mixer { mix, slot, state } => write!(
                f,
                "{mix}, slot {}: volume {} dB, pan {:+}, mute {}, solo {}",
                slot.number(),
                state.volume_db(),
                state.pan(),
                state.mute(),
                state.solo()
            ),
            CommandKind::Routing { table } => write!(
                f,
                "{} source routing (table {:02x})",
                if table.bank() == 4 {
                    "Reamp"
                } else if table.bank() == 6 {
                    "ADAT output"
                } else {
                    "shared mixer"
                },
                table.bank()
            ),
        }
    }
}

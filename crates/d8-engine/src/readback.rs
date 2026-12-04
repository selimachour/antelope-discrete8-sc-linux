use crate::{
    Command, Error, Gain, InputType, Mix, MixerState, Report, Result, RoutingLayout, RoutingTable,
};
use crate::{Output, OutputState, SampleRate};
use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Query {
    selector: u8,
    argument: u8,
}
impl Query {
    pub const AURA_CONFIG: Self = Self {
        selector: 10,
        argument: 0,
    };
    pub const AURA_RETURNS: Self = Self {
        selector: 23,
        argument: 0,
    };
    pub const AURA_SENDS: Self = Self {
        selector: 0x18,
        argument: 0,
    };
    pub const MONITOR1: Self = Self {
        selector: 4,
        argument: 0,
    };
    pub const fn mixer(mix: Mix) -> Self {
        Self {
            selector: 4,
            argument: mix.id(),
        }
    }
    pub fn routing(bank: u8) -> Result<Self> {
        if bank != 4 && bank != 6 && !(8..=12).contains(&bank) {
            return Err(Error::InvalidValue(
                "readback routing bank must be 04, 06 or 08..0c".into(),
            ));
        }
        Ok(Self {
            selector: 3,
            argument: bank,
        })
    }
    pub fn selector(self) -> u8 {
        self.selector
    }
    pub fn argument(self) -> u8 {
        self.argument
    }
    pub fn startup() -> [Self; 14] {
        [
            Self::MONITOR1,
            Self::mixer(Mix::Monitor2),
            Self::mixer(Mix::Headphones1),
            Self::mixer(Mix::Headphones2),
            Self {
                selector: 3,
                argument: 8,
            },
            Self {
                selector: 3,
                argument: 9,
            },
            Self {
                selector: 3,
                argument: 10,
            },
            Self {
                selector: 3,
                argument: 11,
            },
            Self {
                selector: 3,
                argument: 12,
            },
            Self {
                selector: 3,
                argument: 6,
            },
            Self {
                selector: 3,
                argument: 4,
            },
            Self::AURA_SENDS,
            Self::AURA_CONFIG,
            Self::AURA_RETURNS,
        ]
    }
}
impl fmt::Display for Query {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if *self == Self::AURA_CONFIG {
            f.write_str("read AuraVerb configuration")
        } else if *self == Self::AURA_RETURNS {
            f.write_str("read AuraVerb returns")
        } else if *self == Self::AURA_SENDS {
            f.write_str("read AuraVerb sends")
        } else if self.selector == 4 {
            write!(
                f,
                "read {}",
                Mix::from_id(self.argument).map_err(|_| fmt::Error)?
            )
        } else {
            write!(
                f,
                "read {} routing bank {:02x}",
                if self.argument == 4 {
                    "Reamp"
                } else if self.argument == 6 {
                    "ADAT output"
                } else {
                    "shared"
                },
                self.argument
            )
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PreampState {
    pub gain: Option<Gain>,
    pub input: Option<InputType>,
    pub raw_gain: i8,
    pub raw_input: u8,
}
impl PreampState {
    /// Incoming state flag derived from the physical CH1 48V capture.
    pub const PHANTOM_POWER_MASK: u8 = 0x10;
    pub fn phase_inverted(self) -> bool {
        self.raw_input & 0x40 != 0
    }
    pub fn phantom_power(self) -> bool {
        self.raw_input & Self::PHANTOM_POWER_MASK != 0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeviceSnapshot {
    pub aura_config: crate::AuraConfig,
    pub aura_returns: [crate::AuraReturn; 4],
    pub aura_sends: [crate::AuraSend; 32],
    pub settings: crate::DeviceSettings,
    pub sample_rate: Option<SampleRate>,
    pub meters: crate::MeterSnapshot,
    pub preamps: [PreampState; 8],
    pub outputs: [OutputState; 4],
    pub mixes: [[MixerState; 32]; 4],
    pub routing: RoutingLayout,
    pub adat_routing: RoutingTable,
    pub reamp_routing: RoutingTable,
}

#[derive(Debug, PartialEq)]
pub enum Incoming {
    AuraConfig(crate::AuraConfig),
    AuraReturns([crate::AuraReturn; 4]),
    AuraSends([crate::AuraSend; 32]),
    Status {
        settings: crate::DeviceSettings,
        sample_rate: Option<SampleRate>,
        preamps: [PreampState; 8],
        outputs: [OutputState; 4],
        meters: crate::MeterSnapshot,
    },
    Mixer {
        mix: Mix,
        states: [MixerState; 32],
    },
    Routing(RoutingTable),
    Other,
}
impl Incoming {
    pub fn answers(&self, query: Query) -> bool {
        match self {
            Self::AuraConfig(_) => query == Query::AURA_CONFIG,
            Self::AuraReturns(_) => query == Query::AURA_RETURNS,
            Self::AuraSends(_) => query == Query::AURA_SENDS,
            Self::Mixer { mix, .. } => query == Query::mixer(*mix),
            Self::Routing(table) => query.selector == 3 && query.argument == table.bank(),
            _ => false,
        }
    }
}

pub fn decode_report(report: &Report) -> Result<Incoming> {
    if !matches!(report[0], 0x73 | 0x75) {
        return Ok(Incoming::Other);
    }
    if report[1..4] != [0; 3] || report[4..8] != [0x40, 1, 0, 0] {
        return Err(Error::Device("malformed incoming HID report header".into()));
    }
    if report[0] == 0x73 {
        return Ok(Incoming::Status {
            settings: crate::DeviceSettings::from_report(report),
            sample_rate: SampleRate::from_code(report[18]),
            meters: crate::MeterSnapshot::from_report(report),
            preamps: std::array::from_fn(|index| {
                let raw_gain = report[33 + index] as i8;
                let raw_input = report[41 + index];
                // Clear only the established 48V flag. Preserve every other unknown bit.
                let input = match raw_input & !(PreampState::PHANTOM_POWER_MASK | 0x40) {
                    0 => Some(InputType::Mic),
                    1 => Some(InputType::Line),
                    2 if index < 2 => Some(InputType::Instrument),
                    _ => None,
                };
                PreampState {
                    gain: Gain::new(i16::from(raw_gain)).ok(),
                    input,
                    raw_gain,
                    raw_input,
                }
            }),
            outputs: Output::ALL.map(|output| {
                OutputState::from_raw(output, report[output.status_offset()], report[69])
            }),
        });
    }
    let selector = u32::from_le_bytes(report[8..12].try_into().expect("four bytes"));
    let argument = u32::from_le_bytes(report[12..16].try_into().expect("four bytes"));
    match (selector, argument) {
        (10, 0) => Ok(Incoming::AuraConfig(crate::AuraConfig::from_bytes(
            report[16..27].try_into().unwrap(),
        )?)),
        (23, 0) => Ok(Incoming::AuraReturns([
            crate::AuraReturn::from_raw(report[16])?,
            crate::AuraReturn::from_raw(report[17])?,
            crate::AuraReturn::from_raw(report[18])?,
            crate::AuraReturn::from_raw(report[19])?,
        ])),
        (0x18, 0) => {
            let mut states = [crate::AuraSend::new(-96, 32)?; 32];
            for (index, state) in states.iter_mut().enumerate() {
                *state = crate::AuraSend::new(
                    -i16::from(report[18 + 2 * index]),
                    report[19 + 2 * index],
                )?;
            }
            Ok(Incoming::AuraSends(states))
        }
        (4, 0..=3) => {
            let mut states = [MixerState::new(-90, 0)?; 32];
            for (index, state) in states.iter_mut().enumerate() {
                let offset = 18 + 2 * index;
                let packed = report[offset + 1];
                *state = MixerState::new(-i16::from(report[offset]), i16::from(packed & 63) - 32)?
                    .with_mute(packed & 64 != 0)
                    .with_solo(packed & 128 != 0);
            }
            Ok(Incoming::Mixer {
                mix: Mix::from_id(argument as u8)?,
                states,
            })
        }
        (3, 4 | 6 | 8..=12) => {
            if report[16] != argument as u8 {
                return Err(Error::Device(
                    "routing reply bank does not match its argument".into(),
                ));
            }
            let entries =
                std::array::from_fn(|index| [report[17 + 2 * index], report[18 + 2 * index]]);
            Ok(Incoming::Routing(RoutingTable::new(
                argument as u8,
                entries,
            )?))
        }
        _ => Ok(Incoming::Other),
    }
}

/// No partial snapshot can be converted into ready device state.
#[derive(Default)]
pub(crate) struct Collector {
    aura_config: Option<crate::AuraConfig>,
    aura_returns: Option<[crate::AuraReturn; 4]>,
    aura_sends: Option<[crate::AuraSend; 32]>,
    settings: Option<crate::DeviceSettings>,
    preamps: Option<[PreampState; 8]>,
    sample_rate: Option<SampleRate>,
    outputs: Option<[OutputState; 4]>,
    meters: Option<crate::MeterSnapshot>,
    mixes: [Option<[MixerState; 32]>; 4],
    routing: [Option<RoutingTable>; 5],
    adat_routing: Option<RoutingTable>,
    reamp_routing: Option<RoutingTable>,
}
impl Collector {
    pub fn accept(&mut self, incoming: Incoming) {
        match incoming {
            Incoming::AuraConfig(state) => self.aura_config = Some(state),
            Incoming::AuraReturns(states) => self.aura_returns = Some(states),
            Incoming::AuraSends(states) => self.aura_sends = Some(states),
            Incoming::Status {
                settings,
                sample_rate,
                preamps,
                outputs,
                meters,
            } => {
                self.settings = Some(settings);
                self.sample_rate = sample_rate;
                self.meters = Some(meters);
                self.preamps = Some(preamps);
                self.outputs = Some(outputs);
            }
            Incoming::Mixer { mix, states } => self.mixes[mix.index()] = Some(states),
            Incoming::Routing(table) if table.bank() == 4 => self.reamp_routing = Some(table),
            Incoming::Routing(table) if table.bank() == 6 => self.adat_routing = Some(table),
            Incoming::Routing(table) => self.routing[usize::from(table.bank() - 8)] = Some(table),
            Incoming::Other => {}
        }
    }
    pub fn complete(&self) -> Option<DeviceSnapshot> {
        Some(DeviceSnapshot {
            aura_config: self.aura_config?,
            aura_returns: self.aura_returns?,
            aura_sends: self.aura_sends?,
            settings: self.settings?,
            sample_rate: self.sample_rate,
            meters: self.meters?,
            preamps: self.preamps?,
            outputs: self.outputs?,
            mixes: [
                self.mixes[0]?,
                self.mixes[1]?,
                self.mixes[2]?,
                self.mixes[3]?,
            ],
            adat_routing: self.adat_routing?,
            reamp_routing: self.reamp_routing?,
            routing: RoutingLayout::new([
                self.routing[0]?,
                self.routing[1]?,
                self.routing[2]?,
                self.routing[3]?,
                self.routing[4]?,
            ])
            .ok()?,
        })
    }
}

pub fn startup_commands() -> [Command; 14] {
    Query::startup().map(Command::query)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Engine, SimulatedTransport, Transport};
    use std::{collections::VecDeque, time::Duration};
    fn reply(family: u8, selector: u8, argument: u8) -> Report {
        let mut report = [0; 320];
        report[0] = family;
        report[4..8].copy_from_slice(&320u32.to_le_bytes());
        report[8] = selector;
        report[12] = argument;
        report
    }
    fn mixer_reply() -> Report {
        let mut report = reply(0x75, 4, 0);
        for slot in 1..=32 {
            report[16 + 2 * slot] = 90;
            report[17 + 2 * slot] = 32;
        }
        report[18] = 20;
        report[19] = 20;
        report[21] = 0x60;
        report[23] = 0xa0;
        report[28] = 10;
        report
    }
    #[test]
    fn a_busy_control_reservation_defers_without_writing_or_logging() {
        struct Busy {
            ready: bool,
            writes: usize,
        }
        impl crate::Transport for Busy {
            fn ready_to_write(&mut self) -> crate::Result<bool> {
                Ok(self.ready)
            }
            fn write_report(&mut self, _: &Report) -> crate::Result<()> {
                self.writes += 1;
                Ok(())
            }
        }
        let command = startup_commands()[0];
        let mut engine = crate::Engine::new(Busy {
            ready: false,
            writes: 0,
        });
        assert!(
            !engine
                .try_send_observed(command, |_, _| panic!(
                    "a deferred write must not be logged as attempted"
                ))
                .unwrap()
        );
        let mut device = engine.into_transport();
        assert_eq!(device.writes, 0);
        device.ready = true;
        let mut engine = crate::Engine::new(device);
        assert!(
            engine
                .try_send_observed(command, |report, result| {
                    assert_eq!(*report, command.report());
                    assert!(result.is_ok());
                })
                .unwrap()
        );
        assert_eq!(engine.into_transport().writes, 1);
    }

    #[test]
    fn failed_first_os_write_names_the_query_and_never_retries_or_sends_settings() {
        #[derive(Default)]
        struct FailedOutput(Vec<Report>);
        impl crate::Transport for FailedOutput {
            fn write_report(&mut self, report: &Report) -> crate::Result<()> {
                self.0.push(*report);
                Err(std::io::Error::from_raw_os_error(110).into())
            }
        }
        let mut engine = crate::Engine::new(FailedOutput::default());
        let error = engine
            .synchronize(std::time::Duration::from_secs(1), |_, _, _| {})
            .unwrap_err()
            .to_string();
        assert!(error.contains("read Monitor 1"));
        assert!(error.contains("110"));
        assert!(error.contains("No setting commands were sent"));
        assert_eq!(
            engine.into_transport().0,
            vec![startup_commands()[0].report()]
        );
    }

    #[test]
    fn capture_free_vectors_decode_unknown_modes_and_complete_mixer_state() {
        let mut report = reply(0x73, 0, 0);
        report[33..41].copy_from_slice(&[10, 21, 0, 22, 16, 244, 250, 250]);
        report[41..49].copy_from_slice(&[2, 0, 1, 32, 0, 0, 1, 1]);
        let Incoming::Status {
            preamps: values, ..
        } = decode_report(&report).unwrap()
        else {
            panic!("preamps")
        };
        assert_eq!(
            values.map(|state| state.gain.unwrap().db()),
            [10, 21, 0, 22, 16, -12, -6, -6]
        );
        assert_eq!(values[0].input, Some(InputType::Instrument));
        assert_eq!(values[3].raw_input, 32);
        assert_eq!(values[3].input, None);
        report[33] = 127;
        let Incoming::Status {
            preamps: values, ..
        } = decode_report(&report).unwrap()
        else {
            panic!("preamps")
        };
        assert_eq!(values[0].raw_gain, 127);
        assert!(values[0].gain.is_none());
        let mut report = mixer_reply();
        report[82..].fill(255); // Opaque bytes must not create controls or failures.
        let Incoming::Mixer {
            mix: Mix::Monitor1,
            states,
        } = decode_report(&report).unwrap()
        else {
            panic!("mixer")
        };
        assert_eq!(states[0], MixerState::new(-20, -12).unwrap());
        assert!(states[1].mute());
        assert!(states[2].solo());
        assert_eq!(states[5].volume_db(), -10);
        assert!(!states[1].solo());
        assert_eq!(states[31], MixerState::new(-90, 0).unwrap());
        report[80] = 91;
        assert!(decode_report(&report).is_err());
        report[80] = 90;
        report[81] = 1;
        assert!(decode_report(&report).is_err());
    }
    #[test]
    fn query_vectors_have_no_setting_opcode_and_match_both_response_fields() {
        let queries = startup_commands();
        assert_eq!(queries.len(), 14);
        for command in queries {
            let wire = command.report();
            assert_eq!(wire[0], 0x74);
            assert_eq!(wire[4], 16);
            assert!(!wire[16..].iter().any(|b| *b != 0));
        }
        assert_eq!(queries[0].report()[8..16], [4, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(queries[6].report()[8..16], [3, 0, 0, 0, 10, 0, 0, 0]);
        assert!(Query::routing(7).is_err());
        assert!(Query::routing(13).is_err());
        let mut report = reply(0x75, 3, 9);
        report[16] = 9;
        report[17..81].fill(0xee);
        let incoming = decode_report(&report).unwrap();
        assert!(!incoming.answers(Query::routing(8).unwrap()));
        assert!(incoming.answers(Query::routing(9).unwrap()));
        let Incoming::Routing(table) = incoming else {
            panic!("routing")
        };
        assert_eq!(table.entries()[31], [0xee, 0xee]);
        report[16] = 8;
        assert!(decode_report(&report).is_err());
        let unknown = reply(0x75, 4, 4);
        assert_eq!(decode_report(&unknown).unwrap(), Incoming::Other);
        let mut malformed = mixer_reply();
        malformed[4] = 22;
        assert!(decode_report(&malformed).is_err());
    }
    struct Interleaved {
        writes: Vec<Report>,
        input: VecDeque<Report>,
    }
    impl Transport for Interleaved {
        fn read_report(&mut self) -> Result<Option<Report>> {
            Ok(self.input.pop_front())
        }
        fn write_report(&mut self, report: &Report) -> Result<()> {
            self.writes.push(*report);
            self.input.push_back(reply(0x83, 0, 0));
            let mut preamps = reply(0x73, 0, 0);
            preamps[34] = 21;
            self.input.push_back(preamps);
            self.input.push_back(reply(0x75, 0xff, 0));
            if report[8] == 10 {
                let mut aura = reply(0x75, 10, 0);
                aura[16..27].copy_from_slice(&[0, 50, 50, 20, 100, 40, 50, 50, 20, 25, 1]);
                self.input.push_back(aura);
            } else if report[8] == 23 {
                self.input.push_back(reply(0x75, 23, 0));
            } else if report[8] == 0x18 {
                let mut aura = reply(0x75, 0x18, 0);
                for index in 0..32 {
                    aura[18 + 2 * index] = 96;
                    aura[19 + 2 * index] = 32;
                }
                self.input.push_back(aura);
            } else if report[8] == 4 {
                let mut mixer = mixer_reply();
                mixer[12] = report[12];
                self.input.push_back(mixer);
            } else {
                let mut route = reply(0x75, 3, report[12]);
                route[16] = report[12];
                self.input.push_back(route);
            }
            Ok(())
        }
    }
    #[test]
    fn startup_handles_interleaved_periodic_reports_and_sends_only_fourteen_queries() {
        let mut engine = Engine::new(Interleaved {
            writes: Vec::new(),
            input: VecDeque::new(),
        });
        let mut attempts = Vec::new();
        let state = engine
            .synchronize(Duration::from_secs(2), |command, report, result| {
                assert!(result.is_ok());
                assert_eq!(command.report(), *report);
                attempts.push(*report);
            })
            .unwrap();
        assert_eq!(state.preamps[1].gain.unwrap().db(), 21);
        assert_eq!(state.mixes[Mix::Monitor1.index()][0].pan(), -12);
        assert_eq!(
            (*state.routing.tables()).map(|table| table.bank()),
            [8, 9, 10, 11, 12]
        );
        let transport = engine.into_transport();
        assert_eq!(attempts, transport.writes);
        assert_eq!(attempts.len(), 14);
        assert!(attempts.iter().all(|r| r[0] == 0x74));
    }
    #[test]
    fn timeout_and_partial_banks_never_return_a_ready_snapshot_or_retry_settings() {
        let mut collector = Collector::default();
        collector.accept(Incoming::Routing(
            RoutingTable::new(8, [[0, 0]; 32]).unwrap(),
        ));
        assert!(collector.complete().is_none());
        let mut engine = Engine::new(crate::PreviewTransport);
        let mut attempted = Vec::new();
        assert!(
            engine
                .synchronize(Duration::from_millis(3), |command, _, _| attempted
                    .push(command))
                .is_err()
        );
        assert!(
            attempted
                .iter()
                .all(|c| matches!(c.kind(), crate::CommandKind::Query(_)))
        );
    }
    #[test]
    fn preview_refresh_observes_edits_without_capture_or_hardware_access() {
        let mut engine = Engine::new(SimulatedTransport::default());
        let mut snapshot = engine
            .synchronize(Duration::from_secs(2), |_, _, _| {})
            .unwrap();
        snapshot.mixes[Mix::Monitor1.index()][0] =
            MixerState::new(-20, -12).unwrap().with_solo(true);
        engine
            .send(Command::mixer(
                crate::Mix::Monitor1,
                crate::MixerSlot::new(1).unwrap(),
                snapshot.mixes[Mix::Monitor1.index()][0],
            ))
            .unwrap();
        let observed = engine
            .synchronize(Duration::from_secs(2), |_, _, _| {})
            .unwrap();
        assert_eq!(observed, snapshot);
    }
    #[test]
    fn all_mixes_roundtrip_independently_and_a_missing_mix_prevents_readiness() {
        let mut engine = Engine::new(SimulatedTransport::default());
        let mut expected = engine
            .synchronize(Duration::from_secs(2), |_, _, _| {})
            .unwrap();
        let original_routing = expected.routing;
        for mix in Mix::ALL {
            for slot in [1, 32] {
                let state =
                    MixerState::new(-20 - i16::from(mix.id()), i16::from(mix.id()) * 10 - 15)
                        .unwrap()
                        .with_mute(mix.id() % 2 == 0)
                        .with_solo(slot == 32);
                expected.mixes[mix.index()][usize::from(slot - 1)] = state;
                engine
                    .send(Command::mixer(
                        mix,
                        crate::MixerSlot::new(slot).unwrap(),
                        state,
                    ))
                    .unwrap();
            }
        }
        let observed = engine
            .synchronize(Duration::from_secs(2), |_, _, _| {})
            .unwrap();
        assert_eq!(observed, expected);
        assert_eq!(observed.routing, original_routing);
        let mut collector = Collector::default();
        collector.accept(Incoming::Status {
            settings: observed.settings,
            sample_rate: observed.sample_rate,
            preamps: observed.preamps,
            outputs: observed.outputs,
            meters: observed.meters,
        });
        for table in *observed.routing.tables() {
            collector.accept(Incoming::Routing(table));
        }
        for mix in Mix::ALL {
            if mix != Mix::Headphones2 {
                collector.accept(Incoming::Mixer {
                    mix,
                    states: observed.mixes[mix.index()],
                });
            }
        }
        assert!(
            collector.complete().is_none(),
            "never replace a missing mix with defaults"
        );
        collector.accept(Incoming::Mixer {
            mix: Mix::Headphones2,
            states: observed.mixes[Mix::Headphones2.index()],
        });
        assert!(
            collector.complete().is_none(),
            "ADAT routing must be read before readiness"
        );
        collector.accept(Incoming::Routing(observed.adat_routing));
        collector.accept(Incoming::Routing(observed.reamp_routing));
        assert!(
            collector.complete().is_none(),
            "AuraVerb sends must be read before readiness"
        );
        collector.accept(Incoming::AuraSends(observed.aura_sends));
        assert!(collector.complete().is_none());
        collector.accept(Incoming::AuraConfig(observed.aura_config));
        collector.accept(Incoming::AuraReturns(observed.aura_returns));
        assert_eq!(collector.complete(), Some(expected));
    }

    #[test]
    fn phantom_power_is_separate_from_mode_and_unknown_bits_stay_unknown() {
        let mut report = reply(0x73, 0, 0);
        for (raw, expected_mode, phantom) in [
            (0x00, Some(InputType::Mic), false),
            (0x01, Some(InputType::Line), false),
            (0x02, Some(InputType::Instrument), false),
            (0x10, Some(InputType::Mic), true),
            (0x11, Some(InputType::Line), true),
            (0x12, Some(InputType::Instrument), true),
            (0x20, None, false),
            (0x30, None, true),
            (0x13, None, true),
        ] {
            report[41] = raw;
            let Incoming::Status {
                preamps: states, ..
            } = decode_report(&report).unwrap()
            else {
                panic!("preamp status")
            };
            assert_eq!(states[0].raw_input, raw);
            assert_eq!(states[0].input, expected_mode);
            assert_eq!(states[0].phantom_power(), phantom);
        }
        report[43] = 0x12;
        let Incoming::Status {
            preamps: states, ..
        } = decode_report(&report).unwrap()
        else {
            panic!("preamp status")
        };
        assert!(
            states[2].input.is_none(),
            "instrument on CH3 remains unverified"
        );
    }
}

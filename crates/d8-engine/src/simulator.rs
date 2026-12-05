//! Synthetic preview device. No capture files, USB discovery or filesystem access.
use crate::{
    Command, DeviceSnapshot, Gain, InputType, Mix, MixerState, PreampState, Report, Result,
    RoutingLayout, RoutingTable, Transport,
};
use crate::{Output, OutputLevel, OutputState};
use std::collections::VecDeque;

pub struct SimulatedTransport {
    state: DeviceSnapshot,
    incoming: VecDeque<Report>,
}
impl Default for SimulatedTransport {
    fn default() -> Self {
        let upstream = std::array::from_fn(|i| if i < 8 { [0, i as u8] } else { [9, 0] });
        let downstream = std::array::from_fn(|i| if i < 8 { [4, i as u8] } else { [9, 0] });
        let tables = std::array::from_fn(|i| {
            RoutingTable::new(8 + i as u8, if i == 0 { upstream } else { downstream })
                .expect("synthetic banks")
        });
        Self::new(RoutingLayout::new(tables).expect("five synthetic banks"))
    }
}
impl SimulatedTransport {
    pub fn new(routing: RoutingLayout) -> Self {
        let state = DeviceSnapshot {
            aura_config: crate::AuraConfig::from_bytes([0, 50, 50, 20, 100, 40, 50, 50, 20, 25, 1])
                .unwrap(),
            aura_returns: [crate::AuraReturn::from_raw(96).unwrap(); 4],
            aura_sends: [crate::AuraSend::new(-96, 32).expect("synthetic sends"); 32],
            settings: crate::DeviceSettings::PREVIEW,
            sample_rate: crate::SampleRate::from_code(2),
            meters: crate::MeterSnapshot::SILENT,
            preamps: [PreampState {
                gain: Some(Gain::new(0).expect("zero gain")),
                input: Some(InputType::Mic),
                raw_gain: 0,
                raw_input: 0,
            }; 8],
            outputs: Output::ALL.map(|output| OutputState::from_raw(output, 96, 0)),
            mixes: [[MixerState::new(-90, 0).expect("initial preview level"); 32]; 4],
            routing,
            reamp_routing: RoutingTable::new(4, [[0, 0]; 32]).expect("synthetic Reamp bank"),
            adat_routing: RoutingTable::new(6, [[9, 0]; 32]).expect("synthetic ADAT bank"),
        };
        Self::from_snapshot(state)
    }
    pub fn snapshot(&self) -> DeviceSnapshot {
        self.state
    }
    pub fn from_snapshot(state: DeviceSnapshot) -> Self {
        Self {
            state,
            incoming: VecDeque::new(),
        }
    }
    fn preamps(&self) -> Report {
        let mut r = header(0x73);
        r[20] = self.state.settings.oscillators;
        r[25] = self.state.settings.monitor_trim;
        r[26] = self.state.settings.brightness;
        r[67] = self.state.settings.talkback;
        r[112] = self.state.settings.screen_meter;
        r[240] = self.state.meters.aura_input.raw();
        r[242] = self.state.meters.aura_output[0].raw();
        r[243] = self.state.meters.aura_output[1].raw();
        r[31] = self.state.settings.line_out;
        r[18] = self.state.sample_rate.map_or(255, |r| r.code());
        for (i, p) in self.state.preamps.iter().enumerate() {
            r[33 + i] = p.raw_gain as u8;
            r[41 + i] = p.raw_input;
        }
        for output in Output::ALL {
            r[output.status_offset()] = self.state.outputs[output.index()].raw_level;
        }
        r[69] = self.state.outputs[0].raw_dim_flags;
        // Zero-filled reports would falsely imply full-scale signal.
        r[200..240].fill(96);
        for (index, level) in self.state.meters.preamps.iter().enumerate() {
            r[116 + index] = level.raw();
            r[192 + index] = level.raw();
        }
        for (index, level) in self.state.meters.inputs.iter().enumerate() {
            r[208 + index] = level.raw();
        }
        for (output, offset) in [
            (crate::Output::Monitor1, 204),
            (crate::Output::Monitor2, 206),
            (crate::Output::Headphones1, 200),
            (crate::Output::Headphones2, 202),
        ] {
            for (side, level) in self.state.meters.output(output).iter().enumerate() {
                r[offset + side] = level.raw();
            }
        }
        r
    }
}
fn header(family: u8) -> Report {
    let mut r = [0; 320];
    r[0] = family;
    r[4..8].copy_from_slice(&320u32.to_le_bytes());
    r
}
impl Transport for SimulatedTransport {
    fn read_report(&mut self) -> Result<Option<Report>> {
        Ok(self.incoming.pop_front())
    }
    fn write_report(&mut self, report: &Report) -> Result<()> {
        if report[0] == 0x74 {
            let mut reply = header(0x75);
            reply[8..16].copy_from_slice(&report[8..16]);
            match (report[8], report[12]) {
                (10, 0) => reply[16..27].copy_from_slice(&self.state.aura_config.bytes()),
                (23, 0) => reply[16..20].copy_from_slice(&self.state.aura_returns.map(|s| s.raw())),
                (0x18, 0) => {
                    reply[17] = 32;
                    for (index, state) in self.state.aura_sends.iter().enumerate() {
                        reply[18 + 2 * index] = (-state.level_db()) as u8;
                        reply[19 + 2 * index] = state.companion();
                    }
                }
                (4, 0..=3) => {
                    reply[17] = 32;
                    for (i, state) in self.state.mixes[usize::from(report[12])].iter().enumerate() {
                        let wire = Command::mixer(
                            Mix::from_id(report[12])?,
                            crate::MixerSlot::new(i as u8 + 1)?,
                            *state,
                        )
                        .report();
                        reply[18 + 2 * i..20 + 2 * i].copy_from_slice(&wire[20..22]);
                    }
                }
                (3, 4 | 6 | 8..=12) => {
                    reply[16] = report[12];
                    let table = if report[12] == 4 {
                        &self.state.reamp_routing
                    } else if report[12] == 6 {
                        &self.state.adat_routing
                    } else {
                        &self.state.routing.tables()[usize::from(report[12] - 8)]
                    };
                    for (i, pair) in table.entries().iter().enumerate() {
                        reply[17 + 2 * i..19 + 2 * i].copy_from_slice(pair);
                    }
                }
                _ => {
                    return Err(crate::Error::InvalidValue(
                        "unsupported synthetic query".into(),
                    ));
                }
            }
            self.incoming.push_back(self.preamps());
            self.incoming.push_back(reply);
        } else if report[0] == 0x70 {
            match report[16] {
                0xda => {
                    self.state.aura_config =
                        crate::AuraConfig::from_bytes(report[18..29].try_into().unwrap())?
                }
                0x68 if report[17] < 4 => {
                    self.state.aura_returns[usize::from(report[17])] =
                        crate::AuraReturn::from_raw(report[18])?
                }
                0xe9 if report[17..19] == [4, 0] && (1..=32).contains(&report[19]) => {
                    self.state.aura_sends[usize::from(report[19] - 1)] =
                        crate::AuraSend::new(-i16::from(report[20]), report[21])?;
                }
                0x21 => {
                    self.state.settings.monitor_trim =
                        (self.state.settings.monitor_trim & !1) | (report[17] & 1);
                    self.incoming.push_back(self.preamps());
                }
                0x0a => {
                    self.state.settings.oscillators = report[17];
                    self.incoming.push_back(self.preamps());
                }
                0x49 if report[17] == 0 && report[18] <= 11 => {
                    self.state.settings.screen_meter = report[18];
                    self.incoming.push_back(self.preamps());
                }
                0x27 if report[17] <= 8 => {
                    self.state.settings.talkback =
                        (self.state.settings.talkback & 0x0f) | (report[17] << 4);
                    self.incoming.push_back(self.preamps());
                }
                0x1f if report[17] <= 1 => {
                    self.state.settings.talkback =
                        (self.state.settings.talkback & !8) | (report[17] * 8);
                    self.incoming.push_back(self.preamps());
                }
                0x0e => {
                    self.state.settings.brightness = report[17];
                    self.incoming.push_back(self.preamps());
                }
                0xcb => {
                    self.state.settings.monitor_trim =
                        (self.state.settings.monitor_trim & !0x1c) | (report[20] * 4);
                    self.incoming.push_back(self.preamps());
                }
                0x47 if report[17] == 3 => {
                    self.state.settings.line_out =
                        (self.state.settings.line_out & 0x80) | report[18];
                    self.incoming.push_back(self.preamps());
                }
                3 => {
                    self.state.sample_rate = crate::SampleRate::from_code(report[17]);
                    self.incoming.push_back(self.preamps());
                }
                0xa2 if report[18] < 4 && report[19] <= 1 => {}
                0x52 if report[17] < 8 && report[18] <= 1 => {
                    let p = &mut self.state.preamps[report[17] as usize];
                    p.raw_input = (p.raw_input & !0x40) | (report[18] * 0x40);
                    self.incoming.push_back(self.preamps());
                }
                0x47 | 0x48 | 0x66 => {
                    let output = Output::ALL
                        .into_iter()
                        .find(|output| {
                            if report[16] == 0x66 {
                                output.dim_id() == report[17]
                            } else {
                                output.level_id() == report[17]
                            }
                        })
                        .ok_or_else(|| {
                            crate::Error::InvalidValue("unknown synthetic output target".into())
                        })?;
                    let state = self.state.outputs[output.index()];
                    let flags = state.raw_dim_flags;
                    match report[16] {
                        0x47 => {
                            OutputLevel::new(-i16::from(report[18]))?;
                            self.state.outputs[output.index()] = OutputState::from_raw(
                                output,
                                (state.raw_level & 0x80) | report[18],
                                flags,
                            );
                        }
                        0x48 if report[18] <= 1 => {
                            self.state.outputs[output.index()] = OutputState::from_raw(
                                output,
                                (state.raw_level & 0x7f) | (report[18] << 7),
                                flags,
                            )
                        }
                        0x66 if report[18] <= 1 => {
                            let flags = (flags & !output.dim_mask())
                                | if report[18] == 1 {
                                    output.dim_mask()
                                } else {
                                    0
                                };
                            for target in Output::ALL {
                                self.state.outputs[target.index()] = OutputState::from_raw(
                                    target,
                                    self.state.outputs[target.index()].raw_level,
                                    flags,
                                );
                            }
                        }
                        _ => {
                            return Err(crate::Error::InvalidValue(
                                "invalid output Boolean".into(),
                            ));
                        }
                    }
                    self.incoming.push_back(self.preamps());
                }
                0x51 if report[17] < 8 && report[18] <= 1 => {
                    let p = &mut self.state.preamps[usize::from(report[17])];
                    p.raw_input = (p.raw_input & !PreampState::PHANTOM_POWER_MASK)
                        | if report[18] == 1 {
                            PreampState::PHANTOM_POWER_MASK
                        } else {
                            0
                        };
                    self.incoming.push_back(self.preamps());
                }
                0x50 | 0x4f if report[17] < 8 => {
                    let p = &mut self.state.preamps[usize::from(report[17])];
                    if report[16] == 0x50 {
                        p.raw_gain = report[18] as i8;
                        p.gain = Gain::new(i16::from(p.raw_gain)).ok();
                    } else {
                        p.raw_input = (p.raw_input & 0x50) | report[18];
                        p.input = match report[18] {
                            0 => Some(InputType::Mic),
                            1 => Some(InputType::Line),
                            2 => Some(InputType::Instrument),
                            _ => None,
                        };
                    }
                    self.incoming.push_back(self.preamps());
                }
                0xd4 if report[17] == 4 && report[18] < 4 && (1..=32).contains(&report[19]) => {
                    self.state.mixes[usize::from(report[18])][usize::from(report[19] - 1)] =
                        MixerState::new(-i16::from(report[20]), i16::from(report[21] & 63) - 32)?
                            .with_mute(report[21] & 64 != 0)
                            .with_solo(report[21] & 128 != 0);
                }
                0xd3 => {
                    let table = RoutingTable::from_report(report)?;
                    if table.bank() == 4 {
                        self.state.reamp_routing = table;
                    } else if table.bank() == 6 {
                        self.state.adat_routing = table;
                    } else {
                        self.state.routing.replace(table);
                    }
                }
                _ => {
                    return Err(crate::Error::InvalidValue(
                        "unsupported synthetic write".into(),
                    ));
                }
            }
        } else {
            return Err(crate::Error::InvalidValue(
                "unsupported synthetic report".into(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Incoming, decode_report};
    #[test]
    fn phantom_sets_are_independent_idempotent_and_notify_readback() {
        let mut transport = SimulatedTransport::default();
        transport.state.preamps[7].raw_input = 0x20;
        transport.state.preamps[7].input = None;
        let original = transport.snapshot();
        for enabled in [true, true, false, false] {
            transport
                .write_report(&Command::phantom(crate::Channel::new(8).unwrap(), enabled).report())
                .unwrap();
            let Incoming::Status {
                preamps: states, ..
            } = decode_report(&transport.read_report().unwrap().unwrap()).unwrap()
            else {
                panic!("notification")
            };
            assert_eq!(&states[..7], &original.preamps[..7]);
            assert_eq!(states[7].raw_input, if enabled { 0x30 } else { 0x20 });
            assert_eq!(states[7].input, None);
            assert_eq!(states[7].gain, original.preamps[7].gain);
            assert_eq!(states[7].phantom_power(), enabled);
            assert_eq!(transport.snapshot().mixes, original.mixes);
            assert_eq!(transport.snapshot().routing, original.routing);
        }
    }

    #[test]
    fn synthetic_status_roundtrips_unknown_bytes_without_guessing_modes() {
        let mut transport = SimulatedTransport::default();
        transport.state.preamps[3].raw_input = 0x20;
        let Incoming::Status {
            preamps: values, ..
        } = decode_report(&transport.preamps()).unwrap()
        else {
            panic!("preamps")
        };
        assert_eq!(values[3].raw_input, 0x20);
        assert!(values[3].input.is_none());
    }
}

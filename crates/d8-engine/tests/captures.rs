//! Compare the Rust encoder against original USBPcap payloads, not another encoder.
use d8_engine::{
    Channel, Command, Engine, Gain, InputType, Mix, MixerSlot, MixerState, REPORT_LEN, Report,
    Transport,
};
use d8_engine::{MixerSource, RoutingLayout, RoutingTable};
use std::{fs, path::Path};

#[test]
fn auraverb_finish_full_writes_and_reopened_readback_match() {
    use d8_engine::{AuraConfig, AuraReturn, Incoming, decode_report};
    let writes = captured_commands("auraverb_finish.pcap");
    let mut last_config = None;
    let mut returns = [0; 4];
    let mut counts = [0; 2];
    for bytes in writes {
        match bytes[16] {
            0xda => {
                let config = AuraConfig::from_bytes(bytes[18..29].try_into().unwrap()).unwrap();
                assert_eq!(Command::aura_config(config).report().as_slice(), bytes);
                last_config = Some(config);
                counts[0] += 1;
            }
            0x68 => {
                let state = AuraReturn::from_raw(bytes[18]).unwrap();
                assert_eq!(
                    Command::aura_return(bytes[17], state)
                        .unwrap()
                        .report()
                        .as_slice(),
                    bytes
                );
                returns[usize::from(bytes[17])] = bytes[18];
                counts[1] += 1;
            }
            _ => {}
        }
    }
    assert_eq!(counts, [797, 689]);
    assert_eq!(returns, [0, 90, 0, 90]); // Monitor1 was unmuted last, as noted.
    let mut configs = Vec::new();
    let mut observed_returns = Vec::new();
    for bytes in captured_reports("auraverb_finish.pcap", 0x82) {
        if bytes[0] != 0x75 || ![10, 23].contains(&bytes[8]) {
            continue;
        }
        match decode_report(&bytes.try_into().unwrap()).unwrap() {
            Incoming::AuraConfig(c) => configs.push(c),
            Incoming::AuraReturns(s) => observed_returns.push(s.map(|r| r.raw())),
            _ => panic!("Aura readback"),
        }
    }
    assert_eq!(configs.last().copied(), last_config);
    assert_eq!(observed_returns.last(), Some(&returns));
    let initial = configs[0];
    let changed = initial.with_field(7, 50).unwrap().with_enabled(false);
    let mut expected = initial.bytes();
    expected[7] = 50;
    expected[10] = 0;
    assert_eq!(changed.bytes(), expected);
    assert!(initial.with_field(4, 0).is_err()); // Density stays preserved.
}

#[test]
fn aura_sends_match_all_captured_writes_and_startup_pairs() {
    use d8_engine::{AuraSend, Incoming, Query, decode_report};
    let writes = captured_commands("AuraVerb_sends.pcap");
    assert_eq!(writes.len(), 419);
    for bytes in writes {
        let state = AuraSend::new(-i16::from(bytes[20]), bytes[21]).unwrap();
        let command = Command::aura_send(MixerSlot::new(bytes[19]).unwrap(), state);
        assert_eq!(command.report().as_slice(), bytes);
    }
    assert!(
        captured_commands("AuraVerb_init.pcap")
            .contains(&Command::query(Query::AURA_SENDS).report().to_vec())
    );
    let reports = captured_reports("AuraVerb_init.pcap", 0x82);
    let report: Report = reports
        .into_iter()
        .find(|r| r[0] == 0x75 && r[8] == 0x18)
        .unwrap()
        .try_into()
        .unwrap();
    let Incoming::AuraSends(states) = decode_report(&report).unwrap() else {
        panic!("send state")
    };
    assert!(states.iter().all(|s| s.level_db() == -96));
    assert!(states[..8].iter().all(|s| s.companion() == 32));
    for (index, state) in states.iter().enumerate().skip(8) {
        assert_eq!(state.companion(), if index % 2 == 0 { 2 } else { 62 });
    }
    let mut malformed = report;
    malformed[18] = 97;
    assert!(decode_report(&malformed).is_err());
    malformed[18] = 96;
    malformed[81] = 255;
    let Incoming::AuraSends(decoded) = decode_report(&malformed).unwrap() else {
        panic!("sends")
    };
    assert_eq!(decoded[31].companion(), 255);
    assert!(captured_commands("AuraVerb_returns.pcap").is_empty());
}

#[test]
fn all_output_scalar_writes_and_status_segments_match_the_labelled_capture() {
    use d8_engine::{Incoming, Output, OutputLevel, decode_report};
    let mut expected = Vec::new();
    for output in Output::ALL {
        for level in [-96, -60, -30, 0] {
            expected.push(
                Command::output_level(output, OutputLevel::new(level).unwrap())
                    .report()
                    .to_vec(),
            );
        }
        expected.extend(
            [
                Command::output_mute(output, true),
                Command::output_mute(output, false),
                Command::output_dim(output, true),
                Command::output_dim(output, false),
            ]
            .map(|command| command.report().to_vec()),
        );
    }
    assert_eq!(captured_commands("main_volumes.pcap"), expected);
    let mut levels = [-37_i8, -50, -15, -45];
    let mut mutes = [false; 4];
    let mut dims = [false; 4];
    let mut flags = 0_u8;
    let state = |levels: [i8; 4], mutes: [bool; 4], dims: [bool; 4], flags: u8| {
        std::array::from_fn::<_, 4, _>(|index| {
            (
                Some(levels[index]),
                mutes[index],
                dims[index],
                (-levels[index]) as u8 | (u8::from(mutes[index]) << 7),
                flags,
            )
        })
    };
    let mut segments = vec![state(levels, mutes, dims, flags)];
    for output in Output::ALL {
        let i = output.index();
        for level in [-96, -60, -30, 0] {
            levels[i] = level;
            segments.push(state(levels, mutes, dims, flags));
        }
        for muted in [true, false] {
            mutes[i] = muted;
            segments.push(state(levels, mutes, dims, flags));
        }
        for dimmed in [true, false] {
            dims[i] = dimmed;
            flags = if dimmed { output.dim_mask() } else { 0 };
            segments.push(state(levels, mutes, dims, flags));
        }
    }
    let mut observed = Vec::new();
    let mut checked = 0;
    for bytes in captured_reports("main_volumes.pcap", 0x82) {
        let report: Report = bytes.try_into().unwrap();
        if let Incoming::Status { outputs, .. } = decode_report(&report).unwrap() {
            checked += 1;
            let snapshot = outputs.map(|state| {
                (
                    state.level.map(|level| level.db()),
                    state.muted,
                    state.dimmed,
                    state.raw_level,
                    state.raw_dim_flags,
                )
            });
            if observed.last() != Some(&snapshot) {
                observed.push(snapshot);
            }
        }
    }
    assert_eq!(checked, 13524);
    assert_eq!(observed, segments);
}

fn captured_commands(name: &str) -> Vec<Vec<u8>> {
    captured_reports(name, 0x01)
}

fn captured_reports(name: &str, selected_endpoint: u8) -> Vec<Vec<u8>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Captures")
        .join(name);
    let archive = path.with_file_name(format!("{name}.zip"));
    let bytes = if archive.exists() {
        let output=std::process::Command::new(if cfg!(windows) {"python"} else {"python3"})
            .args(["-c","import sys, zipfile; sys.stdout.buffer.write(zipfile.ZipFile(sys.argv[1]).read(sys.argv[2]))"])
            .arg(&archive).arg(name).output().expect("python3 is required to read ZIP capture fixtures");
        assert!(
            output.status.success(),
            "cannot read {}: {}",
            archive.display(),
            String::from_utf8_lossy(&output.stderr)
        );
        output.stdout
    } else {
        fs::read(path).expect("original capture fixture")
    };
    assert_eq!(&bytes[..4], &[0xd4, 0xc3, 0xb2, 0xa1]);
    assert_eq!(u32::from_le_bytes(bytes[20..24].try_into().unwrap()), 249);
    let mut position = 24;
    let mut commands = Vec::new();
    while position < bytes.len() {
        let record = &bytes[position..position + 16];
        let length = u32::from_le_bytes(record[8..12].try_into().unwrap()) as usize;
        let original = u32::from_le_bytes(record[12..16].try_into().unwrap()) as usize;
        assert_eq!(length, original, "capture must not be truncated");
        position += 16;
        let packet = &bytes[position..position + length];
        position += length;
        let header_length = u16::from_le_bytes(packet[..2].try_into().unwrap()) as usize;
        let endpoint = packet[21];
        let payload = &packet[header_length..];
        if endpoint == selected_endpoint && !payload.is_empty() {
            assert_eq!(packet[22], 1, "interrupt transfer");
            assert_eq!(payload.len(), REPORT_LEN);
            commands.push(payload.to_vec());
        }
    }
    commands
}

#[test]
fn phantom_writes_and_status_transitions_match_the_original_capture() {
    use d8_engine::{Incoming, decode_report};
    let writes: Vec<_> = captured_commands("48v_on_off.pcap")
        .into_iter()
        .filter(|r| r[16] == 0x51)
        .collect();
    let expected: Vec<_> = [(1, true), (1, false), (8, true), (8, false)]
        .into_iter()
        .map(|(ch, on)| {
            Command::phantom(Channel::new(ch).unwrap(), on)
                .report()
                .to_vec()
        })
        .collect();
    assert_eq!(writes, expected);
    let mut segments = Vec::new();
    for report in captured_reports("48v_on_off.pcap", 0x82) {
        let r: Report = report.try_into().unwrap();
        if let Incoming::Status {
            preamps: states, ..
        } = decode_report(&r).unwrap()
            && segments.last() != Some(&states)
        {
            segments.push(states);
        }
    }
    assert_eq!(segments.len(), 5);
    for (segment, flags) in segments
        .iter()
        .zip([[0, 0], [0x10, 0], [0, 0], [0, 0x10], [0, 0]])
    {
        for (index, state) in segment.iter().enumerate() {
            assert_eq!(state.gain, segments[0][index].gain);
            assert_eq!(state.input, segments[0][index].input);
            let expected_raw = match index {
                0 => flags[0],
                7 => flags[1],
                _ => segments[0][index].raw_input,
            };
            assert_eq!(state.raw_input, expected_raw);
        }
    }
}

#[test]
fn labelled_channel_one_writes_identify_all_three_additional_mixes() {
    let captured = captured_commands("ch1vol_different_mixes.pcap");
    let expected: Vec<_> = [
        (Mix::Monitor2, -20),
        (Mix::Headphones1, -30),
        (Mix::Headphones2, -40),
    ]
    .into_iter()
    .map(|(mix, db)| {
        Command::mixer(
            mix,
            MixerSlot::new(1).unwrap(),
            MixerState::new(db, 0).unwrap(),
        )
        .report()
        .to_vec()
    })
    .collect();
    assert_eq!(captured, expected);
    // Both startup recordings contain all four matching query shapes and blocks.
    for name in ["winapp_init.pcap", "winapp_init_known.pcap"] {
        let outgoing = captured_commands(name);
        let incoming = captured_reports(name, 0x82);
        for mix in Mix::ALL {
            let query = d8_engine::Query::mixer(mix);
            assert!(outgoing.contains(&Command::query(query).report().to_vec()));
            let report: Report = incoming
                .iter()
                .find(|r| r[0] == 0x75 && r[8..16] == [4, 0, 0, 0, mix.id(), 0, 0, 0])
                .unwrap()
                .clone()
                .try_into()
                .unwrap();
            let d8_engine::Incoming::Mixer {
                mix: decoded,
                states,
            } = d8_engine::decode_report(&report).unwrap()
            else {
                panic!("mixer reply")
            };
            assert_eq!(decoded, mix);
            for (index, state) in states.iter().enumerate() {
                assert_eq!(state.volume_db(), -(report[18 + 2 * index] as i8));
                assert_eq!(state.pan(), (report[19 + 2 * index] & 63) as i8 - 32);
                assert_eq!(state.mute(), report[19 + 2 * index] & 64 != 0);
                assert_eq!(state.solo(), report[19 + 2 * index] & 128 != 0);
            }
            let reply = d8_engine::decode_report(&report).unwrap();
            for other in Mix::ALL {
                assert_eq!(reply.answers(d8_engine::Query::mixer(other)), mix == other);
            }
        }
    }
}

#[test]
fn phase_rate_and_link_commands_match_the_labelled_captures() {
    use d8_engine::{CommandKind, Incoming, PreampPair, SampleRate, Setting, link_plan};
    let phase: Vec<_> = [
        (1, true),
        (1, false),
        (1, true),
        (1, false),
        (8, true),
        (8, false),
        (8, true),
        (8, false),
    ]
    .into_iter()
    .map(|(ch, on)| Command::phase(Channel::new(ch).unwrap(), on))
    .chain([
        Command::phantom(Channel::new(8).unwrap(), true),
        Command::phase(Channel::new(8).unwrap(), true),
        Command::phantom(Channel::new(8).unwrap(), false),
        Command::phase(Channel::new(8).unwrap(), false),
    ])
    .map(|c| c.report().to_vec())
    .collect();
    assert_eq!(captured_commands("preamp_phase_flip_48.pcap"), phase);
    for wire in captured_reports("preamp_phase_flip_48.pcap", 0x82) {
        if let Incoming::Status { preamps, .. } =
            d8_engine::decode_report(&wire.try_into().unwrap()).unwrap()
        {
            for index in [0, 7] {
                let p = preamps[index];
                assert_eq!(p.input, Some(InputType::Mic));
                assert_eq!(p.phase_inverted(), p.raw_input & 64 != 0);
                assert_eq!(p.phantom_power(), p.raw_input & 16 != 0);
            }
        }
    }
    let rates: Vec<_> = [32000, 44100, 48000, 88200, 96000, 176400, 192000, 48000]
        .into_iter()
        .map(|hz| {
            Command::sample_rate(SampleRate::from_hz(hz).unwrap())
                .report()
                .to_vec()
        })
        .collect();
    assert_eq!(captured_commands("sample_rate.pcap"), rates);
    for wire in captured_reports("sample_rate.pcap", 0x82) {
        let wire: Report = wire.try_into().unwrap();
        if let Incoming::Status { sample_rate, .. } = d8_engine::decode_report(&wire).unwrap() {
            assert_eq!(sample_rate, SampleRate::from_code(wire[18]));
            assert!(sample_rate.is_some());
        }
    }
    let first = captured_reports("preamp_link.pcap", 0x82)
        .into_iter()
        .find_map(
            |r| match d8_engine::decode_report(&r.try_into().unwrap()).unwrap() {
                Incoming::Status { preamps, .. } => Some(preamps),
                _ => None,
            },
        )
        .unwrap();
    let mut state = first;
    let mut expected = Vec::new();
    for (first, on) in [
        (1, true),
        (1, false),
        (3, true),
        (5, true),
        (7, true),
        (3, false),
        (5, false),
        (7, false),
    ] {
        for command in link_plan(PreampPair::new(first).unwrap(), on, &state).unwrap() {
            expected.push(command.report().to_vec());
            if let CommandKind::Preamp { channel, setting } = command.kind() {
                let p = &mut state[usize::from(channel.number() - 1)];
                match setting {
                    Setting::Gain(g) => p.gain = Some(g),
                    Setting::Input(i) => p.input = Some(i),
                    _ => {}
                }
            }
        }
    }
    assert_eq!(captured_commands("preamp_link.pcap"), expected);
}

#[test]
fn all_31_commands_match_original_capture_bytes() {
    let mut checked = 0;
    for channel in [1, 2, 8] {
        let captured = captured_commands(&format!("preamp{channel}.pcapng"));
        let expected: Vec<_> = [-12, 0, 20, 40, 65]
            .into_iter()
            .map(|db| {
                Command::gain(Channel::new(channel).unwrap(), Gain::new(db).unwrap())
                    .report()
                    .to_vec()
            })
            .collect();
        assert_eq!(captured, expected, "preamp {channel}");
        checked += captured.len();
    }
    use InputType::{Instrument, Line, Mic};
    for (channel, sequence) in [
        (1, vec![Mic, Line, Instrument, Mic, Line]),
        (2, vec![Mic, Line, Instrument, Mic, Line]),
        (3, vec![Mic, Line, Mic]),
        (8, vec![Line, Mic, Line]),
    ] {
        let captured = captured_commands(&format!("in{channel}.cpapng"));
        let expected: Vec<_> = sequence
            .into_iter()
            .map(|kind| {
                Command::input(Channel::new(channel).unwrap(), kind)
                    .unwrap()
                    .report()
                    .to_vec()
            })
            .collect();
        assert_eq!(captured, expected, "input {channel}");
        checked += captured.len();
    }
    assert_eq!(checked, 31);
}

#[test]
fn all_25_mixer_commands_match_original_capture_bytes() {
    let mut checked = 0;
    for slot in [1, 2, 32] {
        let captured = captured_commands(&format!("mon1ch{slot:02}volume.cpap"));
        let pan = if slot == 32 { 30 } else { 0 };
        let expected: Vec<_> = [-90, -70, -50, -20, 0]
            .into_iter()
            .map(|volume| {
                Command::mixer(
                    Mix::Monitor1,
                    MixerSlot::new(slot).unwrap(),
                    MixerState::new(volume, pan).unwrap(),
                )
                .report()
                .to_vec()
            })
            .collect();
        assert_eq!(captured, expected, "Monitor 1 slot {slot} volume");
        checked += captured.len();
    }
    for slot in [1, 32] {
        let captured = captured_commands(&format!("mon1ch{slot:02}pan.cpap"));
        let expected: Vec<_> = [-30, -15, 0, 15, 30]
            .into_iter()
            .map(|pan| {
                Command::mixer(
                    Mix::Monitor1,
                    MixerSlot::new(slot).unwrap(),
                    MixerState::new(0, pan).unwrap(),
                )
                .report()
                .to_vec()
            })
            .collect();
        assert_eq!(captured, expected, "Monitor 1 slot {slot} pan");
        checked += captured.len();
    }
    assert_eq!(checked, 25);
}

#[test]
fn all_57_source_routing_commands_match_original_captures() {
    let all_sources = [
        "emu-mic:1",
        "emu-mic:2",
        "emu-mic:8",
        "computer-play:1",
        "computer-play:2",
        "computer-play:24",
        "adat:1",
        "adat:2",
        "adat:16",
        "spdif:1",
        "spdif:2",
        "mute",
        "oscillator:1",
        "oscillator:2",
        "emu-mic:1",
    ];
    let cases: Vec<(&str, Vec<(u8, &str)>)> = vec![
        (
            "ch1_in_preamps.cpap",
            vec![
                (1, "preamp:1"),
                (1, "preamp:2"),
                (1, "preamp:3"),
                (1, "preamp:8"),
            ],
        ),
        (
            "ch2_in_preamps.pcap",
            vec![
                (2, "preamp:1"),
                (2, "preamp:2"),
                (2, "preamp:3"),
                (2, "preamp:8"),
            ],
        ),
        (
            "ch32_in_preamps.pcap",
            vec![(32, "preamp:1"), (32, "preamp:2"), (32, "preamp:8")],
        ),
        (
            "ch32_in_preamps-duplicate.pcap",
            vec![(32, "preamp:1"), (32, "preamp:2"), (32, "preamp:8")],
        ),
        (
            "ch_1_32_in_preamps.pcap",
            vec![
                (1, "preamp:1"),
                (1, "preamp:2"),
                (32, "preamp:1"),
                (32, "preamp:2"),
            ],
        ),
        (
            "ch1_in_all.pcap",
            all_sources.into_iter().map(|source| (1, source)).collect(),
        ),
    ];
    let mut checked = 0;
    for (file, actions) in cases {
        let captured = captured_commands(file);
        let mut layout: RoutingLayout = include_str!("../../../routing-captured.d8routes")
            .parse()
            .unwrap();
        let mut seen = Vec::new();
        // Seed every table from that recording's actual first snapshot, keeping
        // unrelated/opaque entries independent of the command encoder.
        for report in &captured {
            let report: Report = report.clone().try_into().unwrap();
            let table = RoutingTable::from_report(&report).unwrap();
            if !seen.contains(&table.bank()) {
                seen.push(table.bank());
                layout.replace(table);
            }
        }
        let mut encoded = Vec::new();
        for (slot, source) in actions {
            let source: MixerSource = source.parse().unwrap();
            for table in layout.set(MixerSlot::new(slot).unwrap(), source).unwrap() {
                encoded.push(Command::routing(table).report().to_vec());
            }
        }
        assert_eq!(encoded, captured, "source routing in {file}");
        checked += captured.len();
    }
    assert_eq!(checked, 57);
}

#[test]
fn mixer_validation_covers_boundaries_and_rejects_unknown_mixes() {
    for slot in [0, 33, 255] {
        assert!(MixerSlot::new(slot).is_err());
    }
    for volume in [-91, 1, i16::MIN, i16::MAX] {
        assert!(MixerState::new(volume, 0).is_err());
    }
    for pan in [-31, 31, i16::MIN, i16::MAX] {
        assert!(MixerState::new(-20, pan).is_err());
    }
    assert!("unknown".parse::<Mix>().is_err());
    for (volume, pan, expected) in [(-90, -30, [90, 2]), (0, 30, [0, 62])] {
        let report = Command::mixer(
            Mix::Monitor1,
            MixerSlot::new(32).unwrap(),
            MixerState::new(volume, pan).unwrap(),
        )
        .report();
        assert_eq!(report[19], 32);
        assert_eq!(report[20..22], expected);
    }
}

#[test]
fn rejects_out_of_range_values_and_unverified_instrument_channels() {
    for channel in [0, 9, 255] {
        assert!(Channel::new(channel).is_err());
    }
    for gain in [i16::MIN, -13, 66, i16::MAX] {
        assert!(Gain::new(gain).is_err());
    }
    for channel in 3..=8 {
        assert!(Command::input(Channel::new(channel).unwrap(), InputType::Instrument).is_err());
    }
}

#[derive(Default)]
struct Recorder(Vec<Report>);

impl Transport for Recorder {
    fn write_report(&mut self, report: &Report) -> d8_engine::Result<()> {
        self.0.push(*report);
        Ok(())
    }
}

#[test]
fn engine_sends_one_report_per_command() {
    let mut engine = Engine::new(Recorder::default());
    let command = Command::gain(Channel::new(2).unwrap(), Gain::new(-12).unwrap());
    engine.send(command).unwrap();
    assert_eq!(engine.into_transport().0, vec![command.report()]);
}

#[test]
fn transport_failure_reaches_caller_without_retry() {
    struct FailingTransport(usize);
    impl Transport for FailingTransport {
        fn write_report(&mut self, _: &Report) -> d8_engine::Result<()> {
            self.0 += 1;
            Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe).into())
        }
    }
    let mut engine = Engine::new(FailingTransport(0));
    assert!(
        engine
            .send(Command::gain(
                Channel::new(1).unwrap(),
                Gain::new(0).unwrap()
            ))
            .is_err()
    );
    assert_eq!(engine.into_transport().0, 1);
}

#[test]
fn all_12_mute_solo_commands_match_original_capture_bytes() {
    // Action order from the saved files.txt. The other values are independently
    // read from this capture, including noncentered pan on CH1 and CH32.
    let mut expected = Vec::new();
    for (slot, volume, pan) in [(1, -90, -1), (2, 0, 0), (32, 0, 30)] {
        for (mute, solo) in [(true, false), (false, false), (false, true), (false, false)] {
            expected.push(
                Command::mixer(
                    Mix::Monitor1,
                    MixerSlot::new(slot).unwrap(),
                    MixerState::new(volume, pan)
                        .unwrap()
                        .with_mute(mute)
                        .with_solo(solo),
                )
                .report()
                .to_vec(),
            );
        }
    }
    assert_eq!(captured_commands("mon1_mutes_solos.pcap"), expected);
}

#[test]
fn packed_flags_preserve_pan_and_attenuation_at_both_boundaries() {
    for (pan, low_bits) in [(-30, 2), (30, 62)] {
        for (mute, solo, flags) in [
            (false, false, 0),
            (true, false, 0x40),
            (false, true, 0x80),
            (true, true, 0xc0),
        ] {
            let state = MixerState::new(-20, pan)
                .unwrap()
                .with_mute(mute)
                .with_solo(solo);
            let report = Command::mixer(Mix::Monitor1, MixerSlot::new(32).unwrap(), state).report();
            assert_eq!(report[20..22], [20, low_bits | flags]);
        }
    }
}

#[test]
fn observers_receive_the_actual_transport_report_and_result_once_per_attempt() {
    struct RecordingTransport {
        reports: Vec<Report>,
        fail: bool,
    }
    impl Transport for RecordingTransport {
        fn write_report(&mut self, report: &Report) -> d8_engine::Result<()> {
            self.reports.push(*report);
            if self.fail {
                Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe).into())
            } else {
                Ok(())
            }
        }
    }
    let command = Command::gain(Channel::new(1).unwrap(), Gain::new(20).unwrap());
    for fail in [false, true] {
        let mut engine = Engine::new(RecordingTransport {
            reports: Vec::new(),
            fail,
        });
        let mut observed = Vec::new();
        let result = engine.send_observed(command, |report, result| {
            observed.push((*report, result.is_err()))
        });
        assert_eq!(result.is_err(), fail);
        let transport = engine.into_transport();
        assert_eq!(transport.reports.len(), 1);
        assert_eq!(observed, vec![(transport.reports[0], fail)]);
        assert_eq!(observed[0].0, command.report());
    }
}

#[test]
fn startup_queries_and_readback_match_the_labelled_device_capture() {
    use d8_engine::{Incoming, decode_report, startup_commands};
    let outgoing = captured_commands("winapp_init_known.pcap");
    for query in startup_commands() {
        assert!(outgoing.contains(&query.report().to_vec()));
    }
    let incoming = captured_reports("winapp_init_known.pcap", 0x82);
    let reports: Vec<Report> = incoming
        .into_iter()
        .map(|bytes| bytes.try_into().unwrap())
        .collect();
    let first = reports.iter().find(|report| report[0] == 0x73).unwrap();
    let Incoming::Status { preamps, .. } = decode_report(first).unwrap() else {
        panic!("preamps")
    };
    assert_eq!(preamps[0].input, Some(InputType::Instrument));
    assert_eq!(preamps[1].gain.unwrap().db(), 21);
    assert_eq!(preamps[1].input, Some(InputType::Mic));
    assert_eq!(preamps[2].input, Some(InputType::Line));
    assert_eq!(preamps[3].gain.unwrap().db(), 22);
    let report = reports
        .iter()
        .find(|report| report[0] == 0x75 && report[8..16] == [4, 0, 0, 0, 0, 0, 0, 0])
        .unwrap();
    let Incoming::Mixer {
        mix: Mix::Monitor1,
        states,
    } = decode_report(report).unwrap()
    else {
        panic!("mixer")
    };
    assert_eq!(states[0], MixerState::new(-20, -12).unwrap());
    assert!(states[1].mute());
    assert!(!states[1].solo());
    assert!(states[2].solo());
    assert_eq!(states[5].volume_db(), -10);
    let mut banks = Vec::new();
    for report in &reports {
        if let Incoming::Routing(table) = decode_report(report).unwrap()
            && table.bank() >= 8
        {
            banks.push(table);
        }
    }
    let layout = RoutingLayout::new(banks.try_into().unwrap()).unwrap();
    assert_eq!(
        layout.get(MixerSlot::new(1).unwrap()).unwrap().to_string(),
        "preamp:1"
    );
    assert_eq!(
        layout.get(MixerSlot::new(32).unwrap()).unwrap().to_string(),
        "preamp:2"
    );
}

#[test]
fn physical_controls_are_observed_without_commands_and_48v_preserves_mic_mode() {
    use d8_engine::{Incoming, decode_report};
    assert!(captured_commands("physical_preamp_gain.pcap").is_empty());
    let reports = captured_reports("physical_preamp_gain.pcap", 0x82);
    assert_eq!(reports.len(), 12495);
    let mut transitions = Vec::new();
    let mut last = None;
    let mut checked = 0;
    for bytes in reports {
        let report: Report = bytes.try_into().unwrap();
        if let Incoming::Status {
            preamps: states, ..
        } = decode_report(&report).unwrap()
        {
            checked += 1;
            let state = states[0];
            let tuple = (
                state.gain.unwrap().db(),
                state.input.unwrap(),
                state.phantom_power(),
            );
            if last != Some(tuple) {
                transitions.push(tuple);
                last = Some(tuple);
            }
            assert_eq!(states[1].gain.unwrap().db(), 21);
            assert_eq!(states[3].gain.unwrap().db(), 22);
        }
    }
    assert_eq!(checked, 6247);
    let mut expected = vec![(-11, InputType::Mic, false)];
    expected.extend((-12..=0).map(|gain| (gain, InputType::Mic, false)));
    expected.extend([
        (2, InputType::Line, false),
        (0, InputType::Instrument, false),
        (0, InputType::Mic, false),
        (0, InputType::Mic, true),
        (0, InputType::Mic, false),
    ]);
    assert_eq!(transitions, expected);
}

#[test]
fn calibrated_input_and_monitor1_meters_retain_every_captured_plateau() {
    use d8_engine::{Incoming, decode_report};
    // Labelled oscillator, fader and pan sweep, including the three 40 ms
    // mixed-side transitions. Expected values/counts come from the packet ledger.
    let expected = [
        ([96, 96, 96], 1155),
        ([0, 13, 13], 390),
        ([96, 96, 96], 355),
        ([0, 13, 13], 680),
        ([18, 31, 31], 490),
        ([12, 25, 25], 860),
        ([6, 19, 19], 660),
        ([6, 16, 19], 5),
        ([6, 16, 96], 1005),
        ([6, 16, 16], 5),
        ([6, 96, 16], 835),
        ([6, 22, 16], 5),
        ([6, 22, 18], 690),
        ([6, 32, 27], 331),
    ];
    let mut observed: Vec<([u8; 3], usize)> = Vec::new();
    for bytes in captured_reports("ch1_meters.pcap", 0x82) {
        let report: Report = bytes.try_into().unwrap();
        if let Incoming::Status {
            meters, outputs, ..
        } = decode_report(&report).unwrap()
        {
            assert_eq!(outputs[0].level.unwrap().db(), -62);
            let values = [
                meters.inputs[0].raw(),
                meters.monitor1[0].raw(),
                meters.monitor1[1].raw(),
            ];
            if let Some((last, count)) = observed.last_mut()
                && *last == values
            {
                *count += 1;
            } else {
                observed.push((values, 1));
            }
        }
    }
    assert_eq!(observed, expected);
    assert_eq!(observed.iter().map(|(_, count)| count).sum::<usize>(), 7466);
}

#[test]
fn all_32_input_meters_follow_routing_including_duplicates_and_unexplained_transient() {
    use d8_engine::{Incoming, decode_report};
    let floor = [96; 32];
    let mut ch2 = floor;
    ch2[1] = 6;
    let mut transient = ch2;
    transient[3] = 7;
    let mut ch32 = floor;
    ch32[31] = 6;
    let mut duplicate = ch32;
    duplicate[7] = 6;
    let expected = [
        (floor, 738),
        (ch2, 910),
        (transient, 5),
        (floor, 1005),
        (ch32, 1010),
        (duplicate, 275),
    ];
    let mut observed: Vec<([u8; 32], usize)> = Vec::new();
    for bytes in captured_reports("ch2_ch32_meters.pcap", 0x82) {
        let report: Report = bytes.try_into().unwrap();
        if let Incoming::Status { meters, .. } = decode_report(&report).unwrap() {
            let values = meters.inputs.map(|level| level.raw());
            if let Some((last, count)) = observed.last_mut()
                && *last == values
            {
                *count += 1;
            } else {
                observed.push((values, 1));
            }
        }
    }
    assert_eq!(observed, expected);
    assert_eq!(observed.iter().map(|(_, count)| count).sum::<usize>(), 3943);
}

#[test]
fn settings_and_oscillator_writes_match_complete_captured_reports() {
    use d8_engine::{DeviceSetting as S, Incoming, decode_report};
    let settings = captured_commands("settings.pcap");
    let mut expected: Vec<Vec<u8>> = (14..=20)
        .map(|v| {
            Command::device(S::MonitorTrim(v))
                .unwrap()
                .report()
                .to_vec()
        })
        .collect();
    expected.extend(
        [0, 20, 40, 70, 100].map(|v| Command::device(S::Brightness(v)).unwrap().report().to_vec()),
    );
    expected.extend(
        [96, 50, 20, 0].map(|v| Command::device(S::LineLevel(v)).unwrap().report().to_vec()),
    );
    // Last two capture operations are Line Out mute/unmute; no new GUI mute is requested.
    assert_eq!(&settings[..16], expected);
    for (name, bytes) in [
        (
            "osc1.pcap",
            vec![
                0x60, 0x20, 0x60, 0x61, 0x60, 0x61, 0x60, 0x70, 0x60, 0x50, 0x40, 0x50,
            ],
        ),
        (
            "osc2.pcap",
            vec![
                0xd0, 0x50, 0xd0, 0xd4, 0xd0, 0xd4, 0xd0, 0xf0, 0xe0, 0xd0, 0xc0, 0xd0,
            ],
        ),
    ] {
        assert_eq!(
            captured_commands(name),
            bytes
                .into_iter()
                .map(|v| Command::device(S::Oscillators(v))
                    .unwrap()
                    .report()
                    .to_vec())
                .collect::<Vec<_>>()
        );
    }
    let mut checked = 0;
    for name in ["settings.pcap", "osc1.pcap", "osc2.pcap"] {
        for bytes in captured_reports(name, 0x82) {
            let report: Report = bytes.try_into().unwrap();
            if let Incoming::Status { settings, .. } = decode_report(&report).unwrap() {
                assert_eq!(
                    [
                        settings.oscillators,
                        settings.monitor_trim,
                        settings.brightness,
                        settings.line_out
                    ],
                    [report[20], report[25], report[26], report[31]]
                );
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 23200);
}

#[test]
fn physical_preamp_levels_decode_independently_from_mixer_inputs_and_mirrors() {
    use d8_engine::{Incoming, MeterLevel, decode_report};
    for (name, channel, expected_reports, expected_zeros) in [
        ("preamp1_meters.pcap", 0, 2510, 330),
        ("preamp2_meters.pcap", 1, 2584, 50),
        ("preamp8_meters.pcap", 7, 2911, 50),
    ] {
        let mut reports = 0;
        let mut zeros = 0;
        for bytes in captured_reports(name, 0x82) {
            let report: Report = bytes.try_into().unwrap();
            if let Incoming::Status { meters, .. } = decode_report(&report).unwrap() {
                reports += 1;
                assert_eq!(meters.preamps.map(MeterLevel::raw), report[116..124]);
                assert_eq!(meters.preamps.map(MeterLevel::raw), report[192..200]);
                assert_eq!(meters.inputs, [MeterLevel::FLOOR; 32]);
                if meters.preamps[channel].raw() == 0 {
                    zeros += 1;
                }
            }
        }
        assert_eq!(reports, expected_reports);
        assert_eq!(zeros, expected_zeros);
    }
    // Deliberately disagreeing mirrors prove only the physical block is decoded.
    let mut wire = [0; 320];
    wire[0] = 0x73;
    wire[4..8].copy_from_slice(&320_u32.to_le_bytes());
    wire[116..124].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
    wire[192..200].fill(0);
    if let Incoming::Status { meters, .. } = decode_report(&wire).unwrap() {
        assert_eq!(
            meters.preamps.map(MeterLevel::raw),
            [1, 2, 3, 4, 5, 6, 7, 8]
        );
    } else {
        panic!("status");
    }
}

#[test]
fn adat_outputs_match_all_captured_writes_and_startup_restores_final_table() {
    use d8_engine::{Incoming, Query, decode_report};
    let captured = captured_commands("adat_routing.pcap");
    assert_eq!(captured.len(), 16);
    let first: Report = captured[0].clone().try_into().unwrap();
    let mut table = RoutingTable::from_report(&first).unwrap();
    let sources = [
        "preamp:1",
        "preamp:2",
        "preamp:8",
        "emu-mic:1",
        "emu-mic:2",
        "emu-mic:8",
        "computer-play:1",
        "computer-play:2",
        "computer-play:24",
        "adat:1",
        "adat:2",
        "adat:16",
        "spdif:1",
        "spdif:2",
        "mute",
        "oscillator:1",
    ];
    for (i, (source, bytes)) in sources.iter().zip(&captured).enumerate() {
        table
            .set_adat_source(i as u8 + 1, source.parse().unwrap())
            .unwrap();
        assert_eq!(Command::routing(table).report().as_slice(), bytes);
        assert_eq!(
            table.adat_source(i as u8 + 1).unwrap(),
            source.parse().unwrap()
        );
    }
    let query = Query::routing(6).unwrap();
    assert!(
        captured_commands("adat_routing_init.pcap")
            .contains(&Command::query(query).report().to_vec())
    );
    let replies: Vec<_> = captured_reports("adat_routing_init.pcap", 0x82)
        .into_iter()
        .filter_map(|bytes| {
            let report: Report = bytes.try_into().unwrap();
            match decode_report(&report).unwrap() {
                Incoming::Routing(t) if t.bank() == 6 => Some(t),
                _ => None,
            }
        })
        .collect();
    assert_eq!(replies, vec![table]);
    assert!(table.set_adat_source(0, "mute".parse().unwrap()).is_err());
    assert!(table.set_adat_source(17, "mute".parse().unwrap()).is_err());
    assert!(
        RoutingTable::new(8, [[0, 0]; 32])
            .unwrap()
            .adat_source(1)
            .is_err()
    );
    let mut engine = Engine::new(d8_engine::SimulatedTransport::default());
    engine.send(Command::routing(table)).unwrap();
    let snapshot = engine
        .synchronize(std::time::Duration::from_secs(1), |_, _, _| {})
        .unwrap();
    assert_eq!(snapshot.adat_routing, table);
}

#[test]
fn all_four_mix_meter_pairs_match_isolated_phases_and_stable_pan_holds() {
    use d8_engine::{Incoming, Output, decode_report};
    let writes = captured_commands("mixes_meters.pcap");
    assert_eq!(writes.len(), 825);
    for wire in writes {
        let state = MixerState::new(-i16::from(wire[20]), i16::from(wire[21]) - 32).unwrap();
        assert_eq!(
            Command::mixer(
                Mix::from_id(wire[18]).unwrap(),
                MixerSlot::new(4).unwrap(),
                state
            )
            .report()
            .as_slice(),
            wire
        );
    }
    let reports: Vec<Report> = captured_reports("mixes_meters.pcap", 0x82)
        .into_iter()
        .filter(|b| b[0] == 0x73)
        .map(|b| b.try_into().unwrap())
        .collect();
    assert_eq!(reports.len(), 8878);
    for report in &reports {
        let Incoming::Status { meters, .. } = decode_report(report).unwrap() else {
            panic!("status")
        };
        for (output, offset) in [
            (Output::Monitor1, 204),
            (Output::Monitor2, 206),
            (Output::Headphones1, 200),
            (Output::Headphones2, 202),
        ] {
            assert_eq!(
                meters.output(output).map(|m| m.raw()),
                [report[offset], report[offset + 1]]
            );
        }
    }
    for (pair, start, end, expected) in [
        (204, 859, 1051, [10, 10]),
        (204, 1282, 1312, [7, 24]),
        (204, 1655, 1683, [96, 7]),
        (204, 1934, 1970, [10, 9]),
        (204, 2015, 2087, [10, 10]),
        (204, 2316, 2521, [96, 96]),
        (206, 3237, 3359, [10, 10]),
        (206, 3643, 3678, [7, 96]),
        (206, 4049, 4098, [96, 7]),
        (206, 4454, 4575, [10, 10]),
        (206, 4800, 5005, [96, 96]),
        (200, 5430, 5538, [10, 10]),
        (200, 5709, 5811, [7, 96]),
        (200, 6048, 6170, [96, 7]),
        (200, 6379, 6483, [10, 9]),
        (200, 6527, 6624, [10, 10]),
        (200, 6787, 6992, [96, 96]),
        (202, 7338, 7410, [10, 10]),
        (202, 7605, 7717, [7, 96]),
        (202, 7975, 8090, [96, 7]),
        (202, 8258, 8370, [10, 9]),
        (202, 8608, 8813, [96, 96]),
    ] {
        for report in &reports[start..=end] {
            assert_eq!(&report[pair..pair + 2], &expected);
        }
    }
    for (pair, start, end) in [
        (204, 404, 2259),
        (206, 2916, 4743),
        (200, 5260, 6730),
        (202, 7182, 8551),
    ] {
        for report in &reports[start..=end] {
            for (offset, raw) in report.iter().enumerate().take(208).skip(200) {
                if offset != pair && offset != pair + 1 {
                    assert_eq!(*raw, 96);
                }
            }
        }
    }
}

#[test]
fn reamp_mode_and_sources_match_all_captured_writes_and_roundtrip_without_clobbering_trim() {
    use d8_engine::{DeviceSetting, Incoming, Monitor2Mode, decode_report};
    let writes = captured_commands("reamp.pcap");
    assert_eq!(writes.len(), 8);
    for (index, mode) in [
        (0, Monitor2Mode::Reamp),
        (1, Monitor2Mode::Monitor2),
        (2, Monitor2Mode::Reamp),
        (7, Monitor2Mode::Monitor2),
    ] {
        assert_eq!(
            Command::device(DeviceSetting::Monitor2Mode(mode))
                .unwrap()
                .report()
                .as_slice(),
            writes[index]
        );
    }
    let mut table = RoutingTable::from_report(&writes[3].clone().try_into().unwrap()).unwrap();
    for (index, channel, source) in [
        (3, 1, "preamp:3"),
        (4, 1, "preamp:4"),
        (5, 2, "preamp:3"),
        (6, 2, "preamp:4"),
    ] {
        table
            .set_reamp_source(channel, source.parse().unwrap())
            .unwrap();
        assert_eq!(Command::routing(table).report().as_slice(), writes[index]);
    }
    let mut modes = Vec::new();
    for bytes in captured_reports("reamp.pcap", 0x82) {
        let report = bytes.try_into().unwrap();
        if let Incoming::Status { settings, .. } = decode_report(&report).unwrap() {
            let mode = settings.monitor2_mode();
            if modes.last() != Some(&mode) {
                modes.push(mode);
            }
        }
    }
    assert_eq!(
        modes,
        vec![
            Monitor2Mode::Monitor2,
            Monitor2Mode::Reamp,
            Monitor2Mode::Monitor2,
            Monitor2Mode::Reamp,
            Monitor2Mode::Monitor2
        ]
    );
    let mut state = d8_engine::SimulatedTransport::default().snapshot();
    state.settings.monitor_trim = 0xa9;
    let mut engine = Engine::new(d8_engine::SimulatedTransport::from_snapshot(state));
    engine.send(Command::routing(table)).unwrap();
    engine
        .send(Command::device(DeviceSetting::Monitor2Mode(Monitor2Mode::Reamp)).unwrap())
        .unwrap();
    let snap = engine
        .synchronize(std::time::Duration::from_secs(1), |_, _, _| {})
        .unwrap();
    assert_eq!(snap.settings.monitor_trim, 0xa8);
    assert_eq!(snap.reamp_routing, table);
    engine
        .send(Command::device(DeviceSetting::MonitorTrim(19)).unwrap())
        .unwrap();
    let snap = engine
        .synchronize(std::time::Duration::from_secs(1), |_, _, _| {})
        .unwrap();
    assert_eq!(snap.settings.monitor_trim, 0xa4);
    assert_eq!(snap.settings.monitor2_mode(), Monitor2Mode::Reamp);
}

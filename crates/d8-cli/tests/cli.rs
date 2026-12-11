use serde_json::Value;
use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_d8ctl"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn auraverb_send_cli_validates_and_previews_only_preservation_queries() {
    let output = run(&[
        "--dry-run",
        "--json",
        "--device",
        "/does/not/exist",
        "aura-send",
        "32",
        "-96",
    ]);
    assert!(output.status.success());
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["commands"].as_array().unwrap().len(), 14);
    assert!(
        result["commands"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["report_hex"].as_str().unwrap().starts_with("74"))
    );
    assert_eq!(result["commands"][0]["device_confirmed"], false);
    for pan in ["-30", "0", "30", "-31", "31"] {
        let output = run(&[
            "--dry-run",
            "--json",
            "--device",
            "/does/not/exist",
            "aura-send",
            "1",
            "-20",
            "--pan",
            pan,
        ]);
        let valid = pan.parse::<i16>().unwrap().abs() <= 30;
        assert_eq!(output.status.success(), valid);
        if valid {
            let result: Value = serde_json::from_slice(&output.stdout).unwrap();
            assert!(
                result["commands"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|c| c["report_hex"].as_str().unwrap().starts_with("74"))
            );
        }
    }
    for values in [["0", "-30"], ["1", "-97"], ["33", "-20"]] {
        let output = run(&[
            "--device",
            "/does/not/exist",
            "aura-send",
            values[0],
            values[1],
        ]);
        assert!(!output.status.success());
        assert!(!String::from_utf8_lossy(&output.stderr).contains("cannot open"));
    }
}

#[test]
fn phantom_cli_encodes_only_explicit_boolean_sets_without_device_access() {
    for (channel, power, byte) in [("1", "on", "00"), ("8", "off", "07"), ("all", "on", "00")] {
        let output = run(&[
            "--dry-run",
            "--json",
            "--device",
            "/does/not/exist",
            "phantom",
            channel,
            power,
        ]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let v: Value = serde_json::from_slice(&output.stdout).unwrap();
        let commands = v["commands"].as_array().unwrap();
        assert_eq!(commands.len(), if channel == "all" { 8 } else { 1 });
        for (index, command) in commands.iter().enumerate() {
            assert_eq!(command["parameter"], "phantom_power");
            assert_eq!(command["value"], power == "on");
            assert_eq!(command["device_confirmed"], false);
            let report = command["report_hex"].as_str().unwrap();
            let address = if channel == "all" {
                format!("{index:02x}")
            } else {
                byte.to_string()
            };
            let mut expected = vec![0u8; 320];
            expected[0] = 0x70;
            expected[4] = 0x13;
            expected[16] = 0x51;
            expected[17] = u8::from_str_radix(&address, 16).unwrap();
            expected[18] = u8::from(power == "on");
            assert_eq!(
                report,
                expected
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>()
            );
        }
    }
    for args in [
        ["phantom", "0", "on"],
        ["phantom", "9", "off"],
        ["phantom", "1", "toggle"],
        ["phantom", "1", "16"],
    ] {
        let output = run(&["--device", "/does/not/exist", args[0], args[1], args[2]]);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&output.stderr).contains("No such file"));
    }
}

#[test]
fn all_mix_names_and_aliases_encode_the_right_id_and_complete_strip_state() {
    for (name, id, slug) in [
        ("mon1", 0, "monitor1"),
        ("mon2", 3, "monitor2"),
        ("hp1", 1, "headphones1"),
        ("hp2", 2, "headphones2"),
        ("headphone1", 1, "headphones1"),
        ("headphones2", 2, "headphones2"),
    ] {
        let output = run(&[
            "--dry-run",
            "--json",
            "--device",
            "/does/not/exist",
            "mixer",
            name,
            "32",
            "-20",
            "15",
            "--mute",
            "--solo",
        ]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let value: Value = serde_json::from_slice(&output.stdout).unwrap();
        let command = &value["commands"][0];
        assert_eq!(command["mix"], slug);
        assert_eq!(
            &command["report_hex"].as_str().unwrap()[32..44],
            format!("d404{id:02x}2014ef")
        );
    }
}

#[test]
fn phase_and_sample_rate_cli_validate_without_device_access() {
    for (args, body) in [
        (["phase", "8", "on"], "520701"),
        (["phase", "1", "off"], "520000"),
    ] {
        let output = run(&[
            "--dry-run",
            "--json",
            "--device",
            "/does/not/exist",
            args[0],
            args[1],
            args[2],
        ]);
        assert!(output.status.success());
        let v: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            &v["commands"][0]["report_hex"].as_str().unwrap()[32..38],
            body
        );
    }
    let output = run(&["--dry-run", "--json", "sample-rate", "192000"]);
    assert!(output.status.success());
    let v: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        &v["commands"][0]["report_hex"].as_str().unwrap()[32..36],
        "0306"
    );
    assert!(!run(&["--dry-run", "sample-rate", "12345"]).status.success());
}

#[test]
fn dry_run_encodes_negative_gain_without_opening_explicit_device() {
    let output = run(&[
        "--dry-run",
        "--json",
        "--device",
        "/does/not/exist",
        "gain",
        "2",
        "-12",
    ]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    let command = &value["commands"][0];
    assert_eq!(command["value"], -12);
    assert_eq!(command["status"], "preview");
    assert_eq!(command["device_confirmed"], false);
    let report = command["report_hex"].as_str().unwrap();
    assert_eq!(report.len(), 640);
    assert_eq!(&report[32..38], "5001f4");
}

#[test]
fn all_expands_to_eight_separate_channel_commands() {
    let output = run(&["gain", "all", "20", "--dry-run", "--json"]);
    assert!(output.status.success());
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    let commands = value["commands"].as_array().unwrap();
    assert_eq!(commands.len(), 8);
    for (index, command) in commands.iter().enumerate() {
        assert_eq!(command["channel"], index + 1);
        assert_eq!(command["value"], 20);
    }
}

#[test]
fn rejects_entire_invalid_batch_before_device_open_or_any_write() {
    let output = run(&[
        "--json",
        "--device",
        "/does/not/exist",
        "input",
        "all",
        "inst",
    ]);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let value: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert!(
        value["error"]
            .as_str()
            .unwrap()
            .contains("channels 1 and 2")
    );
    assert_eq!(value["completed"], serde_json::json!([]));
}

#[test]
fn validates_range_and_accepts_input_aliases() {
    for db in ["-13", "66"] {
        let output = run(&["--dry-run", "gain", "1", db]);
        assert!(!output.status.success());
    }
    for channel in ["0", "9", "bad"] {
        let output = run(&["--dry-run", "gain", channel, "0"]);
        assert!(!output.status.success());
    }
    let output = run(&["--dry-run", "--json", "input", "2", "hi-z"]);
    assert!(output.status.success());
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["commands"][0]["value"], "inst");
}

#[test]
fn mixer_cli_writes_complete_pair_and_supports_preview_without_device_access() {
    let output = run(&[
        "--dry-run",
        "--json",
        "--device",
        "/does/not/exist",
        "mixer",
        "monitor1",
        "32",
        "-20",
        "-15",
    ]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    let command = &value["commands"][0];
    assert_eq!(command["mix"], "monitor1");
    assert_eq!(command["slot"], 32);
    assert_eq!(
        command["value"],
        serde_json::json!({"volume_db": -20, "pan": -15, "mute": false, "solo": false})
    );
    assert_eq!(command["device_confirmed"], false);
    let report = command["report_hex"].as_str().unwrap();
    assert_eq!(report.len(), 640);
    assert_eq!(&report[8..10], "16");
    assert_eq!(&report[32..44], "d40400201411");
}

#[test]
fn invalid_mixer_values_fail_before_opening_device_and_pair_is_required() {
    for (slot, volume, pan) in [
        ("0", "-20", "0"),
        ("33", "-20", "0"),
        ("1", "-91", "0"),
        ("1", "1", "0"),
        ("1", "-20", "-31"),
        ("1", "-20", "31"),
    ] {
        let output = run(&[
            "--json",
            "--device",
            "/does/not/exist",
            "mixer",
            "mon1",
            slot,
            volume,
            pan,
        ]);
        assert!(!output.status.success());
        let error: Value = serde_json::from_slice(&output.stderr).unwrap();
        assert!(!error["error"].as_str().unwrap().contains("cannot resolve"));
        assert_eq!(error["completed"], serde_json::json!([]));
    }
    assert!(
        !run(&["--dry-run", "mixer", "unknown", "1", "-20", "0"])
            .status
            .success()
    );
    assert!(
        !run(&["--dry-run", "mixer", "monitor1", "1", "-20"])
            .status
            .success()
    );
}

#[test]
fn source_cli_preserves_tables_and_dry_run_does_not_open_hardware_or_save() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../routing-captured.d8routes");
    let original = std::fs::read(&path).unwrap();
    for (slot, source, banks, entry, expected) in [
        ("1", "emu-mic:8", vec![8], 0, serde_json::json!([11, 7])),
        (
            "32",
            "computer-play:24",
            vec![9, 10, 11, 12],
            31,
            serde_json::json!([1, 23]),
        ),
    ] {
        let output = run(&[
            "--dry-run",
            "--json",
            "--device",
            "/does/not/exist",
            "source",
            slot,
            source,
            "--routing",
            path.to_str().unwrap(),
        ]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        let commands = result["commands"].as_array().unwrap();
        assert_eq!(commands.len(), banks.len());
        for (command, bank) in commands.iter().zip(banks) {
            assert_eq!(command["scope"], "shared");
            assert_eq!(command["bank"], bank);
            assert_eq!(command["entries"][entry], expected);
            assert_eq!(command["status"], "preview");
            assert_eq!(command["report_hex"].as_str().unwrap().len(), 640);
            if bank != 8 {
                assert_eq!(command["entries"][0], serde_json::json!([4, 0]));
            }
        }
    }
    assert_eq!(std::fs::read(path).unwrap(), original);
}

#[test]
fn source_cli_rejects_invalid_sources_and_requires_a_complete_saved_layout() {
    for source in [
        "preamp:0",
        "preamp:9",
        "computer-play:25",
        "adat:17",
        "spdif:3",
        "oscillator:3",
        "other:1",
    ] {
        assert!(!run(&["--dry-run", "source", "1", source]).status.success());
    }
    let output = run(&[
        "--json",
        "--device",
        "/does/not/exist",
        "source",
        "32",
        "mute",
        "--routing",
        "/does/not/exist",
    ]);
    assert!(!output.status.success());
    let result: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert!(result["error"].as_str().unwrap().contains("routing layout"));
    assert_eq!(result["completed"], serde_json::json!([]));
}

#[test]
fn mixer_cli_flags_write_the_complete_state_without_device_access() {
    for (flags, expected, mute, solo) in [
        (vec!["--mute"], "5f", true, false),
        (vec!["--solo"], "9f", false, true),
        (vec!["--mute", "--solo"], "df", true, true),
    ] {
        let mut args = vec![
            "--dry-run",
            "--json",
            "--device",
            "/does/not/exist",
            "mixer",
            "mon1",
            "1",
            "-90",
            "-1",
        ];
        args.extend(flags);
        let output = run(&args);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let value: Value = serde_json::from_slice(&output.stdout).unwrap();
        let command = &value["commands"][0];
        assert_eq!(command["value"]["mute"], mute);
        assert_eq!(command["value"]["solo"], solo);
        assert_eq!(&command["report_hex"].as_str().unwrap()[42..44], expected);
    }
}

#[test]
fn status_dry_run_prints_only_fourteen_read_queries_without_opening_device_or_saving() {
    let path =
        std::env::temp_dir().join(format!("d8-status-preview-{}.d8routes", std::process::id()));
    assert!(!path.exists());
    let output = run(&[
        "--dry-run",
        "--json",
        "--device",
        "/does/not/exist",
        "status",
        "--routing",
        path.to_str().unwrap(),
    ]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    let commands = value["commands"].as_array().unwrap();
    assert_eq!(commands.len(), 14);
    for command in commands {
        assert_eq!(command["parameter"], "query");
        assert_eq!(&command["report_hex"].as_str().unwrap()[..2], "74");
        assert_eq!(command["status"], "preview");
    }
    assert!(!path.exists());
    assert!(
        value.get("state").is_none(),
        "dry-run must not invent observed device state"
    );
}

#[test]
fn monitor2_mode_cli_encodes_both_modes_and_rejects_unknown_before_device_access() {
    for (mode, body) in [("reamp", "2100"), ("monitor2", "2101")] {
        let output = run(&[
            "--dry-run",
            "--json",
            "--device",
            "/does/not/exist",
            "monitor2-mode",
            mode,
        ]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        let commands = result["commands"].as_array().unwrap();
        assert_eq!(commands.len(), 1);
        let hex = commands[0]["report_hex"].as_str().unwrap();
        assert_eq!(&hex[32..36], body);
        assert_eq!(hex.len(), 640);
    }
    assert!(
        !run(&["--device", "/does/not/exist", "monitor2-mode", "invalid"])
            .status
            .success()
    );
}

#[test]
fn aura_parameter_edits_validate_before_device_access_and_dry_run_never_invents_a_baseline() {
    for args in [
        vec!["--dry-run", "--json", "aura-param", "richness", "50"],
        vec![
            "--dry-run",
            "--json",
            "aura-return",
            "monitor2",
            "-30",
            "--mute",
            "on",
        ],
    ] {
        let out = run(&args);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let value: Value = serde_json::from_slice(&out.stdout).unwrap();
        let commands = value["commands"].as_array().unwrap();
        assert_eq!(commands.len(), 14);
        assert!(commands.iter().all(|c| c["parameter"] == "query"));
    }
    let out = run(&[
        "--device",
        "/does/not/exist",
        "aura-param",
        "predelay",
        "151",
    ]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("invalid AuraVerb"));
}

#!/usr/bin/env python3
"""Offline CH1 meter calibration and capture/Evidence assertions; no device I/O."""
import argparse
from collections import Counter
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "oscillators"))
from analyze_controls import read_capture, segments


def analyze(capture, evidence_directory):
    metadata, reports = read_capture(capture)
    outgoing = [r for r in reports if r["endpoint"] == 1]
    incoming = [r for r in reports if r["endpoint"] == 0x82]
    status = [r for r in incoming if r["payload"][0] == 0x73]
    expected_bodies = [bytes.fromhex(s) for s in [
        "0a80", "0ac0", "0a80", "0ab0", "0aa0", "0a90",
        "d40400010a02", "d40400010a3e", "d40400010a2a", "d4040001142a",
    ]]
    assert len(outgoing) == len(expected_bodies)
    for report, body in zip(outgoing, expected_bodies):
        expected = bytearray(320)
        expected[0] = 0x70
        expected[4] = 0x12 if len(body) == 2 else 0x16
        expected[16:16 + len(body)] = body
        assert report["payload"] == expected
    assert len(status) == 7466
    fixed = [i for i in range(16, 116) if i != 20]
    assert all(all(r["payload"][i] == status[0]["payload"][i] for i in fixed) for r in status)
    raw_segments = segments(status, list(range(200, 210)))
    expected_segments = [
        [96]*10,
        [33,33,43,43,13,13,23,23,0,96], [96]*10,
        [33,33,43,43,13,13,23,23,0,96],
        [51,51,61,61,31,31,41,41,18,96],
        [45,45,55,55,25,25,35,35,12,96],
        [39,39,49,49,19,19,29,29,6,96],
        [39,39,49,49,16,19,29,29,6,96],
        [39,39,49,49,16,96,29,29,6,96],
        [39,39,49,49,16,16,29,29,6,96],
        [39,39,49,49,96,16,29,29,6,96],
        [39,39,49,49,22,16,29,29,6,96],
        [39,39,49,49,22,18,29,29,6,96],
        [39,39,49,49,32,27,29,29,6,96],
    ]
    assert [s["values"] for s in raw_segments] == expected_segments
    config_segments = segments(status, [20])
    assert [s["values"][0] for s in config_segments] == [0xc0,0x80,0xc0,0x80,0xb0,0xa0,0x90]
    labels = ["OSC1 unmute, 0 dBFS", "OSC1 mute", "OSC1 unmute, 0 dBFS",
              "shared oscillator -18 dBFS", "shared oscillator -12 dBFS", "shared oscillator -6 dBFS",
              "Monitor1 CH1 pan -30, fader -10", "Monitor1 CH1 pan +30, fader -10",
              "Monitor1 CH1 pan +10, fader -10", "Monitor1 CH1 fader -20, pan +10"]
    settled_indices = [1,2,3,4,5,6,8,10,12,13]
    actions = []
    for index, (write, label, segment_index) in enumerate(zip(outgoing, labels, settled_indices)):
        next_write = outgoing[index+1]["time_us"] if index+1 < len(outgoing) else metadata["duration_us"]
        window = [r for r in status if write["time_us"] + 500000 <= r["time_us"] < next_write - 100000]
        expected = expected_segments[segment_index]
        assert window and all([r["payload"][i] for i in range(200,210)] == expected for r in window)
        segment = raw_segments[segment_index]
        actions.append({"action": label, "write_frame": write["frame"], "write_time_us": write["time_us"],
                        "report_hex": write["payload"].hex(), "settled_values_200_209": expected,
                        "settled_first_frame": segment["first_frame"],
                        "settled_delay_us": segment["first_time_us"] - write["time_us"],
                        "checked_settled_reports": len(window)})
    lookup = {r["frame"]: r["payload"].hex() for r in reports}
    evidence_ids, sampled = [], 0
    for suffix in ["out", "status"]:
        evidence = json.loads((evidence_directory / f"ch1_meters.{suffix}.rea.json").read_text())
        normalized = evidence["normalized_result"]
        assert normalized["artifact"]["sha256"] == metadata.get("original_sha256", metadata["sha256"])
        assert not normalized["output_window"]["has_more"] and not normalized["diagnostics"]
        for packet in normalized["packets"]:
            assert (packet.get("usbhid.data") or packet.get("usb.capdata"))[0].replace(":", "") == lookup[int(packet["frame.number"][0])]
            sampled += 1
        evidence_ids.append(evidence["evidence_id"])
    return {**metadata, "incoming_counts": dict(Counter(f'{r["payload"][0]:02x}' for r in incoming)),
            "status_reports_checked": len(status), "evidence_reports_checked": sampled,
            "meter_offsets": list(range(200,210)), "meter_segments": raw_segments,
            "oscillator_config_segments": config_segments, "actions": actions,
            "fixed_monitor1_master_db": -status[0]["payload"][28],
            "fixed_dim_flags": status[0]["payload"][69], "evidence_ids": evidence_ids,
            "derived": ["Monitor1 stereo bus meter left=73[204], right=73[205].",
                        "73[208] follows the OSC1 signal before CH1 fader/pan, calibrated at 0/-6/-12/-18 dBFS.",
                        "Observed raw scale is approximately negative dBFS, with 96 a floor/silence code.",
                        "L/R hard-pan assignments and the effect of changing CH1 fader are isolated."],
            "inferred": ["73[208] may be a dedicated OSC1/source meter rather than a logical CH1 field.",
                         "Other pairs200/201,202/203,206/207 plausibly map to Headphones1,Headphones2,Monitor2 from earlier fader settings; not independently isolated here.",
                         "Center readings are consistent with -3dB pan law; law was not selected in this capture.",
                         "The Mon1 pair is consistent with a bus tap before its fixed -62dB output master."],
            "unknown": ["Physical/source vs logical channel association of byte208",
                        "Other source meter layout and named stereo pairs", "Peak/RMS, clip and exact rounding semantics",
                        "Master/Dim tap verified by a controlled change", "Independent decay vs asynchronous updates behind 40ms mixed-side plateaus"],
            "app_source_changed": False, "hardware_access": False}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--capture", type=Path, default=Path("Captures/ch1_meters.pcap"))
    parser.add_argument("--evidence", type=Path, default=Path(__file__).parent)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    args.output.write_text(json.dumps(analyze(args.capture, args.evidence), indent=2) + "\n")

#!/usr/bin/env python3
"""Offline assertions and ledger for the labelled main-output capture; no USB I/O."""
import argparse
import hashlib
import json
from pathlib import Path
import struct
import sys
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from capture_archive import read_capture_bytes, capture_provenance


# IDs are observed independently for each command family, not positional enums.
OUTPUTS = [
    ("monitor1", 0, 2, 28),
    ("monitor2", 4, 4, 32),
    ("headphones1", 1, 0, 29),
    ("headphones2", 2, 1, 30),
]
STATE_OFFSETS = [28, 29, 30, 32, 69]


def analyze(path):
    data = read_capture_bytes(path)
    assert data[:4] == bytes.fromhex("d4c3b2a1"), "classic LE pcap required"
    assert struct.unpack_from("<I", data, 20)[0] == 249, "USBPcap required"
    provenance = capture_provenance(path, data)
    frame_offset = provenance.get("frame_number_offset", 0)
    position, ordinal, first_us = 24, frame_offset, provenance.get("original_time_origin_us")
    reports, families, writes, states = [], {}, [], []
    preamps = None
    fixed_settings = None
    while position < len(data):
        sec, usec, length, original = struct.unpack_from("<IIII", data, position)
        assert length == original, "truncated pcap record"
        position += 16
        packet = data[position:position + length]
        assert len(packet) == length
        position += length
        ordinal += 1
        timestamp = sec * 1_000_000 + usec
        if first_us is None:
            first_us = timestamp
        header = struct.unpack_from("<H", packet)[0]
        assert 27 <= header <= length
        payload, endpoint = packet[header:], packet[21]
        if not payload or endpoint not in (1, 0x82):
            continue
        assert len(payload) == 320 and packet[22] == 1
        assert struct.unpack_from("<I", packet, 23)[0] == 320
        assert struct.unpack_from("<I", packet, 10)[0] == 0, "USB error"
        report = {"frame": ordinal, "time_us": timestamp - first_us,
                  "endpoint": endpoint, "payload": payload}
        reports.append(report)
        if endpoint == 1:
            writes.append(report)
        else:
            family = f"{payload[0]:02x}"
            families[family] = families.get(family, 0) + 1
            if payload[0] == 0x73:
                assert payload[1:8] == bytes.fromhex("00000040010000")
                unaffected = bytes(payload[i] for i in range(16, 116) if i not in STATE_OFFSETS)
                if fixed_settings is None:
                    fixed_settings = unaffected
                assert unaffected == fixed_settings, "unrelated settings-region bytes changed"
                if preamps is None:
                    preamps = payload[33:49]
                assert payload[33:49] == preamps, "preamp state changed"
                values = [payload[i] for i in STATE_OFFSETS]
                if not states or values != states[-1]["values"]:
                    states.append({"frame": ordinal, "time_us": timestamp - first_us,
                                   "values": values, "report_hex": payload.hex(),
                                   "first_report_index": len(reports) - 1, "report_count": 0})
                states[-1]["last_frame"] = ordinal
                states[-1]["report_count"] += 1
    assert position == len(data)
    expected, actions = [], []
    for name, level_id, dim_id, offset in OUTPUTS:
        for parameter, opcode, target, values in [
            ("volume_db", 0x47, level_id, [96, 60, 30, 0]),
            ("mute", 0x48, level_id, [1, 0]),
            ("dim", 0x66, dim_id, [1, 0]),
        ]:
            for value in values:
                wire = bytearray(320)
                wire[0], wire[4] = 0x70, 0x13
                wire[16:19] = bytes([opcode, target, value])
                expected.append(bytes(wire))
                actions.append({"output": name, "parameter": parameter,
                                "value": -value if parameter == "volume_db" else bool(value),
                                "opcode": opcode, "target_id": target,
                                "status_offset": 69 if parameter == "dim" else offset})
    assert [r["payload"] for r in writes] == expected, "full 320-byte write mismatch"
    assert len(states) == 33, "unexpected state transitions"
    previous = states[0]["values"]
    ledger = []
    for index, (write, action, state) in enumerate(zip(writes, actions, states[1:])):
        expected_state = previous.copy()
        field = STATE_OFFSETS.index(action["status_offset"])
        if action["parameter"] == "volume_db":
            expected_state[field] = -action["value"]
        elif action["parameter"] == "mute":
            assert expected_state[field] & 0x7f == 0, "mute was only captured at 0 dB"
            expected_state[field] = 0x80 if action["value"] else 0
        else:
            bit = 1 << action["target_id"]
            expected_state[field] = (expected_state[field] & ~bit) | (bit if action["value"] else 0)
        assert state["values"] == expected_state, "unrelated output/flag changed"
        assert write["frame"] < state["frame"]
        if index + 1 < len(writes):
            assert state["frame"] < writes[index + 1]["frame"]
        ledger.append({**action, "write_frame": write["frame"],
                       "write_time_us": write["time_us"], "report_hex": write["payload"].hex(),
                       "status_frame": state["frame"], "status_time_us": state["time_us"],
                       "status_delay_us": state["time_us"] - write["time_us"],
                       "previous_state": previous, "observed_state": state["values"]})
        previous = expected_state
    return {
        "capture": str(path), "sha256": hashlib.sha256(data).hexdigest(),
        "bytes": len(data), "frames": ordinal-frame_offset, "duration_us": timestamp - first_us,
        **provenance,
        "truncated_records": 0, "out_reports": len(writes), "in_families": families,
        "checked_preamp_reports": families.get("73", 0),
        "state_offsets": STATE_OFFSETS, "state_segments": states, "actions": ledger,
        "output_mapping": [{"name": n, "volume_mute_id": v, "dim_id": d,
                            "volume_mute_status_offset": o, "dim_status_mask": 1 << d}
                           for n, v, d, o in OUTPUTS],
        "inferred": ["Intermediate whole-dB values use unsigned attenuation.",
                     "Mute is bit 0x80 and attenuation occupies low seven bits; nonzero-level mute was not exercised.",
                     "Dim masks combine independently; simultaneous Dim states were not exercised."],
        "unknown": ["Dim attenuation depth", "Monitor 2/Reamp mode",
                    "Stereo link behavior", "Other output IDs", "Physical output-control notifications"],
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("capture", type=Path)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    result = analyze(args.capture)
    rendered = json.dumps(result, indent=2) + "\n"
    if args.output:
        args.output.write_text(rendered)
    else:
        print(rendered, end="")

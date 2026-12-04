#!/usr/bin/env python3
"""Validate labelled oscillator/pan-law captures offline; never open a device."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import struct
import sys
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from capture_archive import read_capture_bytes, capture_provenance


def read_capture(path):
    data = read_capture_bytes(path)
    assert data[:4] == bytes.fromhex("d4c3b2a1")
    assert struct.unpack_from("<I", data, 20)[0] == 249
    provenance = capture_provenance(path, data)
    frame_offset = provenance.get("frame_number_offset", 0)
    position, frame, origin = 24, frame_offset, provenance.get("original_time_origin_us")
    reports = []
    while position < len(data):
        sec, usec, size, original = struct.unpack_from("<IIII", data, position)
        assert size == original, "truncated capture"
        position += 16
        packet = data[position:position + size]
        assert len(packet) == size
        position += size
        frame += 1
        timestamp = sec * 1000000 + usec
        if origin is None:
            origin = timestamp
        header = struct.unpack_from("<H", packet)[0]
        assert 27 <= header <= size
        payload, endpoint = packet[header:], packet[21]
        if payload and endpoint in (1, 0x82):
            assert len(payload) == 320 and packet[22] == 1
            assert struct.unpack_from("<I", packet, 10)[0] == 0
            reports.append({"frame": frame, "capture_frame": frame-frame_offset, "time_us": timestamp - origin,
                            "endpoint": endpoint, "payload": payload})
    assert position == len(data)
    return {"path": str(path), "sha256": hashlib.sha256(data).hexdigest(),
            "bytes": len(data), "frames": frame-frame_offset, "duration_us": timestamp - origin,
            **provenance,
            "truncated_records": 0}, reports


def segments(reports, offsets):
    result = []
    for report in reports:
        values = [report["payload"][i] for i in offsets]
        if not result or values != result[-1]["values"]:
            result.append({"first_frame": report["frame"], "first_time_us": report["time_us"],
                           "values": values, "report_count": 0})
        result[-1]["last_frame"] = report["frame"]
        result[-1]["report_count"] += 1
    return result


def decode_oscillator(raw):
    return {"raw": raw, "shared_level_dbfs": -6 * ((raw >> 4) & 3),
            "osc1_muted": bool(raw & 0x40), "osc2_muted": bool(raw & 0x80),
            "osc1_frequency_hz": 440 if raw & 1 else 1000,
            "osc2_frequency_hz": 440 if raw & 4 else 1000,
            "unknown_bits": raw & 0x0a}


def analyze(directory, evidence_directory):
    result = {"captures": {}, "confidence": {
        "observed": ["Pan-law opcode 0x24 and non-linear selector enum.",
                     "Oscillator opcode 0x0a writes a shared packed byte; status byte20 echoes its state.",
                     "OSC1 mute changes candidate meter bytes200..203,206..208; pan-law changes shift six of them."],
        "inferred": ["Candidate meter values may encode positive dB attenuation, with 96 a silence floor.",
                     "Bits1/3 of oscillator state are unknown; preserve them rather than assuming their purpose."],
        "unknown": ["Named meter channel assignments and precise scale/ballistics", "Peak/RMS and clip semantics",
                    "Pan-law state readback", "Pan-law response at intermediate pan positions"]}}
    for name in ["pan_law", "osc1", "osc2"]:
        metadata, reports = read_capture(directory / (name + ".pcap"))
        outgoing = [r for r in reports if r["endpoint"] == 1]
        incoming = [r for r in reports if r["endpoint"] == 0x82]
        status = [r for r in incoming if r["payload"][0] == 0x73]
        offsets = [200, 201, 202, 203, 206, 207] if name == "pan_law" else [20]
        states = segments(status, offsets)
        if name == "pan_law":
            values = [1, 3, 2, 0, 2]
            labels = [{"pan_law_db": db} for db in [-6, -4.5, -3, 0, -3]]
            opcode = 0x24
            assert all(r["payload"][16:116] == status[0]["payload"][16:116] for r in status)
            assert [s["values"] for s in states] == [[42,42,52,52,32,32], [48,48,58,58,38,38],
                  [47,47,57,57,37,37], [45,45,55,55,35,35], [42,42,52,52,32,32], [45,45,55,55,35,35]]
        else:
            values = ([0x60,0x20,0x60,0x61,0x60,0x61,0x60,0x70,0x60,0x50,0x40,0x50]
                      if name == "osc1" else [0xd0,0x50,0xd0,0xd4,0xd0,0xd4,0xd0,0xf0,0xe0,0xd0,0xc0,0xd0])
            oscillator = int(name[-1])
            labels = [{"oscillator": oscillator, "parameter": parameter, "value": value} for parameter, value in
                      [("mute", True),("mute", False),("mute", True),("frequency_hz",440),("frequency_hz",1000),
                       ("frequency_hz",440),("frequency_hz",1000),("shared_level_dbfs",-18),
                       ("shared_level_dbfs",-12),("shared_level_dbfs",-6),("shared_level_dbfs",0),("shared_level_dbfs",-6)]]
            opcode = 0x0a
            assert [s["values"][0] for s in states] == [status[0]["payload"][20]] + values
            untouched = [i for i in range(16, 116) if i != 20]
            assert all(all(r["payload"][i] == status[0]["payload"][i] for i in untouched) for r in status)
        assert len(outgoing) == len(values) and len(states) == len(values) + 1
        actions = []
        for i, (report, value, label) in enumerate(zip(outgoing, values, labels)):
            expected = bytearray(320)
            expected[0], expected[4], expected[16], expected[17] = 0x70, 0x12, opcode, value
            assert report["payload"] == expected, "full-report mismatch"
            next_state = states[i + 1]
            assert report["frame"] < next_state["first_frame"]
            if i + 1 < len(outgoing):
                assert next_state["first_frame"] < outgoing[i + 1]["frame"]
            action = {**label, "write_frame": report["frame"], "time_us": report["time_us"],
                      "report_hex": report["payload"].hex(), "next_segment_frame": next_state["first_frame"],
                      "next_segment_delay_us": next_state["first_time_us"] - report["time_us"]}
            if name != "pan_law":
                action["decoded_state"] = decode_oscillator(value)
            actions.append(action)
        # Independent TShark/REA samples must agree byte-for-byte with this raw parser.
        lookup = {r["frame"]: r["payload"].hex() for r in reports}
        evidence_ids = []
        for suffix in (["out", "status"] if name == "pan_law" else ["out", "status", "candidates"]):
            evidence = json.loads((evidence_directory / f"{name}.{suffix}.rea.json").read_text())
            normalized = evidence["normalized_result"]
            assert normalized["artifact"]["sha256"] == metadata.get("original_sha256", metadata["sha256"])
            assert not normalized["output_window"]["has_more"] and not normalized["diagnostics"]
            for packet in normalized["packets"]:
                payload = (packet.get("usbhid.data") or packet.get("usb.capdata"))[0].replace(":", "")
                assert payload == lookup[int(packet["frame.number"][0])]
            evidence_ids.append(evidence["evidence_id"])
        result["captures"][name] = {**metadata, "incoming_counts": dict(Counter(f'{r["payload"][0]:02x}' for r in incoming)),
                                    "state_offsets": offsets, "segments": states, "actions": actions,
                                    "evidence_ids": evidence_ids}
        if name != "pan_law":
            candidates = segments(status, [200, 201, 202, 203, 206, 207, 208, 209])
            result["captures"][name]["meter_candidate_offsets"] = [200, 201, 202, 203, 206, 207, 208, 209]
            result["captures"][name]["meter_candidate_segments"] = candidates
            result["captures"][name]["meter_caveat"] = "Brief five-report non-floor bursts occur even while the oscillator mute flags are set. Their cause and any audio significance are unknown."
            for action in actions:
                state = action["decoded_state"]
                parameter = action["parameter"]
                key = (f"osc{action['oscillator']}_muted" if parameter == "mute" else
                       f"osc{action['oscillator']}_frequency_hz" if parameter == "frequency_hz" else parameter)
                assert state[key] == action["value"]
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--captures", type=Path, default=Path("Captures"))
    parser.add_argument("--evidence", type=Path, default=Path(__file__).parent)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    args.output.write_text(json.dumps(analyze(args.captures, args.evidence), indent=2) + "\n")

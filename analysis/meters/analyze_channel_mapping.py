#!/usr/bin/env python3
"""Validate logical input-meter indexing from routing changes; no hardware I/O."""
import argparse
from collections import Counter
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "oscillators"))
from analyze_controls import read_capture, segments


def expected_route(bank, oscillator_slot):
    if bank == 8:
        entries = [[9, 0] if i < 8 else [0, 0] for i in range(32)]
        if oscillator_slot:
            entries[oscillator_slot - 1] = [10, 0]
    else:
        entries = [[4, i] if i < 8 else [1, i - 8] if i < 12 else [9, 0] for i in range(32)]
        entries[31] = [10, 0]
    report = bytearray(320)
    report[0], report[4] = 0x70, 0x53
    report[16:19] = bytes([0xd3, 0x41, bank])
    report[19:83] = bytes(value for pair in entries for value in pair)
    return bytes(report)


def analyze(path, evidence_directory):
    metadata, reports = read_capture(path)
    outgoing = [r for r in reports if r["endpoint"] == 1]
    incoming = [r for r in reports if r["endpoint"] == 0x82]
    assert all(r["payload"][1:8] == bytes.fromhex("00000040010000") for r in incoming)
    status = [r for r in incoming if r["payload"][0] == 0x73]
    expected = [expected_route(8, 2), expected_route(8, None)]
    expected.extend(expected_route(bank, 32) for bank in range(9, 13))
    expected.append(expected_route(8, 8))
    assert [r["payload"] for r in outgoing] == expected
    assert len(status) == 3943
    assert all(r["payload"][16:116] == status[0]["payload"][16:116] for r in status)
    assert status[0]["payload"][20] == 0x90, "OSC1 unmuted at -6 dBFS, OSC2 muted"
    input_segments = segments(status, list(range(208, 240)))
    expected_segments = []
    for active in [{}, {2: 6}, {2: 6, 4: 7}, {}, {32: 6}, {8: 6, 32: 6}]:
        expected_segments.append([active.get(channel, 96) for channel in range(1, 33)])
    assert [s["values"] for s in input_segments] == expected_segments
    assert sum(s["report_count"] for s in input_segments) == 3943
    assert all(r["payload"][208] == 96 for r in status), "CH1 remains unassigned"
    actions = []
    # Four logical actions; the CH32 action sends all four downstream routing banks.
    for label, first, last, active in [("CH2 assign OSC1", 0, 0, {2: 6}),
                                     ("CH2 unassign", 1, 1, {}),
                                     ("CH32 assign OSC1", 2, 5, {32: 6}),
                                     ("CH8 also assign OSC1", 6, 6, {8: 6, 32: 6})]:
        beginning = outgoing[first]["time_us"]
        complete = outgoing[last]["time_us"]
        end = outgoing[last+1]["time_us"] if last+1 < len(outgoing) else metadata["duration_us"]
        window = [r for r in status if complete + 500000 <= r["time_us"] < end - 100000]
        expected_values = [active.get(channel, 96) for channel in range(1, 33)]
        assert window and all(list(r["payload"][208:240]) == expected_values for r in window)
        settled = next(s for s in input_segments if s["first_time_us"] > complete and s["values"] == expected_values)
        actions.append({"action": label, "write_frames": [r["frame"] for r in outgoing[first:last+1]],
                        "first_write_time_us": beginning, "last_write_time_us": complete,
                        "settled_first_frame": settled["first_frame"],
                        "delay_from_last_write_us": settled["first_time_us"] - complete,
                        "settled_active_channels": active, "checked_settled_reports": len(window)})
    lookup = {r["frame"]: r["payload"].hex() for r in reports}
    evidence_ids, count = [], 0
    for suffix in ["out", "status"]:
        evidence = json.loads((evidence_directory / f"ch2_ch32_meters.{suffix}.rea.json").read_text())
        normalized = evidence["normalized_result"]
        assert normalized["artifact"]["sha256"] == metadata.get("original_sha256", metadata["sha256"])
        assert not normalized["output_window"]["has_more"] and not normalized["diagnostics"]
        for packet in normalized["packets"]:
            payload = (packet.get("usbhid.data") or packet.get("usb.capdata"))[0].replace(":", "")
            assert payload == lookup[int(packet["frame.number"][0])]
            count += 1
        evidence_ids.append(evidence["evidence_id"])
    return {**metadata, "incoming_counts": dict(Counter(f'{r["payload"][0]:02x}' for r in incoming)),
            "outgoing": [{"frame": r["frame"], "time_us": r["time_us"], "report_hex": r["payload"].hex()} for r in outgoing],
            "actions": actions, "input_meter_offsets": list(range(208,240)), "input_segments": input_segments,
            "bus_segments": segments(status, list(range(200,208))), "status_reports_checked": len(status),
            "evidence_reports_checked": count, "evidence_ids": evidence_ids,
            "derived": ["Logical channel n uses 73[207+n]; directly checked CH2, CH8, CH32 here and CH1 in the prior capture.",
                        "Byte208 stays at the floor while OSC1 is active on other channels, resolving the dedicated-OSC1 alternative.",
                        "CH8 and CH32 can simultaneously show -6 dBFS from the same source."],
            "inferred": ["The contiguous one-byte layout extends to the other channels in 1..32.",
                         "The same pre-fader input block serves the shared logical channels in all mixes."],
            "unknown": ["A five-report CH4 raw7 transient after CH2 unassignment; audio significance unknown.",
                        "Clip/overrange and exact ballistics", "Remaining named stereo pairs and master/Dim tap",
                        "Direct calibration using non-oscillator sources"],
            "app_source_changed": False, "hardware_access": False}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--capture", type=Path, default=Path("Captures/ch2_ch32_meters.pcap"))
    parser.add_argument("--evidence", type=Path, default=Path(__file__).parent)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    args.output.write_text(json.dumps(analyze(args.capture, args.evidence), indent=2) + "\n")

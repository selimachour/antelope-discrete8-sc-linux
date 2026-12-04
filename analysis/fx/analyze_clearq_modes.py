#!/usr/bin/env python3
"""Verify labelled ClearQ mode switches without hardware access."""
import json
from pathlib import Path
from analyze_clearq import encode_band, read_capture


def analyze():
    metadata, reports = read_capture(Path('Captures/clearQ_2.pcap'))
    outgoing = [r for r in reports if r['endpoint'] == 1]
    expected = [(0, 30, 4), (0, 30, 0), (0, 30, 4), (0, 30, 0),
                (4, 15000, 3), (4, 15000, 1), (4, 15000, 3), (4, 15000, 1)]
    assert len(outgoing) == len(expected)
    evidence = json.loads(Path('analysis/fx/clearq_2.out.rea.json').read_text())
    result = evidence['normalized_result']
    assert result['artifact']['sha256'] == metadata.get("original_sha256", metadata["sha256"])
    assert not result['output_window']['has_more'] and len(result['packets']) == 8
    rows = []
    for r, (band, frequency, mode), p in zip(outgoing, expected, result['packets']):
        assert r['payload'] == encode_band(0, band, frequency, 71, 0, mode)
        assert int(p['frame.number'][0]) == r['frame']
        assert (p.get('usbhid.data') or p.get('usb.capdata'))[0].replace(':', '') == r['payload'].hex()
        rows.append({'frame': r['frame'], 'time_us': r['time_us'], 'instance': 0,
                     'band_index': band, 'frequency_hz': frequency, 'q': .71,
                     'gain_db': 0, 'mode': mode, 'report_hex': r['payload'].hex()})
    return {**metadata, 'band_updates': rows,
            'modes': {'band_1': {'low_cut': 4, 'low_shelf': 0},
                      'band_5': {'high_cut': 3, 'high_shelf': 1}},
            'interpretation': 'Notes label band5 cut LC; high cut inferred from outer high-frequency band and stated highcut/highshelf layout.',
            'independent_out_evidence_id': evidence['evidence_id'],
            'readback_or_bypass_established': False, 'hardware_access': False}


if __name__ == '__main__':
    Path('analysis/fx/clearq_2.json').write_text(json.dumps(analyze(), indent=2) + '\n')

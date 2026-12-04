#!/usr/bin/env python3
"""Validate the labelled global-settings capture offline, with no device access."""
import argparse
from collections import Counter
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'oscillators'))
from analyze_controls import read_capture, segments


def analyze():
    meta, reports = read_capture(Path('Captures/settings.pcap'))
    outgoing = [r for r in reports if r['endpoint'] == 1]
    incoming = [r for r in reports if r['endpoint'] == 130]
    status = [r for r in incoming if r['payload'][0] == 115]
    states = segments(status, [25, 26, 31])
    assert len(outgoing) == 18 and len(states) == 19 and len(status) == 10678
    assert all(r['payload'][1:8] == bytes.fromhex('00000040010000') for r in incoming)
    expected = []
    for dbu in range(14, 21):
        r = bytearray(320); r[0] = 0x70; r[4] = 0x54
        r[16:21] = bytes([0xcb, 0x42, 0, 1, 20-dbu])
        expected.append((r, 'monitor_trim_dbu', dbu, 0, 4*(20-dbu)+1))
    for value in [0,20,40,70,100]:
        r = bytearray(320); r[0] = 0x70; r[4] = 0x12; r[16:18] = bytes([14,value])
        expected.append((r, 'brightness', value, 1, value))
    for value in [96,50,20,0,1,0]:
        mute = len(expected) >= 16
        r = bytearray(320); r[0] = 0x70; r[4] = 0x13; r[16:19] = bytes([0x48 if mute else 0x47,3,value])
        expected.append((r, 'line_out_mute' if mute else 'line_out_db', bool(value) if mute else -value, 2, value*128 if mute else value))
    actions = []
    previous = states[0]['values']
    for write, item, state in zip(outgoing, expected, states[1:]):
        report, parameter, value, index, raw = item
        assert write['payload'] == report
        next_values = previous.copy(); next_values[index] = raw
        assert next_values == state['values']
        assert state['first_time_us'] > write['time_us']
        actions.append({'parameter':parameter,'value':value,'write_frame':write['frame'],
                        'write_time_us':write['time_us'],'report_hex':report.hex(),
                        'status_frame':state['first_frame'],'delay_us':state['first_time_us']-write['time_us']})
        previous = next_values
    fixed = [i for i in range(16,116) if i not in [25,26,31]]
    assert all(all(r['payload'][i] == status[0]['payload'][i] for i in fixed) for r in status)
    lookup = {r['frame']:r['payload'].hex() for r in reports}
    evidence_ids = []
    for suffix in ['out','status']:
        evidence = json.loads((Path(__file__).parent / f'settings.{suffix}.rea.json').read_text())
        n = evidence['normalized_result']
        assert n['artifact']['sha256'] == meta.get("original_sha256", meta["sha256"]) and not n['output_window']['has_more'] and not n['diagnostics']
        for p in n['packets']:
            assert (p.get('usbhid.data') or p.get('usb.capdata'))[0].replace(':','') == lookup[int(p['frame.number'][0])]
        evidence_ids.append(evidence['evidence_id'])
    return {**meta,'incoming_counts':dict(Counter(f'{r["payload"][0]:02x}' for r in incoming)),
            'actions':actions,'status_offsets':[25,26,31],'status_segments':states,'evidence_ids':evidence_ids,
            'unknown':['Trim block fields18/19 and bytes21..83 semantics','Trim readback bits outside0x1c',
                       'Physical scope of Line Out control','Line Out nonzero-volume mute preservation','Talkback, latency and animation commands'],
            'app_source_changed':False,'hardware_access':False}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output',type=Path,required=True)
    args = parser.parse_args()
    args.output.write_text(json.dumps(analyze(),indent=2)+'\n')

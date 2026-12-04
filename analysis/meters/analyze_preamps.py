#!/usr/bin/env python3
"""Offline preamp meter analysis; reads captures, never opens hardware."""
from collections import Counter
import json
from pathlib import Path
import sys
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'oscillators'))
from analyze_controls import read_capture


def analyze(ch):
    metadata, reports = read_capture(Path(f'Captures/preamp{ch}_meters.pcap'))
    assert all(r['endpoint'] == 130 for r in reports), 'unexpected outgoing traffic'
    status = [r for r in reports if r['payload'][0] == 0x73]
    other = [r for r in reports if r['payload'][0] == 0x83]
    assert len(status) + len(other) == len(reports)
    varying = [i for i in range(320) if len({r['payload'][i] for r in status}) > 1]
    assert varying == [116,117,118,119,122,123,126,127,192,193,194,195,198,199]
    assert [i for i in range(320) if len({r['payload'][i] for r in other}) > 1] == [21]
    for r in status:
        b = r['payload']
        assert b[116:124] == b[192:200]
        assert b[126:128] == b[116:118]
        assert b[208:240] == bytes([96] * 32)
    offset = 115 + ch
    zero = [r for r in status if r['payload'][offset] == 0]
    assert zero
    assert all(r['payload'][21] == 0 for r in other if zero[0]['time_us'] <= r['time_us'] <= zero[-1]['time_us'])
    evidence = json.loads(Path(f'analysis/meters/preamp{ch}.status.rea.json').read_text())
    n = evidence['normalized_result']
    assert n['artifact']['sha256'] == metadata.get("original_sha256", metadata["sha256"]) and not n['output_window']['has_more']
    lookup = {r['frame']:r for r in status}
    assert len(n['packets']) == 5
    for p in n['packets']:
        raw = (p.get('usbhid.data') or p.get('usb.capdata'))[0].replace(':','')
        assert raw == lookup[int(p['frame.number'][0])]['payload'].hex()
    return {**metadata, 'preamp':ch, 'status_reports':len(status), 'other_reports':len(other),
            'outgoing_reports':0, 'primary_offset':offset, 'mirror_offset':191+ch,
            'status_varying_offsets':varying, 'other_varying_offsets':[21],
            'raw_range':[min(r['payload'][offset] for r in status),max(r['payload'][offset] for r in status)],
            'zero_reports':len(zero), 'first_zero_us':zero[0]['time_us'], 'last_zero_us':zero[-1]['time_us'],
            'other_byte21_counts':dict(Counter(r['payload'][21] for r in other)),
            'samples':[{'frame':r['frame'],'time_us':r['time_us'],'preamp_raw':list(r['payload'][116:124])} for r in status],
            'independent_evidence_id':evidence['evidence_id']}


if __name__ == '__main__':
    result={'captures':[analyze(ch) for ch in [1,2,8]],
            'observed':'Preamp1/2/8 at 116/117/123; identical mirrored bytes192/193/199. All eight block bytes mirror in every report.',
            'inferred':'Contiguous preamp3..7 addresses118..122 from endpoints/order; not individually excited.',
            'scale':'Lower means louder; zero coincides with reported clipping. Exact dBFS calibration unmeasured for this block.',
            'unknown':['Peak versus RMS and ballistics','Separate clip or overrange flag','Pre/post FX or gain tap'],
            'hardware_access':False}
    Path('analysis/meters/preamps.json').write_text(json.dumps(result,indent=2)+'\n')
    print([(c['preamp'],c['status_reports'],c['zero_reports']) for c in result['captures']])

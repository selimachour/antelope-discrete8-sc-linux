#!/usr/bin/env python3
"""Validate stepped loopback preamp meters offline; never access a device."""
from collections import Counter
import json
from pathlib import Path
import sys
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'oscillators'))
from analyze_controls import read_capture


def analyze(ch):
    meta, reports = read_capture(Path(f'Captures/preamp_{ch}_meters.pcap'))
    out = [r for r in reports if r['endpoint'] == 1]
    status = [r for r in reports if r['endpoint'] == 130 and r['payload'][0] == 0x73]
    other = [r for r in reports if r['endpoint'] == 130 and r['payload'][0] == 0x83]
    assert len(out) == (34 if ch == 1 else 6)
    assert len({r['payload'] for r in other}) == 1, '83 changed: reconsider clip assessment'
    for r in status:
        b = r['payload']
        assert b[116:124] == b[192:200]
        assert b[32+ch] == 30 and b[40+ch] == 0
    writes = []
    for r in out:
        b = r['payload'];e=bytearray(320);e[0]=0x70;e[4]=0x16;e[16:22]=b[16:22]
        assert b == e and b[16:20] == bytes.fromhex('d4 04 00 01')
        writes.append({'frame':r['frame'],'time_us':r['time_us'],'attenuation':b[20],
                       'pan_raw':b[21],'report_hex':b.hex()})
    windows = []
    starts = [0] + [r['time_us'] for r in out]
    ends = [r['time_us'] for r in out] + [meta['duration_us']]
    for i,(a,z) in enumerate(zip(starts,ends)):
        if z-a < 1000000:continue
        selected = [r for r in status if a+500000 <= r['time_us'] < z-200000]
        assert selected
        counts = Counter(r['payload'][115+ch] for r in selected)
        windows.append({'start_us':a,'end_us':z,'command':None if i==0 else writes[i-1],
                        'report_count':len(selected),'meter_counts':dict(counts),
                        'meter_mode':counts.most_common(1)[0][0],
                        'sample_frame':selected[len(selected)//2]['frame']})
    for attenuation in [32,20,10,0]:
        candidates = [w for w in windows if w['command'] and w['command']['attenuation']==attenuation and w['command']['pan_raw']==2]
        assert candidates and candidates[0]['meter_mode'] == attenuation
    e = json.loads(Path(f'analysis/meters/calibrated_preamp{ch}.rea.json').read_text());n=e['normalized_result']
    assert n['artifact']['sha256']== meta.get("original_sha256", meta["sha256"]) and not n['output_window']['has_more']
    lookup = {r['frame']:r['payload'].hex() for r in reports}
    assert len(n['packets']) == len(out)+len(windows)
    for p in n['packets']:
        assert (p.get('usbhid.data') or p.get('usb.capdata'))[0].replace(':','') == lookup[int(p['frame.number'][0])]
    return {**meta,'preamp':ch,'offset':115+ch,'mirror_offset':191+ch,'preamp_gain_db':30,'preamp_input_code':0,
            'out_reports':len(out),'status_reports':len(status),'other_reports':len(other),
            'writes':writes,'plateaus':windows,'other_report_constant':True,
            'status_nonmeter_varying_offsets':[i for i in range(116) if len({r['payload'][i] for r in status})>1],
            'independent_evidence_id':e['evidence_id']}


if __name__ == '__main__':
    result={'captures':[analyze(ch) for ch in [1,2,7]],
            'confirmed':'Approximately negative dBFS attenuation at 116+channel_index; channels1/2/7 independently excited, matching mirrored block.',
            'display_notes':'User observes empty at -61, first segment -60, quarter -32, half -20, three-quarter -10, maximum -1, clipping0. These are visual anchors, not an exact continuous transfer function.',
            'limitations':['Low-level command/meter discrepancies; no absolute analog calibration','No distinct hardware clip flag established','Peak/RMS, frequency dependence and ballistics remain unknown'],
            'hardware_access':False,'app_source_changed':False}
    Path('analysis/meters/calibrated_preamps.json').write_text(json.dumps(result,indent=2)+'\n')
    print('Validated 46 complete writes, 23 settled windows, 69 independent packet samples.')

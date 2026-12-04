#!/usr/bin/env python3
"""Verify Reamp mode/routing from recorded bytes without device access."""
from pathlib import Path
import json
import sys
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'oscillators'))
from analyze_controls import read_capture


def analyze():
    meta, reports = read_capture(Path('Captures/reamp.pcap'))
    outgoing = [r for r in reports if r['endpoint'] == 1]
    status = [r for r in reports if r['endpoint'] == 130 and r['payload'][0] == 0x73]
    assert len(outgoing) == 8 and len(status) == 4014
    actions = [('mode',0),('mode',1),('mode',0),('route',(2,1)),
               ('route',(3,1)),('route',(3,2)),('route',(3,3)),('mode',1)]
    ledger = []
    for i,(r,(kind,value)) in enumerate(zip(outgoing,actions)):
        expected = bytearray(320);expected[0] = 0x70
        if kind == 'mode':
            expected[4] = 0x12; expected[16:18] = bytes([0x21,value])
        else:
            expected[4] = 0x53;expected[16:23] = bytes([0xd3,0x41,4,0,value[0],0,value[1]])
        assert r['payload'] == expected
        end = outgoing[i+1]['time_us'] if i+1 < len(outgoing) else meta['duration_us']
        settled = [s for s in status if r['time_us']+150000 <= s['time_us'] < end-50000]
        assert settled
        mode = value if kind == 'mode' else 0
        assert all(s['payload'][25] == mode for s in settled)
        assert all(s['payload'][32] == (35 if mode else 24) for s in settled)
        ledger.append({'frame':r['frame'],'time_us':r['time_us'],'kind':kind,'value':value,
                       'report_hex':r['payload'].hex(),'settled_status_reports':len(settled),
                       'settled_status25':mode,'settled_status32':35 if mode else 24})
    lookup = {r['frame']:r['payload'].hex() for r in reports}
    ids = []
    for name,count in [('out',8),('status',4)]:
        e = json.loads(Path(f'analysis/reamp/{name}.rea.json').read_text());n=e['normalized_result']
        assert n['artifact']['sha256'] == meta.get("original_sha256", meta["sha256"]) and not n['output_window']['has_more']
        assert len(n['packets']) == count
        for p in n['packets']:
            assert (p.get('usbhid.data') or p.get('usb.capdata'))[0].replace(':','') == lookup[int(p['frame.number'][0])]
        ids.append(e['evidence_id'])
    return {**meta,'actions':ledger,'status_reports':len(status),'evidence_ids':ids,
            'mode_command':{'opcode':33,'reamp':0,'monitor2':1},
            'routing':{'bank':4,'left_entry':0,'right_entry':1,'preamp_group':0,'index_base':0},
            'unknown':['Other Reamp source groups','General meaning of unused bank04 entries','Analog gain/calibration and mode-dependent output-level behavior','General bitfield layout outside captured status25 values'],
            'hardware_access':False,'app_source_changed':False}


if __name__ == '__main__':
    Path('analysis/reamp/reamp.json').write_text(json.dumps(analyze(),indent=2)+'\n')
    print('Verified 8 full writes, settled mode status and 12 independent packet samples.')

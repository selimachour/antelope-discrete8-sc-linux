#!/usr/bin/env python3
"""Decode/verify the ClearQ capture offline, without device access."""
import argparse
from collections import Counter
import json
from pathlib import Path
import struct
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'oscillators'))
from analyze_controls import read_capture


def encode_band(instance, band, frequency_hz, q_raw, gain_raw, mode):
    if not (0 <= instance <= 255 and 0 <= band < 5 and 0 <= frequency_hz <= 65535
            and 0 <= q_raw <= 65535 and -32768 <= gain_raw <= 32767 and 0 <= mode <= 255):
        raise ValueError('wire field out of range')
    report = bytearray(320)
    report[0], report[4] = 0x70, 0x1c
    report[16:21] = bytes([0xd5, 0x0a, 1, instance, band])
    struct.pack_into('<HHhB', report, 21, frequency_hz, q_raw, gain_raw, mode)
    return bytes(report)


def analyze(path, evidence_path):
    metadata, reports = read_capture(path)
    outgoing = [r for r in reports if r['endpoint'] == 1]
    rows, chains, queries = [], [], []
    previous = {}
    for r in outgoing:
        b = r['payload']
        base = {'frame':r['frame'],'time_us':r['time_us'],'report_hex':b.hex()}
        if b[0] == 0x74:
            assert b[8] in (12,21)
            expected = bytearray(320); expected[0]=0x74;expected[4]=16
            expected[8:16]=b[8:16]
            assert b == expected
            queries.append({**base,'selector':int.from_bytes(b[8:12],'little'),'argument':int.from_bytes(b[12:16],'little')})
        elif b[16] == 0xd7:
            entries = [list(b[i:i+2]) for i in range(19,35,2)]
            expected=bytearray(320);expected[0]=0x70;expected[4]=0x23;expected[16:35]=b[16:35]
            assert b == expected and b[16:19] == bytes([0xd7,17,0])
            chains.append({**base,'entries':entries})
        else:
            assert b[16:19] == bytes([0xd5,10,1])
            freq,q,gain,mode = struct.unpack_from('<HHhB',b,21)
            fields={'instance':b[19],'band':b[20],'frequency_hz':freq,'q_raw':q,'gain_raw':gain,'mode':mode}
            assert encode_band(**fields) == b
            key=(b[19],b[20]);old=previous.get(key)
            changed=[] if old is None else [k for k in ['frequency_hz','q_raw','gain_raw','mode'] if old[k]!=fields[k]]
            rows.append({**base,**fields,'q':q/100,'gain_db':gain/100,'changed_fields':changed})
            previous[key]=fields
    assert len(outgoing)==549 and len(rows)==543 and len(chains)==2 and len(queries)==4
    assert chains[0]['entries'][:2]==[[1,0],[0,0]] and chains[1]['entries'][:3]==[[1,0],[1,1],[0,0]]
    ranges=[]
    for instance in [0,1]:
        for band in range(5):
            values=[r for r in rows if r['instance']==instance and r['band']==band]
            ranges.append({'instance':instance,'band':band,'reports':len(values),
                           **{k:{'minimum':min(r[k] for r in values),'maximum':max(r[k] for r in values),
                                 'observed_values':sorted({r[k] for r in values})} for k in ['frequency_hz','q_raw','gain_raw','mode']}})
    assert [(min(r['frequency_hz'] for r in rows if r['band']==b),max(r['frequency_hz'] for r in rows if r['band']==b)) for b in range(5)]==[(20,800),(20,800),(125,8000),(400,20000),(400,20000)]
    assert min(r['gain_raw'] for r in rows)==-2400 and max(r['gain_raw'] for r in rows)==1200
    for band in [1,2,3]:
        qs=[r['q_raw'] for r in rows if r['instance']==1 and r['band']==band]
        assert min(qs)==50 and max(qs)==1800
    # The first low-cut/shelf toggles in the labelled notes.
    low=[r for r in rows if r['instance']==0 and r['band']==0]
    modes=[]
    for r in low:
        if not modes or modes[-1]!=r['mode']:modes.append(r['mode'])
    assert modes==[4,0,4,0]
    evidence=json.loads(evidence_path.read_text());n=evidence['normalized_result']
    assert n['artifact']['sha256']== metadata.get("original_sha256", metadata["sha256"]) and not n['output_window']['has_more']
    lookup={r['frame']:r['payload'].hex() for r in outgoing}
    assert len(n['packets'])==549
    for p in n['packets']:
        assert (p.get('usbhid.data') or p.get('usb.capdata'))[0].replace(':','')==lookup[int(p['frame.number'][0])]
    return {**metadata,'incoming_counts':dict(Counter(f'{r["payload"][0]:02x}' for r in reports if r['endpoint']==130)),
            'queries':queries,'chains':chains,'band_updates':rows,'observed_ranges':ranges,
            'independent_out_evidence_id':evidence['evidence_id'],
            'confirmed':{'effect_type':1,'instance_tags':[0,1],'band_indices':[0,1,2,3,4],
                         'band1_modes':{'low_shelf':0,'low_cut':4},'middle_band_mode':2},
            'unknown':['Band5 mode01 semantic meaning: no labelled toggle','Other filter modes, bypass and output-gain commands',
                       'Parameter readback and safe instance allocation/reuse','FX output meter fields and exact audio filter curves'],
            'notes_corrections':['Captured band4/5 frequency reaches20000Hz, not2000Hz.',
                                 'Last three Q sweeps target human bands2,3,4, rather than repeating band3.'],
            'app_source_changed':False,'hardware_access':False}


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--capture',type=Path,default=Path('Captures/clearQ_1.pcap'))
    parser.add_argument('--evidence',type=Path,default=Path(__file__).with_name('clearq_1.out.rea.json'))
    parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args()
    args.output.write_text(json.dumps(analyze(args.capture,args.evidence),indent=2)+'\n')

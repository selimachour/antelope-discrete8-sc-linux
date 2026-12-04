#!/usr/bin/env python3
"""Check sibling-protocol leads against existing D8 captures; no device I/O.

The serializer below is independently expressed from documented wire rules.
No upstream implementation is imported or executed. Raw query names decoded
with sibling schemas are hypotheses, not new runtime command authority.
"""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import struct
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/'analysis/oscillators'))
from analyze_controls import read_capture


def serialize_setting(payload_id, body, ext2, ext3):
    assert 0 <= payload_id < 64 and 1 <= len(body) <= 255
    prefix = bytes([payload_id | ((len(body)-1) << 6)]) if len(body) <= 3 else bytes([payload_id | 0xc0, len(body)])
    logical = struct.pack('<4I', 0x70, 16+len(prefix)+len(body), ext2, ext3)+prefix+body
    assert len(logical) <= 320
    return logical.ljust(320, b'\x00')


def analyze():
    archive_manifest = json.loads((ROOT/'Captures/archives.json').read_text())
    command_shapes = Counter()
    checked = []
    reports_by_name = {}
    for entry in archive_manifest['captures']:
        name = entry['member']
        meta, reports = read_capture(ROOT/'Captures'/name)
        reports_by_name[name] = reports
        settings = [r for r in reports if r['endpoint'] == 1 and r['payload'][0] == 0x70]
        for report in settings:
            raw = report['payload']
            _, length, ext2, ext3 = struct.unpack_from('<4I', raw)
            assert (ext2,ext3) == (0,0)
            encoded = raw[16]
            mode, pid = encoded >> 6, encoded & 63
            if mode < 3:
                size, start = mode+1, 17
            else:
                size, start = raw[17], 18
                assert size >= 4
            assert length == start+size
            assert serialize_setting(pid, raw[start:start+size], ext2, ext3) == raw
            command_shapes[(length, encoded, pid, size)] += 1
        checked.append(dict(capture=name, cleaned_sha256=meta['sha256'],
                            original_sha256=meta['original_sha256'], setting_reports=len(settings)))
    startup = []
    for name in ['winapp_init.pcap', 'winapp_init_known.pcap', 'AuraVerb_init.pcap']:
        candidates = []
        for report in reports_by_name[name]:
            p = report['payload']
            if p[0] not in [0x74,0x75]:
                continue
            selector, index = struct.unpack_from('<2I', p, 8)
            if selector not in [7,10,11,18,21,23,24]:
                continue
            if selector == 11 and index != 0:
                continue
            item=dict(original_frame=report['frame'],cleaned_frame=report['capture_frame'],
                      family=f'{p[0]:02x}',selector=selector,index=index,
                      meaningful_length=struct.unpack_from('<I',p,4)[0])
            if p[0] == 0x75 and selector == 10:
                # Same leading config layout declared by D4; the rest is opaque.
                keys=['selector','room_size','color','predelay','density','early_ref_gain','late_ref_delay','richness','reverb_time','reverb_level','on']
                item['candidate_config']=dict(zip(keys,p[16:27]))
                assert item['candidate_config']['density']==100
            elif p[0] == 0x75 and selector == 23:
                item['candidate_return_records']=[dict(raw=v,attenuation=v&127,mute=bool(v&128)) for v in p[16:20]]
            elif p[0] == 0x75 and selector == 11:
                item['candidate_preamp_link_prefix']=list(p[16:20])
                assert all(v in [0,1] for v in p[16:20])
            elif p[0] == 0x75 and selector == 18:
                item['candidate_pan_law_enum']=p[16]
            elif selector == 7:
                item['effect_request_body_byte']=p[16]
                item['observed_reply_prefix']=p[16:25].hex() if p[0]==0x75 else None
            candidates.append(item)
        startup.append(dict(capture=name,observations=candidates,
                            status19_values=sorted({r['payload'][19] for r in reports_by_name[name] if r['payload'][0]==0x73})))
    clearq = []
    for r in reports_by_name['clearQ_1.pcap']:
        p=r['payload']
        if p[0]==0x75 and p[8] in [12,21]:
            start=16 if p[8]==12 else 18
            assert p[start]==1
            clearq.append(dict(original_frame=r['frame'],cleaned_frame=r['capture_frame'],
                               selector=p[8],type_id=p[start],candidate_available_count=p[start+1]))
    assert [r['candidate_available_count'] for r in clearq] == [16,16,15,15]
    return dict(hardware_access=False, app_changed=False,
                confidence='Whole-report framing independently verified on D8; sibling-derived field names remain candidates unless separately captured locally.',
                checked_capture_count=len(checked),setting_report_count=sum(command_shapes.values()),
                command_shapes=[dict(length=k[0],encoded_payload=k[1],payload_id=k[2],body_bytes=k[3],count=v) for k,v in sorted(command_shapes.items())],
                captures=checked,startup_candidates=startup,clearq_resource_counter_candidate=clearq)

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output',type=Path,default=Path(__file__).with_name('comparison.json'))
    args=parser.parse_args()
    result=analyze()
    args.output.write_text(json.dumps(result,indent=2)+'\n')
    print(f"Verified {result['setting_report_count']} complete setting reports from {result['checked_capture_count']} captures; saved readback candidates without device access.")

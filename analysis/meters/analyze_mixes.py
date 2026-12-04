#!/usr/bin/env python3
"""Validate continuous four-mix meter capture using isolated phases and stable holds."""
from pathlib import Path
from collections import Counter
import json
import sys
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'oscillators'))
from analyze_controls import read_capture


def analyze():
    metadata,reports=read_capture(Path('Captures/mixes_meters.pcap'))
    outgoing=[r for r in reports if r['endpoint']==1]
    status=[r for r in reports if r['endpoint']==130 and r['payload'][0]==0x73]
    assert len(outgoing)==825 and len(status)==8878
    for r in outgoing:
        b=r['payload'];expected=bytearray(320);expected[0]=0x70;expected[4]=0x16;expected[16:22]=b[16:22]
        assert b==expected and b[16:18]==bytes([0xd4,4]) and b[18]<4 and b[19]==4
        assert b[20]<=90 and 2<=b[21]<=62
    assert all([r['payload'][i] for i in [20,28,29,30,32,69,211]]==[144,47,50,49,35,0,7] for r in status)
    phases=[];holds=[]
    for mix,pair,count in [(0,204,196),(3,206,210),(1,200,210),(2,202,209)]:
        commands=[r for r in outgoing if r['payload'][18]==mix];assert len(commands)==count
        lo=commands[0]['time_us'];hi=commands[-1]['time_us']
        isolated=[(i,r) for i,r in enumerate(status) if lo+500000<r['time_us']<hi-200000]
        assert isolated and all(all(r['payload'][j]==96 for j in range(200,208) if j not in [pair,pair+1]) for i,r in isolated)
        phases.append({'mix_id':mix,'left_offset':pair,'right_offset':pair+1,'outgoing_reports':count,'first_us':lo,'last_us':hi,'isolated_first_index':isolated[0][0],'isolated_last_index':isolated[-1][0]})
        for n,command in enumerate(commands):
            end=commands[n+1]['time_us'] if n+1<len(commands) else hi+2000000
            if end-command['time_us']<=500000:continue
            window=[(i,r) for i,r in enumerate(status) if command['time_us']+250000<=r['time_us']<end-100000]
            attenuation=command['payload'][20];pan=command['payload'][21]-32
            if attenuation>=83:expected=[96,96]
            else:
                assert attenuation==0
                expected={0:[10,10],1:[10,9],-25:[7,24],-30:[7,96],30:[96,7]}[pan]
            assert window and all(list(r['payload'][pair:pair+2])==expected for i,r in window)
            holds.append({'mix_id':mix,'pair_offset':pair,'write_frame':command['frame'],'attenuation':attenuation,'pan':pan,'first_status_index':window[0][0],'last_status_index':window[-1][0],'reports_checked':len(window),'raw_lr':expected})
    evidence=json.loads(Path('analysis/meters/mixes_meters.rea.json').read_text());n=evidence['normalized_result']
    assert n['artifact']['sha256']== metadata.get("original_sha256", metadata["sha256"]) and not n['output_window']['has_more'] and len(n['packets'])==845
    lookup={r['frame']:r['payload'].hex() for r in reports}
    for p in n['packets']:assert (p.get('usbhid.data') or p.get('usb.capdata'))[0].replace(':','')==lookup[int(p['frame.number'][0])]
    return {**metadata,'status_reports':len(status),'outgoing_reports':len(outgoing),'phases':phases,'holds':holds,
            'stable_reports_checked':sum(h['reports_checked'] for h in holds),'independent_evidence_id':evidence['evidence_id'],
            'notes':['Fader is CH4; Monitor1 leftward pan reaches -25, not -30.','Headphones2 returns to +1, not exact center.','Raw input211 remains7; bus center10 and hard side7, consistent with existing approximate negative-dB scale and center loss.','Master/Dim not moved: physical post-master tap and exact ballistics remain unmeasured.'],'hardware_access':False}

if __name__=='__main__':
    result=analyze();Path('analysis/meters/mixes_meters.json').write_text(json.dumps(result,indent=2)+'\n')
    print(f"Validated 825 writes, {len(result['holds'])} stable holds, {result['stable_reports_checked']} held reports, four isolated phases, 845 independent packets.")

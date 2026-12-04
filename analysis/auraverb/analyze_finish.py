#!/usr/bin/env python3
"""Validate completed AuraVerb capture and independent packet evidence offline."""
import json,sys
from pathlib import Path
from collections import Counter
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'oscillators'))
from analyze_controls import read_capture

def analyze():
    meta,rs=read_capture(Path('Captures/auraverb_finish.pcap'))
    out=[r for r in rs if r['endpoint']==1 and r['payload'][0]==0x70]
    configs=[r for r in out if r['payload'][16]==218]
    returns=[r for r in out if r['payload'][16]==104]
    assert len(configs)==797 and len(returns)==689
    changed=[];previous=None
    for r in configs:
        p=r['payload'];expected=bytearray(320);expected[0]=112;expected[4]=29;expected[16:18]=bytes([218,11]);expected[18:29]=p[18:29];assert p==expected
        if previous is not None:
            delta=[i for i in range(18,29) if p[i]!=previous[i]]
            assert len(delta)==1 and delta[0] in [25,26,19,27]
            if not changed or changed[-1]['offset']!=delta[0]:changed.append(dict(offset=delta[0],frame=r['frame'],time_us=r['time_us']))
        previous=p
    assert [r['offset'] for r in changed]==[25,26,19,27]
    switches=[];lasts={};counts=Counter()
    for r in returns:
        p=r['payload'];expected=bytearray(320);expected[0]=112;expected[4]=19;expected[16:19]=p[16:19];assert p==expected
        i,v=p[17:19];assert i<4 and v&127<=90;counts[i]+=1
        if i in lasts and bool(lasts[i]&128)!=bool(v&128):switches.append(dict(index=i,frame=r['frame'],time_us=r['time_us'],mute=bool(v&128)))
        lasts[i]=v
    assert [lasts[i] for i in range(4)]==[0,90,0,90]
    assert switches[0]['index']==switches[-1]['index']==0 and switches[0]['mute'] and not switches[-1]['mute']
    final_config=[r for r in rs if r['payload'][0]==117 and r['payload'][8]==10 and r['frame']>configs[-1]['frame']]
    final_returns=[r for r in rs if r['payload'][0]==117 and r['payload'][8]==23 and r['frame']>returns[-1]['frame']]
    assert final_config and final_returns
    assert all(r['payload'][16:27]==configs[-1]['payload'][18:29] for r in final_config)
    assert all(list(r['payload'][16:20])==[lasts[i] for i in range(4)] for r in final_returns)
    e=json.loads(Path('analysis/auraverb/finish.rea.json').read_text());n=e['normalized_result']
    assert n['artifact']['sha256']==meta.get('original_sha256',meta['sha256']) and not n['output_window']['has_more']
    lookup={r['frame']:r['payload'].hex() for r in rs}
    for p in n['packets']:assert (p.get('usbhid.data') or p.get('usb.capdata'))[0].replace(':','')==lookup[int(p['frame.number'][0])]
    return dict(**meta,config_writes=797,return_writes=689,config_field_runs=changed,return_counts=dict(counts),mute_changes=switches,
                final_config=list(configs[-1]['payload'][18:29]),final_returns=[lasts[i] for i in range(4)],
                reopened_config_replies=len(final_config),reopened_return_replies=len(final_returns),independent_packets=len(n['packets']),
                config_ranges={str(i):[min(r['payload'][i] for r in configs),max(r['payload'][i] for r in configs)] for i in [19,25,26,27]},
                mistake='Monitor1 stayed muted while other returns were exercised; its unmute is the final return write, before console reopen.',hardware_access=False)
if __name__=='__main__':
    Path('analysis/auraverb/finish.json').write_text(json.dumps(analyze(),indent=2)+'\n');print('Verified 1486 full writes, reopened config/returns and 1640 independent packets.')

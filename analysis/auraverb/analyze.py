#!/usr/bin/env python3
"""Offline AuraVerb evidence ledger. Does not open hardware or generate settings."""
import json
from collections import Counter
from pathlib import Path
import sys
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'oscillators'))
from analyze_controls import read_capture

ROOT = Path(__file__).resolve().parents[2]

def analyze():
    captures = {}
    parsed = {}
    for name in ['sends', 'params', 'returns', 'init']:
        meta, reports = read_capture(ROOT / 'Captures' / ('AuraVerb_' + name + '.pcap'))
        meta['path'] = 'Captures/AuraVerb_' + name + '.pcap'
        parsed[name] = reports
        outgoing = [r for r in reports if r['endpoint'] == 1 and r['payload'][0] == 0x70]
        meta['setting_writes'] = len(outgoing)
        meta['report_families'] = dict(sorted(Counter(f"{r['endpoint']:02x}/{r['payload'][0]:02x}" for r in reports).items()))
        status = [r['payload'] for r in reports if r['payload'][0] == 0x73]
        meta['varying_status_setting_offsets_16_115'] = [i for i in range(16, 116) if len({p[i] for p in status}) > 1]
        captures[name] = meta
    sends = [r for r in parsed['sends'] if r['endpoint'] == 1]
    assert len(sends) == 419
    template = bytearray(320)
    template[0], template[4] = 0x70, 0x16
    template[16:19] = bytes([0xe9, 4, 0])
    for r in sends:
        p = r['payload']
        expected = template.copy()
        expected[19:22] = p[19:22]
        assert p == expected
        assert p[19] in [1, 2, 32] and p[20] <= 96 and 2 <= p[21] <= 62
    assert set(r['payload'][20] for r in sends) == set(range(97))
    assert set(r['payload'][21] for r in sends) == set(range(2, 63))
    params = [r for r in parsed['params'] if r['endpoint'] == 1]
    assert len(params) == 427
    initial = params[0]['payload']
    assert initial[16:29].hex() == 'da0b0001010164010101010201'
    changes = []
    previous = initial
    for r in params:
        p = r['payload']
        assert p[0] == 0x70 and p[4] == 0x1d and p[16:20] == bytes.fromhex('da0b0001')
        assert all(p[i] == initial[i] for i in range(320) if i not in [20, 21, 23, 24, 28])
        changed = [i for i in range(320) if p[i] != previous[i]]
        if changed:
            assert len(changed) == 1
            if not changes or changes[-1]['offset'] != changed[0]:
                changes.append(dict(offset=changed[0], first_frame=r['frame'], first_time_us=r['time_us']))
        previous = p
    assert [c['offset'] for c in changes] == [28, 20, 21, 23, 24]
    for name in ['params', 'returns']:
        assert not captures[name]['varying_status_setting_offsets_16_115']
        aux = [r['payload'] for r in parsed[name] if r['payload'][0] == 0x83]
        assert len(set(aux)) == 1
    assert captures['returns']['setting_writes'] == 0
    # The recorded 32 pairs start at18, matching the normal mixer reply layout.
    q = [r for r in parsed['init'] if r['payload'][0] == 0x74 and r['payload'][8] == 0x18]
    a = [r for r in parsed['init'] if r['payload'][0] == 0x75 and r['payload'][8] == 0x18]
    assert len(q) == len(a) == 1
    reply = a[0]['payload']
    pairs = [list(reply[18+2*i:20+2*i]) for i in range(32)]
    assert pairs == [[96, 32]]*8 + [[96, 2], [96, 62]]*12
    assert reply[16:18] == bytes([0, 32]) and not any(reply[82:])
    return dict(captures=captures,
        sends=dict(write_prefix_hex='e90400', slot_offset=19, attenuation_offset=20, pan_plus_32_offset=21,
                   attenuation_range=[0,96], pan_range=[-30,30], infinite_display_code=96,
                   directly_written_slots=[1,2,32], remaining_slots_inferred_from_order=True,
                   query_selector=24, query_argument=0, query_frame=q[0]['frame'], reply_frame=a[0]['frame'],
                   reply_pair_start=18, reply_pair_order=['attenuation','pan_plus_32'],
                   reply_pairs=pairs, readback_confidence='inferred from selector shape, byte ranges and 32-slot ordering; no known nonfloor startup send reference'),
        parameters=dict(command_prefix_hex='da0b0001', meaningful_length=29,
                        observed_fields={'20':'Color 0..100','21':'Predelay 0..150','23':'Early Reflection Gain 0..100','24':'Late Reflection Delay 0..150','28':'Reverb enabled 0/1'},
                        constant_unassigned_fields={'22':100,'25':1,'26':1,'27':2},
                        first_block=initial[16:29].hex(), last_block=params[-1]['payload'][16:29].hex(),
                        last_write_frame=params[-1]['frame'], last_write_time_us=params[-1]['time_us'],
                        changed_field_runs=changes,
                        missing_actions=['Richness','Reverb Time','Room Size','Reverb Level'],
                        readback='not established; whole-block writes disabled'),
        returns=dict(setting_writes=0, commands_and_readback='unknown; disabled'),
        limitations=['Screenshot is not a known-state reference for the startup capture.',
                     'Status settings and all 83 reports are constant during params/returns.',
                     'No inferred default parameter block or return opcode is safe to send.',
                     'Send replies are requested at startup/Refresh; no automatic subscription or echo established.'])

if __name__ == '__main__':
    result = analyze()
    (Path(__file__).parent / 'analysis.json').write_text(json.dumps(result, indent=2)+'\n')
    print('AuraVerb: 419 sends, 427 partial parameter writes, no return writes; startup pairs validated.')

#!/usr/bin/env python3
"""Verify the pinned local FX reference snapshot and index; no network or I/O to devices."""
import argparse
import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
REFERENCE = ROOT/'references/antelope-fx'


def verify():
    manifest=json.loads((REFERENCE/'manifest.json').read_text())
    index=json.loads((REFERENCE/'index.json').read_text())
    expected=set()
    total=0
    for entry in manifest['files']:
        path=(REFERENCE/entry['path']).resolve()
        assert path.is_relative_to((REFERENCE/'upstream').resolve()), entry['path']
        assert path not in expected, 'Duplicate manifest entry'
        expected.add(path)
        data=path.read_bytes()
        assert len(data)==entry['bytes'],path
        assert hashlib.sha256(data).hexdigest()==entry['sha256'],path
        assert hashlib.sha1(b'blob '+str(len(data)).encode()+b'\0'+data).hexdigest()==entry['git_blob_sha1'],path
        if path.suffix=='.json':
            json.loads(data)
        assert '/'+entry['commit']+'/' in entry['url']
        total+=len(data)
    actual={p.resolve() for p in (REFERENCE/'upstream').rglob('*') if p.is_file()}
    assert actual==expected, 'Unlisted or missing upstream reference files'
    profiles={(REFERENCE/e['path']).resolve() for e in index['profiles']}
    stored={(REFERENCE/'upstream/Antelope-Ctl/profiles/afx'/p.name).resolve() for p in (REFERENCE/'upstream/Antelope-Ctl/profiles/afx').glob('*.json')}
    assert profiles==stored and len(profiles)==len(index['profiles'])
    for entry in index['profiles']:
        source=json.loads((REFERENCE/entry['path']).read_text())
        assert source['id']==entry['id'] and len(source.get('controls',[]))==entry['control_count']
        assert source.get('status')==entry['upstream_status']
        implementations=[dict(profile=i.get('profile'),type_id=i.get('type_id'),status=i.get('status')) for i in source.get('implementations',[])]
        assert implementations==entry['implementations']
    for path in ['Antelope-Ctl/LICENSE','Antelope-Ctl/profiles/LICENSE','AntelopeControl/LICENSE','AntelopeControl/THIRD_PARTY_NOTICES.md']:
        assert (REFERENCE/'upstream'/path).resolve() in expected
    return dict(verified_files=len(expected),fx_profiles=len(profiles),source_bytes=total,
                licenses_present=True,byte_identical_to_pinned_git_blobs=True,network_access=False,hardware_access=False)

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output',type=Path)
    args=parser.parse_args()
    result=verify()
    if args.output:
        args.output.write_text(json.dumps(result,indent=2)+'\n')
    print(json.dumps(result,indent=2))

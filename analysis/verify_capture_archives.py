#!/usr/bin/env python3
"""Verify every archive, optionally against the saved original-capture backup."""
import argparse
import json
from pathlib import Path
import zipfile
from clean_captures import clean, digest, records


def verify(backup=None):
    root = Path(__file__).resolve().parents[1]
    manifest = json.loads((root/'Captures/archives.json').read_text())
    assert manifest['format'] == 'one-cleaned-capture-per-zip'
    original_zip = zipfile.ZipFile(backup) if backup else None
    checked = []
    try:
        if original_zip:
            assert original_zip.testzip() is None
        for entry in manifest['captures']:
            archive = root/entry['archive']
            assert digest(archive.read_bytes()) == entry['archive_sha256']
            with zipfile.ZipFile(archive) as z:
                assert z.namelist() == [entry['member']] and z.testzip() is None
                data = z.read(entry['member'])
            assert len(data) == entry['cleaned_bytes'] and digest(data) == entry['cleaned_sha256']
            rows = list(records(data))
            assert len(rows) == entry['cleaned_frames']
            assert digest(b''.join(r for _,r,_ in rows)) == entry['retained_record_sha256']
            assert entry['original_frames'] - len(rows) == len(entry['removed_frames'])
            if original_zip:
                original = original_zip.read(entry['member'])
                assert digest(original) == entry['original_sha256'] and len(original) == entry['original_bytes']
                expected, info = clean(original)
                assert expected == data
                assert all(entry[k] == v for k,v in info.items())
            checked.append(entry['member'])
    finally:
        if original_zip:
            original_zip.close()
    return dict(archives=len(checked), exact_original_packet_record_comparison=bool(backup),
                cleaned_bytes=sum(e['cleaned_bytes'] for e in manifest['captures']),
                zip_bytes=sum(e['archive_bytes'] for e in manifest['captures']),
                removed_frames=sum(len(e['removed_frames']) for e in manifest['captures']),
                members=checked)

if __name__ == '__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--originals',type=Path)
    parser.add_argument('--output',type=Path)
    args=parser.parse_args()
    result=verify(args.originals)
    if args.output:
        args.output.write_text(json.dumps(result,indent=2)+'\n')
    print(json.dumps({k:v for k,v in result.items() if k!='members'},indent=2))

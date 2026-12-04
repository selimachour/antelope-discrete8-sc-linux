#!/usr/bin/env python3
"""Remove only the proven six-frame foreign-device prefix; archive all captures.

Without --apply this only audits. Originals are backed up before any replacement.
No interface reports, timestamps, URB metadata or unknown devices are discarded.
"""
import argparse
from collections import defaultdict
from datetime import datetime
import hashlib
import json
from pathlib import Path
import struct
import tempfile
import zipfile

SUFFIXES = {'.pcap', '.pcapng', '.cpap', '.cpapng'}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def records(data):
    if data[:4] != bytes.fromhex('d4c3b2a1') or struct.unpack_from('<I', data, 20)[0] != 249:
        raise ValueError('Expected classic little-endian USBPcap249, regardless of suffix')
    position = 24
    frame = 0
    while position < len(data):
        size, original = struct.unpack_from('<II', data, position+8)
        record = data[position:position+16+size]
        if size != original or len(record) != 16+size or size < 27:
            raise ValueError('Truncated or short USBPcap record')
        packet = record[16:]
        header = struct.unpack_from('<H', packet)[0]
        if not 27 <= header <= len(packet):
            raise ValueError('Invalid USBPcap header')
        frame += 1
        yield frame, record, packet
        position += len(record)
    if position != len(data):
        raise ValueError('Trailing partial record')


def clean(data):
    rows = list(records(data))
    identities = defaultdict(set)
    device_frames = defaultdict(list)
    for frame, record, packet in rows:
        address = struct.unpack_from('<HH', packet, 17)
        device_frames[address].append(frame)
        header = struct.unpack_from('<H', packet)[0]
        payload = packet[header:]
        if packet[21:23] == bytes([0x80, 2]) and len(payload) == 18 and payload[:2] == b'\x12\x01':
            identities[address].add(struct.unpack_from('<HH', payload, 8))
    remove = set()
    # This rule is intentionally specific: do not generalize unknown/non-target
    # traffic into noise, and do not rely on an address learned in another file.
    foreign = identities.get((1, 1)) == {(0x80ee, 0x0021)}
    target = identities.get((1, 2)) == {(0x23e5, 0xa2b4)}
    if foreign and target and device_frames[(1, 1)] == list(range(1, 7)):
        remove = set(range(1, 7))
    kept = [record for frame, record, packet in rows if frame not in remove]
    cleaned = data[:24] + b''.join(kept)
    # Prove that ALL retained records, including headers, payloads and timestamps,
    # are exactly equal and in the same order after writing the new capture.
    assert [r for _, r, _ in records(cleaned)] == kept
    assert cleaned[:24] == data[:24]
    original_sec, original_usec = struct.unpack_from('<II', rows[0][1])
    cleaned_sec, cleaned_usec = struct.unpack_from('<II', kept[0])
    original_origin = original_sec * 1000000 + original_usec
    cleaned_origin = cleaned_sec * 1000000 + cleaned_usec
    return cleaned, dict(original_frames=len(rows), cleaned_frames=len(kept),
        original_time_origin_us=original_origin, cleaned_time_origin_us=cleaned_origin,
        time_origin_shift_us=cleaned_origin-original_origin,
        removed_frames=sorted(remove), frame_number_offset=len(remove),
        removed_bytes=len(data)-len(cleaned),
        descriptor_identities=[dict(bus=k[0], device=k[1], usb_ids=[f'{v:04x}:{p:04x}' for v,p in sorted(ids)]) for k,ids in sorted(identities.items())],
        retained_record_sha256=digest(b''.join(kept)))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--apply', action='store_true')
    parser.add_argument('--delete-raw', action='store_true')
    args = parser.parse_args()
    if args.delete_raw and not args.apply:
        parser.error('--delete-raw requires --apply')
    root = Path(__file__).resolve().parents[1]
    folder = root / 'Captures'
    raw_paths = sorted(p for p in folder.iterdir() if p.suffix in SUFFIXES)
    if not raw_paths:
        print('No raw captures to process.')
        return
    prepared = []
    before_existing_zip_bytes = 0
    for path in raw_paths:
        data = path.read_bytes()
        archive = Path(str(path)+'.zip')
        if archive.exists():
            with zipfile.ZipFile(archive) as z:
                if z.namelist() != [path.name] or z.testzip() is not None or z.read(path.name) != data:
                    raise ValueError(f'Raw/archive mismatch: {path}; preserve both and review before cleaning')
            before_existing_zip_bytes += archive.stat().st_size
        cleaned, info = clean(data)
        prepared.append((path, data, cleaned, info))
    summary = dict(captures=len(prepared), original_bytes=sum(len(d) for _,d,_,_ in prepared),
                   cleaned_bytes=sum(len(c) for _,_,c,_ in prepared),
                   removed_frames=sum(len(i['removed_frames']) for _,_,_,i in prepared),
                   original_existing_archive_bytes=before_existing_zip_bytes)
    if not args.apply:
        print(json.dumps(summary, indent=2))
        return
    backup_dir = Path(tempfile.mkdtemp(prefix='d8-original-captures-'))
    backup = backup_dir / 'original-captures.zip'
    with zipfile.ZipFile(backup, 'w', compression=zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for path,data,_,_ in prepared:
            z.writestr(path.name, data)
        z.writestr('archives-before.json', (folder/'archives.json').read_bytes())
    with zipfile.ZipFile(backup) as z:
        assert z.testzip() is None
        for path,data,_,_ in prepared:
            assert z.read(path.name) == data
    entries = []
    for path,data,cleaned,info in prepared:
        archive = Path(str(path)+'.zip')
        temporary = archive.with_suffix('.zip.tmp')
        with zipfile.ZipFile(temporary, 'w', compression=zipfile.ZIP_DEFLATED, compresslevel=9) as z:
            z.writestr(path.name, cleaned)
        with zipfile.ZipFile(temporary) as z:
            assert z.namelist() == [path.name] and z.testzip() is None and z.read(path.name) == cleaned
        temporary.replace(archive)
        entries.append(dict(archive=str(archive.relative_to(root)), member=path.name,
            original_bytes=len(data), original_sha256=digest(data), cleaned_bytes=len(cleaned),
            cleaned_sha256=digest(cleaned), archive_bytes=archive.stat().st_size,
            archive_sha256=digest(archive.read_bytes()), **info))
    manifest = dict(format='one-cleaned-capture-per-zip',
        verification='CRC, exact cleaned member bytes and every retained original packet record',
        policy='Only original frames1..6 on bus1/device1 when its descriptor is exclusively80ee:0021, all its records are that prefix, and bus1/device2 is exclusively23e5:a2b4; otherwise retain everything.',
        frame_numbers='Historical analysis uses original frame ordinals. Cleaned Wireshark ordinal + frame_number_offset = original ordinal.',
        captures=entries)
    (folder/'archives.json').write_text(json.dumps(manifest,indent=2)+'\n')
    summary.update(cleaned_archive_bytes=sum(e['archive_bytes'] for e in entries), backup=str(backup),
                   backup_sha256=digest(backup.read_bytes()), deleted_raw=args.delete_raw)
    # Comparable compression: include the previously unarchived legacy files.
    with zipfile.ZipFile(backup) as z:
        summary['original_equivalent_zip_bytes'] = sum(z.getinfo(p.name).compress_size + 98 + 2*len(p.name) for p,_,_,_ in prepared)
    (root/'analysis/capture_cleanup/summary.json').write_text(json.dumps(summary,indent=2)+'\n')
    if args.delete_raw:
        for path,data,_,_ in prepared:
            assert path.read_bytes() == data, 'Source changed during cleanup; keep raw'
        for path,_,_,_ in prepared:
            path.unlink()
    print(json.dumps(summary,indent=2))

if __name__ == '__main__':
    main()

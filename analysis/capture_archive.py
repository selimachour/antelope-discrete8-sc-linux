"""Read capture ZIPs and expose explicit cleaned/original provenance."""
import hashlib
import json
from pathlib import Path
import zipfile


def read_capture_bytes(path):
    path = Path(path)
    # A newly supplied raw recording must never be hidden by an older sidecar.
    if path.suffix != ".zip" and path.exists():
        return path.read_bytes()
    archive = path if path.suffix == '.zip' else Path(str(path) + '.zip')
    if archive.exists():
        member = path.stem if path.suffix == '.zip' else path.name
        with zipfile.ZipFile(archive) as zipped:
            if zipped.namelist() != [member]:
                raise ValueError(f'Expected one capture member {member} in {archive}')
            return zipped.read(member)
    return path.read_bytes()


def capture_provenance(path, data):
    """The current digest describes cleaned bytes; original identity is lineage.

    Historical frame ordinals and relative times refer to the original capture.
    A cleaned Wireshark frame has the recorded ordinal offset subtracted.
    """
    path = Path(path)
    manifest = path.parent / 'archives.json'
    if not manifest.exists():
        return {}
    content = json.loads(manifest.read_text())
    if content.get('format') != 'one-cleaned-capture-per-zip':
        return {}
    name = path.stem if path.suffix == '.zip' else path.name
    entry = next((e for e in content['captures'] if e['member'] == name), None)
    if entry is None:
        return {}
    actual = hashlib.sha256(data).hexdigest()
    if actual != entry['cleaned_sha256']:
        if path.suffix != '.zip' and path.exists():
            return {}  # New raw import: no relationship to an older archive is assumed.
        raise ValueError(f'Cleaned member digest mismatch: {path}')
    return {key: entry[key] for key in [
        'original_sha256', 'original_bytes', 'original_frames',
        'frame_number_offset', 'original_time_origin_us', 'time_origin_shift_us',
    ]} | {'frame_reference': 'original capture ordinal; capture_frame is the cleaned ordinal',
         'time_reference': 'original capture time origin', 'digest_scope': 'cleaned capture member bytes'}

"""Read original capture bytes from a verified sidecar ZIP or a local raw file."""
from pathlib import Path
import zipfile


def read_capture_bytes(path):
    path = Path(path)
    archive = path if path.suffix == '.zip' else Path(str(path) + '.zip')
    if archive.exists():
        member = path.stem if path.suffix == '.zip' else path.name
        with zipfile.ZipFile(archive) as zipped:
            if zipped.namelist() != [member]:
                raise ValueError(f'Expected one capture member {member} in {archive}')
            return zipped.read(member)
    return path.read_bytes()

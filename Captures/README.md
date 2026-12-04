# Capture archives

Each `.pcap.zip` contains exactly one original `.pcap`, with its basename unchanged. `archives.json` records raw/archive sizes and SHA-256 hashes. Every archive was CRC-tested and its extracted bytes compared with the original before migration. Raw `.pcap` files remain locally available but are ignored by Git; do not commit them.

Rust capture tests require Python 3 and read ZIP fixtures directly. Python analysis uses `analysis/capture_archive.py`; a logical `Captures/name.pcap` path resolves to `Captures/name.pcap.zip` when present. Explicit ZIP paths work too. No extraction is required for these tests or analyzers. Original `.pcapng`, `.cpap` and `.cpapng` fixtures retain their existing paths.

Historical analysis ledgers/REA Evidence retain the original logical filename and uncompressed digest. Consult `archives.json` for the physical archive; these records were not rewritten to imply that a ZIP is itself a packet capture. For TShark/REA, extract the archive to a temporary directory first, for example `python3 -m zipfile -e Captures/clearQ_1.pcap.zip /tmp/d8-capture-review`.

Capture coverage is recorded in `analysis/capture_audit.json`. Presence of analysis does not imply every control, meter or parameter is decoded. `mixes_meters.pcap` is the remaining unreviewed recording in this snapshot.

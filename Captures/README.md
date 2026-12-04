# Capture archives

Only ZIP capture files are kept here. Each ZIP contains one capture under its original basename, including the historical `.cpap`, `.pcapng` and `.cpapng` suffixes. All57 current members are actually classic little-endian USBPcap249 files, regardless of suffix. Images, notes and the archive manifest remain alongside them.

The cleanup removes only original frames1…6 in56 recordings: all six records address bus1/device1, whose device descriptor identifies `80ee:0021`. The Antelope is independently identified as `23e5:a2b4` on bus1/device2. No Antelope packets, repeated status/meter reports, unknown traffic, empty URB records or timestamps are discarded. `preamp1.pcapng` has no foreign-device prefix and is unchanged. Every retained packet record and global header was verified byte-for-byte against the originals before raw files were deleted.

`archives.json` records original and cleaned member hashes/sizes, archive hashes, removed frame numbers, device identities and timing/ordinal mapping. Historical REA Evidence and analysis ledgers still describe original hashes/frame numbers. Do not treat them as Evidence obtained from the cleaned files. For the56 cleaned captures:

- Original frame number = cleaned Wireshark frame number +6.
- Original relative time = cleaned relative time + `time_origin_shift_us` from the manifest. Absolute packet timestamps are unchanged. Only the three startup captures have a nonzero time shift.

Python `analysis/capture_archive.py` reads ZIPs directly. The shared report parser emits historical `frame`, actual cleaned `capture_frame`, and explicit digest/time provenance; the current `sha256` always hashes the bytes actually read. A freshly supplied raw file takes precedence over a same-named older ZIP so new recordings cannot be silently hidden. Raw imports are ignored by Git and should be archived after review. Explicit ZIP paths always read that archive.

Rust capture tests use Python3's standard ZIP reader and require no extracted files. Runtime device control has no new dependency. Verify stored archives with `python3 analysis/verify_capture_archives.py`; optional `--originals /path/to/original-captures.zip` also proves exact original-record preservation. `analysis/capture_cleanup/` contains the inventory, independent TShark/REA identities and verification results. `analysis/clean_captures.py` audits raw imports by default; `--apply` makes a verified original backup and archives them, and `--delete-raw` additionally removes verified raw copies. A differing existing archive stops that importer for review rather than overwriting prior evidence.

For TShark/REA, extract to a temporary directory: `python3 -m zipfile -e Captures/clearQ_1.pcap.zip /tmp/d8-capture-review`. For original frame references, apply the manifest mapping. The cleanup changes file/frame identity, not any retained USB report bytes.

Coverage is recorded in `analysis/capture_audit.json`. Presence of analysis does not imply every control is decoded. AuraVerb parameter/return capture gaps remain open in Technical section33. This cleanup does not rewrite Git history or remove originals from older commits.

Update:58 archives now include `auraverb_finish.pcap.zip`; its config/return traffic and reopened readback complete the earlier AuraVerb gaps (Technical section36). The original57-file cleanup statistics above describe that earlier batch.

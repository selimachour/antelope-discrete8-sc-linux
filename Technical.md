<!-- Capture storage: .pcap fixtures are now stored as .pcap.zip; see Captures/README.md and archives.json. Logical capture names and raw hashes in this document identify archive members. -->

> Capture storage update: current ZIP members have only the proven foreign-device prefix removed. Historical hashes and frame numbers below refer to original recordings. Section34 and `Captures/archives.json` map them to cleaned archives; all retained Antelope packet bytes and absolute timestamps are unchanged.

# Discrete 8 Synergy Core — USB command reference

Last updated: 2026-12-05. Scope: USB device `23e5:a2b4`, using the recorded Windows control-panel traffic and the existing Linux controller. Thunderbolt is outside this investigation.

This is the technical reference for command encoding. [DEVELOPMENT.md](DEVELOPMENT.md) describes the Rust application, and [DEVELOPMENT.md](DEVELOPMENT.md#original-readme-historical-capture-and-setup-notes) preserves the original capture and Linux-access notes. For a concise introduction, see [TLDR.md](TLDR.md).

## How to use this document

For a new implementation, start with **section 11: Standalone implementation contract**. It provides discovery, framing, startup/readback sequencing, write recipes, routing rules and capture-free test vectors. Sections1–5,9,10 and12–34 contain detailed local byte layouts/evidence; section35 compares sibling sources and explicitly labels external candidates. Capture references are optional audit evidence; no capture is needed to implement the specified subset. Unknown features are explicitly marked and must not be guessed.

## Evidence and confidence

- **Observed:** bytes, packet lengths, endpoint addresses, frame numbers and successful USB transfer completions in saved captures.
- **Derived:** control meanings established by matching those bytes to the actions in `Captures/files.txt`, plus the author's clarification that channel-1 pan used the same sequence as channel-32 pan.
- **Inferred:** generalization to uncaptured channels or intermediate values, possible header-field meanings, and proposed application architecture.
- **Unknown:** remaining report fields, unverified hardware behavior, and sibling-only mappings not independently established on this device.

No new commands were sent to hardware during this analysis or implementation. The original README records that preamp-1 gain control was previously tested successfully from Linux. Monitor 1 mixer commands and shared mixer input-source routing are implemented in the Rust engine, CLI and GUI. Source routing is verified against all 57 source messages in the six routing recordings; preamp/input and mixer messages add another 68 golden comparisons (including 12 mute/solo writes). Four additional 48V writes are verified in section 13 and implemented in the engine, CLI and GUI. Live mixer operation has not yet been tested against hardware during this development session.

## 1. Transport and common framing

The existing device notes identify USB interface 3 as the vendor HID control interface. Linux exposes it through `/dev/hidraw*`; audio is handled separately by `snd-usb-audio`.

| Direction | Endpoint | Transfer | Observed payload size |
| --- | --- | --- | --- |
| Host → device | `0x01` | Interrupt OUT | 320 bytes per setting command |
| Device → host | `0x82` | Interrupt IN | 320 bytes per report |

These offsets refer to the HID payload, starting at zero. They exclude the pcap record and USBPcap headers. All supplied recordings use classic little-endian pcap with USBPcap link type 249, regardless of filename extension. Use the USBPcap header-length field to locate the HID payload; do not include its header in a device write.

Each captured action has one nonempty OUT submission and a separate zero-payload successful completion. Those are two capture records for one command, not two messages to replay. A successful USB completion establishes transfer success, not an independently decoded setting acknowledgement.

The existing working Python transport writes the captured 320-byte payload unchanged in a single `write`, without an extra leading report-ID byte. The Rust HID transport preserves that framing. A short write is an error; sending its remainder would create another HID report.

### Common header

| Offset | Preamp/input commands | Monitor 1 mixer commands |
| --- | --- | --- |
| 0 | `70` | `70` |
| 1–3 | Zero | Zero |
| 4–7 | `13 00 00 00` | `16 00 00 00` |
| 8–15 | Zero | Zero |
| 16 onward | Command-specific fields below | Command-specific fields below |

**Setting-message length:** bytes4–7 contain the little-endian logical SET length before zero-padding: `0x13 = 19` ends after the preamp value at18; `0x16 = 22` ends after mixer pan at21. Section35 independently reconstructs all2,783 captured SET reports using the sibling implementation’s generic payload-ID/size encoding. This establishes the length rule across our observed SET corpus. Incoming replies contain `40 01 00 00` (320); their length metadata must not be assumed to equal the request’s16. USB payloads remain320 bytes.

## 2. Preamp gain

| Offset | Meaning |
| --- | --- |
| 0 | `70` |
| 4 | `13` |
| 16 | `50` — gain control |
| 17 | Preamp channel minus one: channel 1 → `00`, channel 8 → `07` |
| 18 | Gain in dB, encoded as a signed 8-bit integer |
| All other bytes | Zero |

Encoding and decoding:

```text
wire_value = gain_db & 0xff
gain_db = wire_value if wire_value < 128 else wire_value - 256
```

| Gain | Byte 18 |
| --- | --- |
| −12 dB | `f4` |
| 0 dB | `00` |
| +20 dB | `14` |
| +40 dB | `28` |
| +65 dB | `41` |

All five values are captured on channels 1, 2 and 8, in `preamp1.pcapng`, `preamp2.pcapng` and `preamp8.pcapng`. Intermediate whole-dB values and other preamps use the inferred same encoding. The current controller enforces −12…+65 dB and channels 1…8. Fractional-dB behavior has not been investigated.

Example: channel 2 at +20 dB. Start with 320 zero bytes, then set:

```text
[0]=70  [4]=13  [16]=50  [17]=01  [18]=14
```

## 3. Preamp input selection

The framing and zero-based channel convention match preamp gain. Change byte 16 to `4f`, and use the input value at byte 18:

| Input | Byte 18 | Captured channels |
| --- | --- | --- |
| Microphone | `00` | 1, 2, 3, 8 |
| Line | `01` | 1, 2, 3, 8 |
| Instrument / Hi-Z | `02` | 1, 2 |

Example: channel 2, line input:

```text
[0]=70  [4]=13  [16]=4f  [17]=01  [18]=01
```

All remaining bytes are zero. Captures: `in1.cpapng`, `in2.cpapng`, `in3.cpapng`, `in8.cpapng`. The Rust engine currently restricts instrument mode to channels 1–2; the Python script permits other channels with a warning. Capture absence does not establish whether other hardware inputs support instrument mode.

## 4. Internal mixer — Monitor 1 strip state

The user identifies these captures as the internal mix named **Monitor 1**, with 32 fader slots. These are mixer slots, not necessarily physical analog input numbers. Their shared source routing is described in section 5. This command has not been identified as the master monitor-output volume command.

### Wire layout

All 37 captured Monitor 1 strip commands have this layout:

| Offset | Value / meaning | Confidence |
| --- | --- | --- |
| 0 | `70` | Observed |
| 4 | `16` | Observed; possible meaningful length 22 |
| 16 | `d4` | Fixed in all Monitor 1 recordings |
| 17 | `04` | Fixed in all Monitor 1 recordings |
| 18 | `00` | Fixed; role unknown |
| 19 | Mixer slot number directly: 1 → `01`, 2 → `02`, 32 → `20` | Derived for captured slots |
| 20 | Attenuation in dB: negative of the displayed volume | Derived |
| 21 | Bits 0–5: pan + 32; bit 6: mute; bit 7: solo | Derived |
| All other bytes | Zero | Observed across all 37 commands |

The exact Monitor1 prefix at16–18 is `d4 04 00`. The generic envelope in section35 now explains `d4` as payload ID20 plus extended-size bits, `04` as a four-byte body length, and `00` as the mix selector. They are not an independent16-bit command ID. Other mix IDs are given in section15.

**Do not assign byte 18 as a mix number yet.** It could be part of an address, selector or reserved field. Other tabs might change it, the `d4 04` bytes, or another part of the message. Monitor 1 alone cannot determine the addressing rule for Monitor 2, headphones or other mixes.

### Volume encoding

Unlike preamp gain, mixer volume is **unsigned attenuation**, not a signed negative dB byte:

```text
volume_byte = -volume_db
volume_db = -volume_byte
```

| Selected volume | Byte 20, hex | Decimal |
| --- | --- | --- |
| −90 dB | `5a` | 90 |
| −70 dB | `46` | 70 |
| −50 dB | `32` | 50 |
| −20 dB | `14` | 20 |
| 0 dB | `00` | 0 |

The same sequence occurs on slots 1, 2 and 32. The requested application range is −90…0 dB. Intermediate whole-dB values follow the inferred direct encoding, but only the five listed values have been captured. Whether −90 is implemented internally as finite attenuation, silence, or a special mute threshold is unknown.

### Pan encoding

Pan is **offset binary**, not a signed byte:

```text
pan_bits = pan_position + 32
pan_position = (packed_byte & 0x3f) - 32
```

| Selected pan | Byte 21, hex | Decimal |
| --- | --- | --- |
| −30 | `02` | 2 |
| −15 | `11` | 17 |
| 0, center | `20` | 32 |
| +15 | `2f` | 47 |
| +30 | `3e` | 62 |

This sequence is identical on slots 1 and 32. The user specifies −30…+30 in steps of 1. Values between the captured points follow the inferred offset rule. The low-six-bit values `00`, `01` and `3f` are outside the requested pan range. The high bits are mute/solo flags, not additional pan positions. The selectable pan-law command is now decoded in section 16. Its full audio curve and stereo-link behavior remain unmeasured.

### One message carries both values

There is no changing volume-versus-pan selector in these recordings. Both kinds of action use the same prefix and slot field, and every report includes both volume and pan:

- Slot-1 and slot-2 volume sweeps keep byte 21 at `20`, meaning centered pan.
- Slot-32 volume sweep keeps byte 21 at `3e`, meaning pan +30.
- Both pan sweeps keep byte 20 at `00`, meaning volume 0 dB.

The derived command is a **complete strip-state write containing volume, pan, mute and solo**. Editing any one must preserve the other three. Byte 20 zero requests 0 dB; zeroing the packed byte does not center pan.

### Mute and solo

The saved `files.txt` describes `mon1_mutes_solos.pcap` as mute on, mute off, solo on, solo off, repeated on channels 1, 2 and 32. The report prefix and volume stay unchanged. Mute toggles `0x40`; solo toggles `0x80` in byte 21:

```text
report[21] = (pan + 32) | (0x40 if mute else 0) | (0x80 if solo else 0)
mute = bool(report[21] & 0x40)
solo = bool(report[21] & 0x80)
pan = (report[21] & 0x3f) - 32
```

| Channel | Volume / pan preserved | Frames: mute, unmute, solo, unsolo | Byte 21 in that order |
| --- | --- | --- | --- |
| 1 | −90 dB / −1 | 1549, 3131, 4243, 5617 | `5f 1f 9f 1f` |
| 2 | 0 dB / 0 | 7127, 8663, 10015, 11173 | `60 20 a0 20` |
| 32 | 0 dB / +30 | 12905, 14293, 15735, 17049 | `7e 3e be 3e` |

The entire 18,082-frame capture was scanned; all 12 nonempty OUT reports are 320 bytes, with matching successful completions and no truncated records. The engine reproduces all 320 bytes of all 12 reports. SHA-256: `ba9bd71f7da16b4c4f012962d39e131768ab990c12c38050632be1ad28a126a9`. REA/TShark cross-check: `ev_181fbd3a4bcf6a3700fdddb00def6edc816341d8840620e7f2347727c658faf5`, filter `usb.endpoint_address == 0x01 && usb.data_len > 0`, no match limit.

Combining both flags by OR is inferred from their separate bits and covered by boundary tests; simultaneous mute+solo was not captured. Solo exclusivity across strips and the device's audible solo/mute interaction remain unverified. A per-mix strip mute is distinct from assigning the shared source MUTE.

### Examples

Monitor 1, slot 2, volume −20 dB, pan centered; matches `mon1ch02volume.cpap` frame 9117:

```text
[0]=70  [4]=16  [16]=d4  [17]=04  [18]=00
[19]=02  [20]=14  [21]=20
```

Monitor 1, slot 32, volume −70 dB, pan +30; matches `mon1ch32volume.cpap` frame 5929:

```text
[0]=70  [4]=16  [16]=d4  [17]=04  [18]=00
[19]=20  [20]=46  [21]=3e
```

Monitor 1, slot 1, volume 0 dB, pan −30; matches `mon1ch01pan.cpap` frame 2239:

```text
[0]=70  [4]=16  [16]=d4  [17]=04  [18]=00
[19]=01  [20]=00  [21]=02
```

All bytes omitted above are zero; transmit exactly 320 bytes.

### Offline encoder recipe

This reconstructs the observed Monitor 1 message only. It builds bytes and performs no I/O:

```python
def monitor1_strip_message(slot, volume_db, pan, mute=False, solo=False):
    if any(type(v) is not int for v in (slot, volume_db, pan)):
        raise ValueError("whole-number slot, volume and pan required")
    if not 1 <= slot <= 32:
        raise ValueError("slot must be 1..32")
    if not -90 <= volume_db <= 0:
        raise ValueError("volume must be -90..0 dB")
    if not -30 <= pan <= 30:
        raise ValueError("pan must be -30..30")
    if type(mute) is not bool or type(solo) is not bool:
        raise ValueError("mute and solo must be booleans")
    report = bytearray(320)
    report[0] = 0x70
    report[4] = 0x16
    packed = (pan + 32) | (int(mute) << 6) | (int(solo) << 7)
    report[16:22] = bytes((0xd4, 0x04, 0x00, slot, -volume_db, packed))
    return bytes(report)
```

### Mixer evidence table

`Payloads` below show offsets 16–21, including zeros. Each file contains exactly five nonempty OUT writes, and all 320 bytes of every write were reproduced by the recipe above. Every write also has a successful matching USB completion. All five files were scanned to EOF; no truncated pcap packets were found.

| Capture | Frame numbers, in order | Volume values | Pan values | Payloads at offsets 16–21, in order |
| --- | --- | --- | --- | --- |
| `mon1ch01volume.cpap` | 2639, 5153, 7173, 9397, 11065 | −90, −70, −50, −20, 0 | 0 throughout | `d40400015a20`, `d40400014620`, `d40400013220`, `d40400011420`, `d40400010020` |
| `mon1ch02volume.cpap` | 2221, 4541, 6915, 9117, 10923 | −90, −70, −50, −20, 0 | 0 throughout | `d40400025a20`, `d40400024620`, `d40400023220`, `d40400021420`, `d40400020020` |
| `mon1ch32volume.cpap` | 2691, 5929, 8769, 11735, 14407 | −90, −70, −50, −20, 0 | +30 throughout | `d40400205a3e`, `d4040020463e`, `d4040020323e`, `d4040020143e`, `d4040020003e` |
| `mon1ch01pan.cpap` | 2239, 4759, 6413, 8255, 9997 | 0 throughout | −30, −15, 0, +15, +30 | `d40400010002`, `d40400010011`, `d40400010020`, `d4040001002f`, `d4040001003e` |
| `mon1ch32pan.cpap` | 2255, 4239, 5863, 7353, 10517 | 0 throughout | −30, −15, 0, +15, +30 | `d40400200002`, `d40400200011`, `d40400200020`, `d4040020002f`, `d4040020003e` |

At analysis time, `files.txt` accidentally labelled `mon1ch01pan.cpap` with the volume sequence. The author confirmed in this chat that its actual actions were PAN −30, −15, 0, +15, +30. The source notes were not edited by this analysis.

### Artifact identities and REA cross-check

The raw pcap parser and REA/TShark independently located the same 25 writes. REA used the display filter `usb.endpoint_address == 0x01 && usb.data_len > 0`, without an input-packet limit, and returned every match. TShark fields included frame number, relative time, endpoint, data length and `usbhid.data`.

| Capture | SHA-256 | REA evidence ID |
| --- | --- | --- |
| `mon1ch01volume.cpap` | `c767b3215e6aa2f0970fa388c7dadefb57bd87b4a18d7b3aa77b8aec44754e5d` | `ev_2d71af6a95e86f307390797de10aef3c7078c084ca6d25c4c847be3f2d815e04` |
| `mon1ch02volume.cpap` | `2dae76980c8f6e4b9aebc72c151e6641fb70bf5d007244bb38c252a36eeb0965` | `ev_6a213f21f6ffed7f8a27b3cf1e316dcbc4b44e4e713ea612852be6931ba49844` |
| `mon1ch32volume.cpap` | `c2409e2488ebefe04f1f5b9ad2e7e28a24192163e9414ce94b0ea00fa24823c9` | `ev_cee2fa0edb05b6f99c1e9cc911ff483576412785c91832ce9b5d49deeb85aeb9` |
| `mon1ch01pan.cpap` | `52fa5df782a880f95cc67e5cd28f8918341ed95b13410ea3935bb427be5e645c` | `ev_e0d5049a6e75b240b037b7c735f7d0b1c41c4815bff2a9ffac69cd02c562cecb` |
| `mon1ch32pan.cpap` | `f31764f019418a6722b5881fa343eb04b6d768a51a4b4d4f7ff1e93aeb94cd50` | `ev_e7fee4882981064309f57ea8318c125b7d6512b93e477afbd7041b588faf25cb` |

REA evidence records are session references; filenames, hashes, frame numbers and payloads above make the findings reproducible from the original artifacts. Dissector output establishes packet fields, not vendor semantics; the control meanings come from the labelled actions and byte comparisons.

## 5. Shared mixer input-source routing

### Logical model

The user confirms there is **one shared set of 32 source assignments**. Every mix uses these same logical input channels. Sources can be duplicated across slots; selecting a source is not a move and does not clear another slot. Volume and pan remain per mix.

The screenshot is a UI reference for grouped source menus. Protocol identities below come from the recorded traffic and action notes, not from the screenshot.

### Complete-table command

| Offset | Meaning |
| --- | --- |
| 0 | `70` |
| 4 | `53` (83 decimal; consistent with a meaningful-length field) |
| 16–17 | `d3 41` |
| 18 | Internal table ID: `08`, `09`, `0a`, `0b`, `0c` observed |
| `19 + 2*(slot-1)` | Source group / internal-reference code |
| `20 + 2*(slot-1)` | Source index, zero-based |
| All other bytes | Zero |

Each write carries 32 two-byte entries, ending at offset 82. The report is still 320 bytes. A source edit must preserve the other 31 entries of the affected internal table. Internal table IDs are not exposed as independent mix source choices.

### Selectable sources

| Menu group | Group byte | Visible channels | Index byte |
| --- | --- | --- | --- |
| PREAMP | `00` | 1–8 | channel minus one |
| EMU MIC | `0b` | 1–8 | channel minus one |
| COMPUTER PLAY | `01` | 1–24 | channel minus one |
| ADAT IN | `02` | 1–16 | channel minus one |
| SPDIF IN | `03` | 1–2 | channel minus one |
| MUTE | `09` | No channel number | `00` |
| OSCILLATOR | `0a` | 1–2 | channel minus one |

These produce 61 selectable sources. The captures sample endpoints and selected intermediate channels: PREAMP 1/2/3/8, EMU MIC 1/2/8, COMPUTER PLAY 1/2/24, ADAT 1/2/16, SPDIF 1/2, MUTE and OSCILLATOR 1/2. Other indices within the stated groups use the inferred contiguous encoding.

### Why CH1/CH2 and CH32 produce different writes

The combined recording `ch_1_32_in_preamps.pcap` contains all four requested actions in one session:

| Action | Frames | Table IDs | Changed entry |
| --- | --- | --- | --- |
| CH1 → PREAMP 1 | 2649 | `08` | table-08 entry 1 = `00 00` |
| CH1 → PREAMP 2 | 4853 | `08` | table-08 entry 1 = `00 01` |
| CH32 → PREAMP 1 | 7723, 7727, 7731, 7735 | `09`, `0a`, `0b`, `0c` | entry 32 = `00 00` in each |
| CH32 → PREAMP 2 | 9683, 9687, 9691, 9695 | `09`, `0a`, `0b`, `0c` | entry 32 = `00 01` in each |

Meanwhile, the downstream tables keep CH1/CH2 as `04 00` / `04 01`. Their first eight entries are `04 00` through `04 07`. This supports an **internal-reference interpretation**: group `04` points to an entry in table `08`; direct sources are represented in tables `09–0c` themselves. It explains the observed edits without assigning different logical input sources to different mixes.

The reference interpretation is inferred from this relationship. The exact vendor name, DSP role and physical destination names of these tables are not independently established. It is not proven that every device/firmware layout follows this topology. The implementation therefore follows the loaded table entries, rather than hardcoding “channels 1–8 use one path, 9–32 another.” Only CH1, CH2 and CH32 have direct source-edit capture coverage.

The engine resolves and updates a logical source as follows:

1. Inspect the selected slot's entries in all four downstream tables.
2. If all four are the same `04 N` reference, with N in 0…31, read/change entry N in table `08`, preserving the reference entries. This emits one complete table write.
3. If no downstream entry uses group `04`, change that slot in all four downstream tables, preserving their other entries. This emits four writes in table order `09`…`0c`.
4. Refuse inconsistent or out-of-range reference paths. If direct entries disagree, display an unknown source; an explicit source choice can unify them.

Code `04` is not offered as a selectable source. Raw internal entries remain opaque and are retained byte for byte in saved layouts. The old CH32 recording and its duplicate both reproduce the same four-table pattern. The duplicate contains PREAMP 1 → 2 → 8, despite the shorter action description in chat.

The combined capture's final notes say “CH31 PREAMP 2”; the actual last-entry offset 82 and the requested action sequence identify CH32. That note is treated as a label typo; the original notes are preserved.

### GUI, persistence and CLI

`SharedRouting` is owned by the application alongside the mix panels, not inside a Monitor 1 strip's volume/pan state. Each strip shows a grouped source menu. Changing one source updates the shared model, and duplicate selections are allowed.

On connection the GUI reads all five routing banks from the device and replaces its local layout before enabling source edits. Preview uses a synthetic device, optionally seeded from the selected cache. There is no Routing Live checkbox. An explicit selection sends only the affected table(s): bank 08 for upstream-reference slots, or banks 09–0c for direct slots. Opening a tab sends nothing; connecting/Refresh sends read queries, never default settings. Unchanged entries in each full-table write come from the latest synchronized layout.

Pending routing writes coalesce per internal table, preserving edits to multiple slots and separate banks. Disconnecting or failing cancels pending writes; an already-started write can complete.

Live write receipts atomically save accepted table snapshots to `routing.d8routes`, or the GUI's `--routing PATH`, without reverting newer drafts. Preview mode does not save to the live profile. A save failure blocks further source choices and cancels remaining routing writes for that session; the error reports that the accepted USB write already happened.

A layout file has exactly five `BANK: HEX` lines, one for each ID `08`…`0c`, with 64 bytes per table. Comments start with `#`. Full raw entries are retained, including internal references. `routing-captured.d8routes` is a reference snapshot from the last write of each table in the combined capture; the ordinary live cache is a separate, ignored file.

CLI examples:

```sh
# Preview from the supplied historical layout; neither hardware nor file is changed.
cargo run -p d8-cli -- --dry-run source 1 emu-mic:8 --routing routing-captured.d8routes
cargo run -p d8-cli -- --dry-run --json source 32 computer-play:24 --routing routing-captured.d8routes

# After the GUI has saved a reviewed live layout, update one shared source.
cargo run -p d8-cli -- source 32 spdif:2 --routing routing.d8routes
```

There is no mix argument to `source`. A complete profile is required before hardware is opened. The CLI saves each successful table write back to that profile, including partial progress if a later table write fails. Runtime JSON includes shared scope, logical slot/source, internal bank, complete entries and the encoded report.

Saved routing is a cache refreshed from the device on connection or Refresh. External source edits can invalidate it between reads; use one active writer until automatic routing-change detection is decoded. The periodic incoming report search did not locate a direct source-group/index trace or literal complete routing table.

### Routing capture evidence

All six captures were scanned to EOF, without truncated packets. The encoder reproduces all 57 source messages, including opaque entries and zero padding. Together with 31 preamp/input and 37 mixer messages (including mute/solo), 125 captured writes are covered.

| Artifact | Writes | SHA-256 |
| --- | --- | --- |
| `ch1_in_preamps.cpap` | 4 | `d7db393c3a10357b073bec0e6be33ddeda4111881fc4ff095e064f574e5d2099` |
| `ch2_in_preamps.pcap` | 4 | `da89c04821078de1cf5a12c8502b0c5fdbd740849a18c57e2ee1ea528e8d245f` |
| `ch32_in_preamps.pcap` | 12 | `1b9486a5f930c0d06853c93907e2e034b454e85e576b3d2a2ff3e205046fd424` |
| `ch1_in_all.pcap` | 15 | `0adf7dfcdc46d7537dcdc7119d104822e6ffa8f0b254131ec7820c69c3bb5161` |
| `ch32_in_preamps-duplicate.pcap` | 12 | `fb5df5edff69ab202321906afc0ebc4d8e3fb17806b96e00f4ac062fa1fc0c52` |
| `ch_1_32_in_preamps.pcap` | 10 | `e843ab76c65214a8d041ba62a2df1a334c9a20229dee70820b1be6d97d9f56b4` |

REA/TShark independently confirmed the same matching writes, using the OUT/nonempty filter and full-file coverage. Evidence IDs, in table order: `ev_2f688efebd7a61fb720aa07def5939300390ca6af7a08263d7f198b4a11f0a43`, `ev_ae9fd8dade7666775110cab1f464937480f79a181605187f36465a5796222742`, `ev_042ac17de7863c0260fa70fbff78c2e34291561b6554dfea49b1608db38c6042`, `ev_dd5efefdbb4a9f9430eb09fc2a82b7a6331a13551ea4ea5be57180acc20d64ff`, `ev_9efb13aefb60503c116f806b75f7bb427e6a2f3c0c0b16707591e5e53b7bb9b3`, `ev_9966e6750c82f8a25ec27f04d2a35e93f4b62cb44e26336cb23fb4a7b5b136af`. These are session references; artifact hashes and golden tests provide portable reproduction.

## 6. Incoming reports and readback

The five mixer recordings contain 30,840 nonempty 320-byte IN reports, approximately 250 reports per second across their recorded durations. They fall into the two previously observed types, distinguished by byte 0: `73` and `83`. Bytes 4–7 are `40 01 00 00`.

The report types are not yet decoded as mixer settings or acknowledgements. An offline search compared each byte's most common value in a 0.6-second settled window before the next action, or before the recording ended for the final action. Neither report type had a byte that directly followed the complete edited attenuation or pan sequence in any of the five files.

This is a bounded negative result, not proof that mixer state is absent: another encoding, a fragmented structure, a different message family or an explicit state-query command could be involved. Do not invent a readback mapping from meter-like values. The original preamp-2 offset-34 lead is now derived from the earlier gain sweeps; section 10 documents this preamp readback and the startup query paths.

## 7. Engine and mix tabs

The UI keeps preamps visible above tabs for the four mixes, Matrix, ADAT, AuraVerb and Settings. Debug reveals Todo and Changelog. Each mix has32 compact strips with shared source selection, M/S, volume and pan controls.

Implemented behavior, rather than additional protocol discoveries:

1. Mixer commands use `16` at byte 4 and one-based slots 1…32. Preamp commands retain `13` and zero-based channel addressing.
2. `MixerState` validates volume/pan and stores independent mute/solo flags. Every write includes all four values; pending coalescing retains the latest complete state per mix/slot.
3. Live controls are populated from a validated startup snapshot before editing is enabled. Preview starts from synthetic −90 dB/center/unmuted/unsoloed values. Edits apply automatically and preserve the other three observed/drafted strip fields. Rendering and connecting never send default setting writes.
4. Disconnect/failure cancels pending writes without replaying local state. Write receipts never overwrite newer edits.
5. The CLI takes complete state: `d8ctl --dry-run mixer monitor1 32 -20 15 --mute --solo`. Omitting either flag writes that flag as false; it does not preserve an unknown hardware value.
6. Successful OS writes are labelled written, not confirmed. Preview uses a transport without hardware access.

### GUI diagnostics

The outgoing Log tab and all associated history, per-mix polling records, timestamps and copy/export UI have been removed. The GUI worker emits connection/readback/status, successful command receipts, sync warnings and errors only; it does not allocate or retain outgoing-report log entries. Removing logging does not remove command coalescing, write spacing, peer synchronization or device readback. CLI dry-run/JSON command output and engine transport observer APIs remain independent tools.

## 8. Remaining captures needed

- **Other mix validation:** section 15 now establishes all four strip-write IDs. Optional labelled startup/refresh values and pan/mute/solo sweeps on the additional mixes would independently confirm the shared readback/flag interpretation.
- **More slots and unit steps:** capture an intermediate slot and adjacent volume/pan values to check the inferred 1…32 addressing and one-unit encodings.
- **State acquisition:** the two startup recordings now establish initial preamp, Monitor 1 and shared routing read paths (section 10). Further captures should label the other mix query indexes and test mixer changes from another controller while the console is open.
- **Pair preservation:** change pan while holding a nonzero attenuation, then change volume while holding a noncentered pan, on the same slot. The slot-32 volume capture already shows preserved noncenter pan; the complementary nonzero-volume pan capture is still missing.
- **Additional controls:** master output level/mute/Dim are now established in section 14. Capture stereo link separately. Capture both strip mute and solo enabled together, plus solo interactions across channels. More source-edit captures on intermediate slots and changed internal processing paths would strengthen the current reference interpretation.

Pad, polarity, low cut, stereo link, Reamp mode, general FX parameter commands, clock controls and sample-rate commands remain outside the decoded command set. Phantom-power writes/readback are described in sections 12–13; main monitor/headphone level, mute and Dim are described in section 14. FX chain operations on AFX track 1 are analyzed separately in section 9.

## 9. AFX insertion, removal and bypass — track 1

This section analyzes `Captures/ch1_fx_add_remove.pcap` against its saved action sequence in `Captures/files.txt`. The supplied screenshot shows **AFX IN**, input label **PREAMP 1**, and the four inserted effects. This is an AFX chain, not Monitor 1 mixer-slot addressing. Only AFX track 1 was captured; its relationship to physical input routing and other AFX track addresses must not be assumed from the matching number 1.

The app, engine and CLI were not changed for this investigation. No hardware was accessed. The updated [fx_catalog.json](fx_catalog.json) holds the three effect-code mappings and shared command descriptions. The machine-readable action ledger is [analysis/fx/ch1_fx_add_remove.json](analysis/fx/ch1_fx_add_remove.json); complete REA Evidence is retained in [analysis/fx/ch1_fx_add_remove.rea.json](analysis/fx/ch1_fx_add_remove.rea.json).

### What the capture establishes

- **Derived:** insertion and removal both write the complete ordered chain using prefix `d7 11 00`. Removing an entry compacts the remaining entries and clears the tail.
- **Derived:** chain entries distinguish effect type from instance identity. Two Tremolos have different tags; the surviving tag is preserved when its position changes.
- **Derived for the two Tremolos:** bypass is a separate `98` command with an enabled flag, rather than a change to the chain entries.
- **Observed:** two queries precede each insertion and receive table-shaped replies. Their values resemble available-instance/resource counts, but that interpretation is still inferred.
- **Unknown:** other AFX track addressing, allocator scope/reuse, maximum chain length, empty-chain handling, readback, aggregate bypass/delete and parameter encoding.

### Complete-chain write

All seven insertion/removal reports have these fields, with every omitted byte zero:

| Offset | Observed value / interpretation | Confidence |
| --- | --- | --- |
| 0 | `70` | Observed |
| 4–7 | `23 00 00 00` (35) | Observed; consistent with meaningful length through byte 34 |
| 16–18 | `d7 11 00` | Fixed in this recording |
| 18 | `00`, candidate AFX track selector | Zero-based track interpretation is inferred; no other track captured |
| 19–34 | Ordered two-byte entries: `[effect_type_code, instance_tag]` | Derived for the four populated positions observed |
| Unused entry region | `00 00` pairs | Observed zero tail |
| Other bytes | Zero through byte 319 | Observed |

The fixed 16-byte entry region accommodates **eight pairs**, but only **four populated entries** were observed. This does not establish that the hardware permits eight effects per chain: some bytes could be reserved. There is no changing entry-count field in these reports. Empty-tail encoding is observed; writing an entirely empty chain and the validity of effect code zero are not established.

Effect codes mapped by the action notes:

| Effect | Type code | Instance tags observed |
| --- | --- | --- |
| Vari-Speed Tremolo | `35` (53) | `00`, `01` |
| Space Flanger | `36` (54) | `00` |
| Marble White AutoWah | `43` (67) | `00` |

These are capture-derived codes for the observed device/software version, not screenshot menu indexes. All parameter protocol fields remain unknown.

The ordered entries below occupy bytes 19 onward. Remaining pairs through byte 34 are zero; bytes 35–319 are also zero.

| Frame | Time, seconds | Action | Ordered entries after action |
| --- | --- | --- | --- |
| 2585 | 5.136109 | Add Tremolo to insert 1 | `35 00` |
| 6239 | 12.432341 | Add another Tremolo to insert 2 | `35 00 / 35 01` |
| 9283 | 18.506362 | Add Space Flanger to insert 3 | `35 00 / 35 01 / 36 00` |
| 12525 | 24.979177 | Add AutoWah to insert 4 | `35 00 / 35 01 / 36 00 / 43 00` |
| 24909 | 49.723350 | Remove current insert 1 | `35 01 / 36 00 / 43 00` |
| 27643 | 55.187033 | Remove current insert 1 again | `36 00 / 43 00` |
| 29975 | 59.849193 | Remove current insert 2 | `36 00` |

For example, the four-effect report is:

```text
[0]=70  [4]=23
[16..34]=d7 11 00 35 00 35 01 36 00 43 00 00 00 00 00 00 00 00 00
```

After the first removal it becomes:

```text
[0]=70  [4]=23
[16..34]=d7 11 00 35 01 36 00 43 00 00 00 00 00 00 00 00 00 00 00
```

The second Tremolo moves from insert 2 to insert 1, but its pair remains `35 01`. Thus the tag is not simply the current chain position. Flanger and AutoWah both use tag zero despite occupying later positions. This supports an effect-type/instance handle interpretation. Whether tags are per effect type, globally unique with the effect code, local to a track, or shared across tracks is not established. No remove/re-add allocation sequence was recorded, so reuse and resource release are also unknown.

No distinct remove opcode or effect-parameter initialization write appears among the nonempty OUT reports in this recording. That does not establish parameter defaults or whether a removed instance's previous parameter state is retained internally.

### Per-instance bypass / enable

The five bypass-related reports have this layout. Note that the instance tag and effect code occur in the **opposite order** from a chain entry.

| Offset | Meaning |
| --- | --- |
| 0 | `70` |
| 4–7 | `14 00 00 00` (20) |
| 16 | `98` |
| 17 | Instance tag: `00` or `01` |
| 18 | Effect type: `35` in all five captured writes |
| 19 | Enabled: `00` = bypassed; `01` = enabled |
| Other bytes | Zero, total report length 320 |

| Frame | Action | Bytes 16–19 |
| --- | --- | --- |
| 14859 | Bypass first Tremolo | `98 00 35 00` |
| 16731 | Bypass second Tremolo | `98 01 35 00` |
| 20109 | Enable first Tremolo | `98 00 35 01` |
| 20391 | Bypass first Tremolo again | `98 00 35 00` |
| 21159 | Enable first Tremolo again | `98 00 35 01` |

This confirms the suspected triple-click: enabled → bypassed → enabled, ending enabled. No full-chain write accompanies these toggles. There is no separate track/insert-position field apparent in these short messages; the allocation/address scope needs another track and a bypass-after-compaction capture before generalizing. Bypass of Flanger/AutoWah, BYPASS ALL and DELETE ALL were not captured.

### Queries before insertion

Before each addition the application sends two 320-byte reports, with only these bytes nonzero:

```text
[0]=74  [4]=10  [8]=15
[0]=74  [4]=10  [8]=0c
```

Each receives a 320-byte IN report on endpoint `82`, starting with `75`, length field `40 01 00 00`, and the same selector at byte 8. Pairs begin at byte 16. For selector `15`, the observed region lists codes `00` through `5a`; selector `0c` lists codes `01` through `5a`. Values for the three mapped effects are:

| Before adding | Query/reply frames, selector `15` | Values for `35 / 36 / 43` | Query/reply frames, selector `0c` | Values for `35 / 36 / 43` |
| --- | --- | --- | --- | --- |
| First Tremolo | 1533 / 1539 | 16 / 16 / 16 | 1541 / 1547 | 16 / 10 / 8 |
| Second Tremolo | 3741 / 3747 | 15 / 16 / 16 | 3749 / 3755 | 15 / 9 / 8 |
| Flanger | 7877 / 7883 | 14 / 16 / 16 | 7885 / 7891 | 14 / 9 / 7 |
| AutoWah | 10975 / 10981 | 14 / 15 / 16 | 10983 / 10991 | 12 / 8 / 6 |

Selector `15` resembles remaining instance-pool counts: two Tremolos reduce its `35` value from 16 to 14, while one Flanger reduces `36` from 16 to 15. Selector `0c` also changes values for effects not just added, consistent with shared resource availability. These are **inferences**, not established FPGA/DSP limits, ownership flags, free-instance bitmaps or an allocator specification. In particular, a zero value must not be equated with an unpurchased effect. Captured query timing does not prove the queries are required for insertion; they may support the effect menu. No such queries occur before the three removals in this capture.

### Coverage and verification

The entire 6,403,533-byte classic USBPcap recording was scanned: **31,552 frames**, duration **62.998219 s**, no truncated records. It contains **20 nonempty interrupt OUT reports**, all 320 bytes: seven chain writes, five instance-enable writes and eight queries. Each has a matching successful zero-payload USB completion. IRP addresses are reused, so completions were matched to the next record with the same IRP/bus/device/endpoint identity, not all later occurrences of an address.

Independent byte construction reproduced all 320 bytes of every outgoing report, using the action notes for names/order. All 20 original reports and all eight query replies also match REA/TShark output. This validates the observed messages offline, not live FX operation or device-state acknowledgement. The recording additionally contains routine IN families `73` and `83`; their contents are outside this FX-chain investigation.

- Capture SHA-256: `ca8dfa7616222def64e1a0acb8de86dfbbc5f86fded90a376c92a2e9546e6e6e`.
- OUT Evidence: `ev_3d8d32732d83681dcb11f1dabe23460630f656a80c40dd721c6b8f40995a34f5`; filter `usb.endpoint_address == 0x01 && usb.data_len > 0`.
- Query-reply Evidence: `ev_c64beb91b0572d80b7466fa42738458f6a652ca0458f2898193467a17fb8a852`; filter `usb.endpoint_address == 0x82 && usbhid.data[0] == 0x75`.
- Both REA calls scanned to EOF, returned all matches with `match_limit: null`, and reported no diagnostics. Full Evidence, coverage and tool limitations are retained in the linked JSON.

### Most useful next captures before parameters

1. Add the same FX to AFX track 2 while track 1 still has it; toggle bypass on each track. This separates track addressing from instance allocation and tests handle scope.
2. Remove a middle effect, then bypass a surviving effect after it moves up. Add another copy of the removed effect. This checks stable bypass addressing and instance-tag reuse.
3. Remove the final effect from a chain, then exercise DELETE ALL and BYPASS ALL separately. Include query/menu refreshes after removal to observe whether availability is restored.

Once these are known, parameter captures can refer to an identified effect instance even when its chain position changes.

## 10. Startup queries and settings readback

### Capture scope and evidence

`winapp_init.pcap` records plugging in the interface through the Windows console loading. `winapp_init_known.pcap` repeats that process with labelled starting values, then drags Monitor 1 CH1 volume and preamp 1 gain. The author confirmed in chat that **Solo was on CH3**, correcting the CH2 solo label in `files.txt`; the original notes are preserved.

The investigation used historical captures only. Incoming reading is now implemented in the Rust engine, GUI startup/Refresh, and CLI `status`, following section 11. No device was opened or commanded during analysis or offline verification.

| Capture | Bytes / frames / duration | Vendor OUT | Explicit IN replies | Periodic IN |
| --- | --- | --- | --- | --- |
| `winapp_init.pcap` | 2,266,691 / 11,201 / 25.652040 s | 77 queries, no settings writes | 77 | 2,710 × `73`, 2,710 × `83` |
| `winapp_init_known.pcap` | 9,477,294 / 46,722 / 97.694724 s | 77 queries, then 62 mixer + 36 gain writes | 77 | 11,541 × `73`, 11,541 × `83` |

Both classic USBPcap files were parsed to EOF with no truncated records. All 406 selected reports (154 from the first capture, 252 from the second) match independent REA/TShark bytes. Every query has a matching successful OUT transfer completion and one subsequent reply with matching selector/argument. All 154 query reports were reconstructed byte for byte. Transfer completion and state readback are distinct observations; neither establishes a generic write-acknowledgement protocol.

| Capture | SHA-256 | Query/reply Evidence |
| --- | --- | --- |
| `winapp_init.pcap` | `d5b407478b398a2906ae12216d0cc73167042f7f4c4d9ac1277596d0d4ca8fa2` | `ev_a09c741610c5117dd3f18fbfc034d468f2a684f477e743e6b92f23a76a874be9` |
| `winapp_init_known.pcap` | `8656fe3daf120fc1b33897fd68fcbb3e259da1fc96e69de2cc879e7c8cc764a2` | `ev_79b2fde56d67a42fe556700669377821d765b811c3fd6b3df446f586d97204a7` |

Full packet ledgers and decoded snapshots are in [analysis/startup/winapp_init.json](analysis/startup/winapp_init.json) and [analysis/startup/winapp_init_known.json](analysis/startup/winapp_init_known.json). [comparison.json](analysis/startup/comparison.json) records the complete reply difference. Corresponding `.rea.json` files retain complete Evidence, source/tool identities, filters, coverage and limitations. Both query analyses used the OUT/nonempty-or-IN-`75` filter, no input-packet limit and `match_limit: null`.

### Common request/reply envelope

A normal query is a 320-byte padded report, not the earlier `70` setting message:

| Offset | Request | Reply |
| --- | --- | --- |
| 0 | `74` | `75` |
| 4–7 | `10 00 00 00` for the normal 16-byte request | `40 01 00 00` (320) |
| 8–11 | Selector, little-endian u32 | Same selector |
| 12–15 | Argument/index, little-endian u32 | Same argument/index |
| 16 onward | Normally zero | Returned data, layout depends on selector |

Two selector-`07` requests instead use length `11` (17), argument `80000007`, and an extra byte `01` or `02` at offset 16. Preserve those observed exceptions; the generic name “argument” does not imply every value is a simple channel index. Their semantics remain unresolved.

All 77 query/reply exchanges are sequential in these traces. The same selector/argument can repeat, so a future reader should keep a pending-request queue and distinguish query replies (`75`) from interleaved periodic reports (`73`/`83`). There is no decoded transaction counter or status/error field here.

Both startups send **byte-identical query sequences**, despite their different settings:

| Selector | Requests per startup | Observed coverage / interpretation |
| --- | --- | --- |
| `03` | 13 | Arguments 0…12; routing banks |
| `04` | 4 | Arguments 0…3; argument 0 confirmed as Monitor 1 |
| `15` | 1 | FX availability-style table, as in section 9 |
| `19` | 40 | Arguments 0…39; candidate AFX chain inventory, not fully labelled |
| `07` | 2 | Flagged requests following nonempty `19` entries; candidate instance-data requests |
| Others | 17 | `00`, `01`, `0a` twice, `0b` six times, `0e`, `11` twice, `12`, `16`, `17`, `18`; meanings largely opaque |

Selector `01` includes the device's model string, serial-looking text and a version-like string; selector `00` also includes version-like data. Their exact firmware/software roles are not assigned. A complete startup query script need not be blindly replayed to retrieve the now-identified state families.

### Monitor 1: query `04`, argument 0

To request the observed Monitor 1 snapshot, construct exactly 320 bytes, all zero except:

```text
[0]=74  [4]=10  [8]=04
```

The reply has `[0]=75`, `[4..7]=40 01 00 00`, `[8..11]=04 00 00 00`, `[12..15]=00 00 00 00`.

For one-based mixer slot `n` from 1 to 32:

```text
volume_db = -reply[16 + 2*n]
packed    =  reply[17 + 2*n]
pan       = (packed & 0x3f) - 32
mute      = bool(packed & 0x40)
solo      = bool(packed & 0x80)
```

The first strip therefore begins at byte **18**, not byte 16. Bytes 16–17 are `00 20` in all eight mixer replies; their purpose is not established. They may be a reserved/extra slot, rather than a count header. Do not assign a master-control meaning without a labelled capture.

Bytes **82–319 remain opaque**. Bytes 83–148 repeat the 66-byte block returned by the earlier selector-`18` query in these recordings. This could be secondary/default data or retained buffer contents; it is not evidence for another set of 32 active channels. Decode only the verified strip region for now.

The known startup confirms all labelled fields:

| Control | Labelled initial value | Reply offset / value | Decoded result |
| --- | --- | --- | --- |
| CH1 volume | −20 dB | 18 = `14` | −20 dB |
| CH1 pan | −12 | 19 = `14` | −12 |
| CH2 mute | On | 21 = `60` | Mute on, centered pan |
| CH3 solo | On, confirmed in chat | 23 = `a0` | Solo on, centered pan |
| CH6 volume | −10 dB | 28 = `0a` | −10 dB |

Across the two startups, **only these five bytes change in all 77 explicit query replies**. They occur in selector `04`, argument 0, at frames 2893 and 2803 respectively:

```text
offset     old     known
18         5a      14       CH1 volume: -90 -> -20
19         19      14       CH1 pan:      -7 -> -12
21         20      60       CH2 mute:    off -> on
23         20      a0       CH3 solo:    off -> on
28         0b      0a       CH6 volume:  -11 -> -10
```

All other mixer mute/solo bits in the known Monitor 1 snapshot are clear, matching the notes. Arguments 1…3 return similarly structured blocks. Their named write IDs are now established by the later capture in section 15; applying the same IDs to read-query arguments is a documented inference. Initial mixer state is now readable by this explicit query; an unsolicited mixer-state update or write echo remains unidentified. The later 62 volume writes do not produce additional `75` replies in this capture.

### Preamps: periodic `73` reports

The preamp mapping was checked against all seven earlier gain/input recordings, not inferred merely from an unchanged startup snapshot:

| Setting | Offset in a `73` report | Derived channels | Additional known-startup check |
| --- | --- | --- | --- |
| Gain, signed i8 dB | `32 + channel` | 1, 2, 8 | CH2 = +21 dB; CH4 = +22 dB |
| Input-type raw byte | `40 + channel` | 1, 2, 3, 8 | CH1 instrument; CH2 mic; CH3 line; CH4 mic |

Channel is one-based. Thus gains occupy the candidate contiguous range 33–40, and input bytes 41–48. Unlabelled channels follow the inferred contiguous layout; only the listed channels have independent action/initial-value labels.

The existing captures contain **31 preamp gain/input actions**. For each action, analysis excluded the first 150 ms and the last 50 ms before the next action/end, then checked **every** `73` report in that settled window. All **22,113** reports match the corresponding selected byte exactly. REA/TShark independently cross-checked the command and first/last settled report for every action (93 sampled packets across seven captures). The gain byte uses the same signed i8 encoding as the write command; observed input codes are `00` mic, `01` line and `02` instrument on channels 1/2.

The known startup then adds 36 later preamp-1 gain writes. Each new value appears at byte 33 in a following `73` report before the next gain command. These are state updates, not an echo of the original command or a decoded transaction acknowledgement.

Known initial preamp values include CH2 mic/+21 dB and CH4 mic/+22 dB, matching the supplied notes. In the older startup, CH4's input byte is **`10`**. It was initially left unknown. The later physical-control capture (section 12) establishes `10` as the 48V flag on CH1; the shared-field interpretation of CH4 is therefore Mic/48V-on. Other unknown bits remain preserved.

Full per-action counts, hashes, first-match timings and Evidence IDs are in [preamp_readback.json](analysis/startup/preamp_readback.json); complete sampled Evidence is in [preamp_readback.rea.json](analysis/startup/preamp_readback.rea.json). The former preamp-2 byte-34 lead is now derived across all five gain settings.

### Shared routing: query `03`, bank argument

To obtain one observed routing bank, send a zero-padded 320-byte query with:

```text
[0]=74  [4]=10  [8]=03  [12]=BANK
```

For the captured bank values 0…12, the reply echoes selector `03` at byte 8, the bank argument at byte 12, and repeats the bank at byte **16**. The 32 `[group, index]` pairs occupy bytes **17–80**. All bytes 81–319 are zero in these replies.

The five banks used by the existing shared source resolver are **08, 09, 0a, 0b, 0c**. Reading all five supplies the complete raw layout, including the opaque internal `04` references. Both startups return the same routing tables. The existing engine accepts these device-derived historical profiles in offline dry-runs, producing the expected bank-08 upstream write for slot 1 and four downstream writes for slot 32:

- [winapp_init.d8routes](analysis/startup/winapp_init.d8routes)
- [winapp_init_known.d8routes](analysis/startup/winapp_init_known.d8routes)

These files are research snapshots, not replacements for the application's live `routing.d8routes`. No live cache or routing state was changed. The GUI now uses this read path on connection/Refresh; the bundled historical-layout fallback is removed from runtime initialization.

### Streaming versus subscription

Periodic traffic begins before the first vendor query:

| Capture | First `83` / first `73` | First vendor query | Last query | Last `73` |
| --- | --- | --- | --- | --- |
| Original | 3.668051 / 3.672050 s | 4.270963 s | 10.860692 s | 25.652040 s |
| Known | 5.062683 / 5.066728 s | 5.551852 s | 12.095964 s | 97.694712 s |

Each periodic family has a median interval of about 8 ms, or roughly 125 Hz per family. In the known capture, periodic reports continue for over 85 seconds after the final query, and over 62 seconds after the final setting write. No vendor subscription or renewal command is present in that interval.

Enumeration includes ordinary USB/HID setup, including the request `21 0a 00 00 03 00 00 00` (HID SET_IDLE) before the first stream data. Its causal role was not isolated, and the host continuously submits interrupt-IN reads. The observation is therefore **no X32-like vendor subscription/30-second renewal found**, not proof that every host/driver starts streaming without setup. Setup/first-packet Evidence is `ev_5f9c740f69211660a6d37b06dbd011229d462ceb4a72334b9a66b7d0ddfc8365`, retained in [winapp_init_setup.rea.json](analysis/startup/winapp_init_setup.rea.json).

### Implementation implications and remaining gaps

A live connection reads incoming reports, obtains preamps from `73`, requests Monitor 1 with `04/0`, and requests routing banks with `03/08…0c` before enabling edits. The current implementation additionally reads the other three mixes, as described in section 15. A reader must validate family/length, keep unknown values explicit, and handle periodic packets while awaiting a query reply. It must not initialize controls from zeros or treat every successful write as device confirmation.

Known protocol state is now sufficient to prototype initial preamp and Monitor 1 synchronization. Unsolicited mixer/routing notifications, independent readback labels for additional mixes (section 15), unknown input flags and device-specific query error responses remain unresolved. Section 21 describes explicit background mixer queries and local edit reconciliation. The implementation applies explicit local deadlines and preserves unknown fields.

## 11. Standalone implementation contract (no captures required)

Sections 1–5, 9 and 10 are the wire specification for the **decoded subset**. The packet names/hashes are evidence, not runtime dependencies. A new implementation needs no capture files, recorded routing layout, original app, FX screenshots or this repository's source code. It must obtain current state from the device. Unknown families and fields remain unknown: this document does not imply that every hardware feature has been decoded.

### Supported scope and invariants

- USB Discrete 8 SC `23e5:a2b4`, vendor HID interface 3. Audio interfaces are independent. Discover Linux nodes through `/sys/class/hidraw/*/device/uevent`: `HID_ID` must identify USB bus `0003`, vendor `23e5`, product `a2b4`. Map the directory name to `/dev/hidrawN`. Validate an explicitly chosen node the same way; require selection if multiple matching devices exist.
- Open the validated HID node for reading and writing, nonblocking. A session owns the node and closes it on disconnect, timeout or I/O failure. Do not detach the audio driver. Linux normally performs USB/HID enumeration; replaying the Windows enumeration or all 77 startup queries is not part of this implementation.
- On Linux, grant the logged-in user access with a udev rule such as `KERNEL=="hidraw*", ATTRS{idVendor}=="23e5", ATTRS{idProduct}=="a2b4", TAG+="uaccess"` in `/etc/udev/rules.d/70-antelope-discrete8.rules`, then reload udev rules and reconnect the unit. An access error must be reported; do not open an unrelated HID node or detach drivers as a fallback. Root is not required for normal operation after permissions are configured.
- All application reports are **320 bytes**. Offsets are zero-based within that report. Keep unknown/reserved outgoing bytes zero, using the exact layouts below. The working controller writes one 320-byte report without prepending a report-ID byte. Never split a report into multiple writes or retry the remainder of a short write.
- Perform one read per input report. Reject short/oversized reports instead of concatenating them into a fabricated frame. Treat nonblocking “would block” as no report available; distinguish it from EOF, disconnect and other I/O errors.
- Unsigned scalar bytes and little-endian u32 fields are used unless specified. Preamp gain alone uses signed i8 two's complement; mixer level uses positive attenuation. Channel numbers for preamps are 1…8 in an API but zero-based on writes; mixer slots are 1…32 both in an API and on writes.
- Stream families `73` and `83` interleave with query replies `75`. Read continuously; waiting for a reply must not discard preamp updates or mistake an unrelated reply for the expected one.
- Successful `write()` means accepted by the OS, not setting acknowledgement. A later decoded state report is a separate observation. No echo, subscription lease or general transaction/error response has been decoded.

### Minimum session algorithm

1. Open the node and drain/read incoming reports, decoding `73` preamp fields as they arrive.
2. Send `query(0x04, mix_id)` for all four IDs: Monitor 1=0, Monitor 2=3, Headphones 1=1, Headphones 2=2. Also send `query(0x18, 0)` for AuraVerb sends (section33). Then send `query(0x03, bank)` for each shared bank `08`…`0c` and output banks `06` (ADAT) and `04` (Reamp), **one request at a time**, accepting only a `75` reply whose u32 selector and u32 argument exactly match the outstanding request. Process periodic reports between replies. Query order is an implementation choice; all twelve request shapes (including AuraVerb sends, selector18/argument0; section33) are present in both startup captures. Section 15 distinguishes captured write IDs from inferred named readback association.
3. Validate all 32 states in each of the four mixes and assemble all five shared raw routing tables and the separate ADAT bank 06 and Reamp bank 04 before enabling source edits. Require a preamp report before presenting the session as synchronized. Preserve unknown input modes/gains as unknown; do not substitute a device value of zero. A malformed snapshot or missing response must not fall back to a captured profile or replay defaults.
4. Populate controls from the completed snapshot. Rendering/populating controls generates **no setting writes**. User edits send only the affected setting, whole mixer strip state, or routing table(s).
5. Continue decoding `73` reports for current preamp state. While a gain/input/48V edit is queued or awaiting a matching state report, keep its requested draft separate from the last observed value; older incoming reports must not undo newer edits. Bound that wait, then reconcile to observed state if the device does not match.
6. Unsolicited mixer/routing changes are not decoded in periodic traffic. The GUI reads affected mixes after local or peer-instance edits using selector04 (section21), applying volume/pan/mute/solo while protecting local drafts. Idle instances send no recurring mixer queries. Unannounced external writers and routing still require explicit Refresh. Refresh repeats all twelve queries with controls temporarily disabled; do not combine routing banks from different refreshes.
7. Disconnect/failure clears queued writes and readiness. Reconnect starts from a fresh read; never replay previous drafts. Retain every outgoing setting/startup/Refresh attempt and its exact320 bytes. For fixed background mixer queries, retain the latest exact report per mix and total attempt counts, with bounded history (section21). Simulated preview must never open/discover hardware and must label its synthetic values/reports.

Timing policy is an application choice, not a device guarantee: the current implementation targets a 5-second overall synchronization deadline, 20 ms between outgoing reports, and short nonblocking read intervals. Queries may time out without any partial setting change; do not silently enable controls from an incomplete snapshot. Tests should use a fake transport/clock rather than a real interface.

### Compact wire recipes

Every recipe starts with 320 zero bytes; listed fields are the only assigned bytes. Validate API bounds **before** encoding or opening hardware.

| Operation | Assigned bytes |
| --- | --- |
| Gain `ch, db` | `0=70, 4=13, 16=50, 17=ch-1, 18=db & ff` |
| Main output level `id, db` | `0=70, 4=13, 16=47, 17=id, 18=-db`; output IDs and range in section 14 |
| Main output mute `id, enabled` | `0=70, 4=13, 16=48, 17=id, 18=1` on / `0` off |
| Main output Dim `dim_id, enabled` | `0=70, 4=13, 16=66, 17=dim_id, 18=1` on / `0` off; Dim IDs differ from level/mute IDs |
| Pan law `law` | `0=70, 4=12, 16=24, 17=code`; `0 dB→00, −6→01, −3→02, −4.5→03` (section 16) |
| Oscillators, complete packed state `raw` | `0=70, 4=12, 16=0a, 17=raw`; preserve both oscillators/shared level/unknown bits (section 16) |
| 48V `ch, enabled` | `0=70, 4=13, 16=51, 17=ch-1, 18=1` for on or `0` for off |
| Input `ch, mode` | `0=70, 4=13, 16=4f, 17=ch-1, 18=mode` (`0` mic, `1` line, `2` instrument on CH1/2) |
| Mixer `mix_id, slot, db, pan, mute, solo` | `0=70, 4=16, 16=d4, 17=04, 18=mix_id, 19=slot, 20=-db, 21=(pan+32) OR (40 if mute) OR (80 if solo)`; IDs in section 15 |
| Routing `bank, entries[32]` | `0=70, 4=53, 16=d3, 17=41, 18=bank`, then 64 raw entry bytes at 19…82 |
| Normal query `selector, argument` | `0=74`, u32le `16` at 4, selector at 8, argument at 12 |
| Track-1 FX chain, known instances only | `0=70, 4=23, 16=d7, 17=11, 18=00`, up to four observed `[type, tag]` pairs starting at 19; remaining entry bytes through 34 zero |
| Captured Tremolo bypass/enable | `0=70, 4=14, 16=98, 17=tag, 18=35, 19=enabled` |

Hex constants above omit the `0x` prefix. Gain range is −12…65 dB; Monitor 1 volume −90…0 dB, pan −30…30. Never encode mixer flags by adding to an unvalidated pan byte. FX type codes `35`, `36`, `43`, identity preservation and query uncertainty are described in section 9; a general-purpose FX allocator is **not** established. A new controller can implement the captured FX-chain byte operations, but must not invent safe allocation rules or other track addresses.

### Decoder rules

Require report length 320, zero bytes 1…3 and the u32le value 320 at bytes 4…7 for decoded incoming families. Preserve or ignore opaque fields; do not use them as editable state. Unknown report families/selectors can be ignored without losing the session.

- `73`: Monitor 1 bus meters are at 204/205 (L/R). The 32 logical input meters occupy 208…239: channel `n` is at `207+n` (sections 17–18), before per-mix fader/pan. Raw 96 is a floor/silence value; clip/overrange encoding remains unknown.
- `73`: oscillator configuration is the packed byte at 20 (section 16); it is independent of the meter candidates at 200 onward.
- `73`: main output fields are at bytes 28, 29, 30, 32, with Dim flags at 69 (section 14). These are independent of the preamp fields.
- `73`: gain for channel `c` is signed byte `32+c`; input is raw byte `40+c`. Accept gain only within −12…65. Clear only the known flags `10` (48V) and `40` (polarity) to decode input mode; recognize 0/1, plus 2 on CH1/2. Preserve the full raw byte and all other unknown bits. Expose 48V as `bool(raw & 10)`; raw `20`/`30` remain unknown modes/flags. See section 12 for validation and inferred combinations.
- `75`, selector 4/argument mix ID 0…3 (section 15): for slot `n`, attenuation at `16+2*n`, packed pan/flags at `17+2*n`. Reject attenuation >90 or low-six-bit pan outside 2…62. Decode negative attenuation, pan offset −32, and flag bits `40`/`80`. Decode all 32 successfully before publishing the block; bytes 16–17 and 82 onward remain opaque.
- `75`, selector 3/argument bank 8…12: byte 16 must equal the requested bank. Copy 64 bytes 17…80 into the raw table. Retain unknown group codes/internal references. Other returned routing banks are outside this source-control subset.
- No `75` reply to a setting write is required by the observed protocol. Do not mark an arbitrary next incoming packet as that write's acknowledgement.

### Shared routing from scratch

Obtain banks 08…0c using the queries above. For a logical slot, inspect its entry in all four downstream banks 09…0c. If all are the same `[04,N]`, require N<32 and resolve the selectable source through entry N of bank 08. A source edit changes that upstream entry and sends **one** complete bank-08 write. If none uses `04`, require the four direct entries to agree to display a known source; an explicit edit updates the slot in all four downstream tables and sends **four** complete writes, ordered 09…0c. Reject mixed or conflicting reference paths before mutating any table. Preserve every unrelated raw entry, including unknown codes. Duplicate sources are permitted. “Source MUTE” and a mix's strip-mute flag are separate operations.

Selectable source encodings are fully specified in section 5: group/index pairs for preamp, emulated mic, computer play, ADAT, SPDIF, mute and oscillator. An index is source number minus one; mute is `[09,00]`. A source layout is global across mixes. Never assign independent source tables to Monitor 1 and headphones merely because four downstream banks exist.

A `.d8routes` file is optional local storage, not a protocol requirement: exactly five unique lines `08: HEX` through `0c: HEX`, each HEX containing 64 bytes in entry order. Comments begin `#`. Save atomically after a complete read or accepted table write; retain partial accepted progress if a later write fails. Device readback supersedes a cache on connection. GUI and CLI writers cannot assume their caches track external programs.

### Capture-free test vectors

These vectors need no original recording. All unlisted bytes are zero; total length is always 320.

1. Preamp 2 gain −12: `0=70,4=13,16=50,17=01,18=f4`.
2. Monitor 1 slot 32, −20 dB, pan +15, mute+solo: `0=70,4=16,16..21=d4 04 00 20 14 ef`.
3. Monitor 1 query: `0=74,4=10,8=04`; bank-0a query additionally uses selector `03` at 8 and `0a` at 12.
4. Synthetic `73` reply: `0=73,4..7=40 01 00 00`, bytes 33…40 = `0a 15 00 16 10 f4 fa fa`, bytes 41…48 = `02 00 01 20 00 00 01 01`. It decodes gains `[10,21,0,22,16,-12,-6,-6]`; CH1 instrument, CH2 mic, CH3 line, CH4 **unknown raw 20**, CH5/6 mic and CH7/8 line. This deliberately tests unknown-mode preservation, not a factory default. Setting CH4's input byte to `10` instead must produce Mic/48V-on, preserving the raw byte.
5. Synthetic `75` Monitor 1 reply: `0=75,4..7=40 01 00 00,8=04`. Fill each slot `n` with `reply[16+2*n]=90` and `reply[17+2*n]=32`; override byte 18 with `14`, byte 19 with `14`, byte 21 with `60`, byte 23 with `a0`, byte 28 with `0a`. Expect CH1 −20/pan−12, CH2 mute, CH3 solo, CH6 −10; all other generated strips −90/center. Setting byte 18 to `5b` or a pan byte to `01` must reject the complete block.
6. Synthetic routing reply for bank 08: `0=75,4..7=40 01 00 00,8=03,12=08,16=08`; fill bytes 17…80 with `[00,00]` pairs. It is a raw bank with all entries preamp 1. To build a complete source fixture, pair it with banks 09…0c containing `[04,N]` at slot N for N=0…31. All 32 resolve to preamp 1; changing slot 32 to preamp 2 changes only bank-08 entry 31. A separate direct fixture uses `[09,00]` in every downstream slot; changing slot 32 then produces four writes.

Also test interleaved `73`/`83` packets while waiting for `75`, a mismatched selector/index, unknown input modes, malformed/short reads, duplicate bank replies, missing replies/deadline, disconnect during initialization, and rendering/readback producing no setting writes. Preview must generate the same request shapes without any capture dependency or hardware access.

## 12. Physical preamp controls and phantom-power readback

The controlled recording `physical_preamp_gain.pcap` changes **preamp 1 on the physical interface**: select −12 dB, step up to 0 dB, select Line, Instrument, then Mic, enable 48V and disable it. The capture begins at −11 dB before the initial change to −12 dB. No master monitor/headphone control is documented in this recording.

### Independent notification evidence

There are **zero nonempty interrupt OUT reports on endpoint 01** and no `75` query replies. Nevertheless, the continuous `73` reports follow all physical actions. This establishes an independent device-state update path for these preamp controls; the observed updates do not depend on the Windows panel sending a per-change set/query report.

USB interrupt-IN requests/polling continue as normal. Initial descriptor/configuration requests are present; “zero OUT control reports” does not mean the host generated no USB traffic. The physical knob/button action timestamps were not independently recorded, so report cadence does not establish end-to-end control latency.

The file contains 5,073,883 bytes, 25,002 frames and 50.116610 seconds, with no truncated records. Its 12,495 nonempty 320-byte interrupt-IN reports consist of 6,247 `73` reports and 6,248 `83` reports. All 6,247 decoded preamp states were checked; the first/last report of each of 19 state segments was independently cross-checked with REA/TShark (38 samples).

| Time from capture start | CH1 gain at byte 33 | Input/flags byte 41 | Physical action / state |
| --- | --- | --- | --- |
| 0.020561 s | −11 | `00` | State before the first documented change |
| 1.300564 s | −12 | `00` | Set −12 dB |
| 3.032600…23.672585 s | −11…0, one dB per step | `00` | Increase gain to 0 dB |
| 26.616587 s | +2 | `01` | Select Line |
| 29.216581 s | 0 | `02` | Select Instrument |
| 32.000586 s | 0 | `00` | Return to Mic |
| 36.448579 s | 0 | `10` | Enable 48V |
| 42.232594 s | 0 | `00` | Disable 48V |

At the two 48V transitions, only byte 41 changes within the settings region 16…115: `00 → 10 → 00`. At the Line/Instrument transitions, bytes 33 and 41 change together. This demonstrates that input-mode changes can accompany gain changes; it does not establish whether gain is reset or restored from per-mode memory.

### Input-mode/flags decoding rule

The byte at `40 + channel` in a `73` report packs the known input mode and a **48V flag at bit 4 (`0x10`)**:

```text
raw_input     = report[40 + channel]
phantom_power = bool(raw_input & 0x10)
mode_code     = raw_input & ~(0x10 | 0x40)
input_type    = {0: MIC, 1: LINE, 2: INSTRUMENT}.get(mode_code)
```

The original capture establishes `10` for 48V; the later phase capture in section 22 additionally establishes `40`. Clear **only** these known flags when decoding mode. Do not mask the entire upper nibble or silently discard unknown flags: raw `20` and `30` still represent unknown input modes/flags, with the original byte preserved. Instrument remains validated only on inputs 1/2. A raw `10` means Mic with 48V on, not an unknown fourth input selection.

The 48V flag is derived directly on **CH1**. Applying the same flag to other preamp fields, or combining it with Line/Instrument, follows the inferred shared byte layout; those combinations were not exercised here. In particular, the former unknown raw `10` on CH4 in the original startup can now be interpreted as Mic/48V-on under that shared-layout inference.

This is an **incoming state rule**. It does not define a host command for switching phantom power. No such command is present in this physical-controls capture; the later application capture in section 13 establishes it. Keep the existing `4f` input-write values `00/01/02`; do not copy a packed incoming byte such as `10` into that write or invent a 48V write opcode.

### Implementation and verification

The engine now decodes input mode after removing the known flag, retains `raw_input`, and exposes `PreampState::phantom_power()`. CLI `status --json` includes `phantom_power` for each preamp. The GUI therefore retains the Mic input indication when 48V is enabled. That initial readback implementation introduced no write operation; section 13 now specifies and implements switching.

Capture-free tests cover `00/01/02`, Mic+48V (`10`), inferred mode/flag combinations (`11/12`), unknown bits (`20/30/13`) and the instrument-channel restriction. The original unknown-value vectors now use `20`, while `10` is tested as an established flag. An integration regression checks every recorded preamp status and its complete gain/mode/48V transition sequence, including the absence of endpoint-01 commands. Other preamp gains, including CH2 +21 dB and CH4 +22 dB, remain unchanged throughout the recording.

- Capture SHA-256: `a4a825dda06adff5402644fe8059be11c2c36db5d4acfede8ed6531d27c384ce`.
- Full action/state ledger: [analysis/physical/physical_preamp_gain.json](analysis/physical/physical_preamp_gain.json).
- Complete independent Evidence: [analysis/physical/physical_preamp_gain.rea.json](analysis/physical/physical_preamp_gain.rea.json).
- OUT scan Evidence: `ev_e6d1af1cbe85259c07e0e787ee7058819ec139e0088861e3b4eb0bab8af092ec`, filter `usb.endpoint_address == 0x01 && usb.data_len > 0`, zero matches after scanning to EOF.
- Selected status Evidence: `ev_2c2334f581db3aa2c11bf86b15d2da6b0c981087f5fb6737981c81795c991c53`, explicit first/last frame set for all 19 segments, all 38 matches returned. Both REA calls use no input-packet limit and `match_limit: null`, with no diagnostics.

This capture independently validates continuous physical preamp synchronization and resolves the former `10` ambiguity. Generic command acknowledgements, unsolicited mixer/routing state changes and master output controls remain separate questions. No device was accessed during this analysis or its tests.


## 13. Per-preamp 48V switching

`48v_on_off.pcap` records Windows-panel CH1 on, CH1 off, CH8 on, CH8 off. All four writes have identical framing to gain/input writes, with **opcode `51`**. The 21.539318-second capture has 10,943 complete frames and 83 nonempty endpoint-01 reports: four 48V reports and 79 incidental Monitor 1 strip writes. The mixer writes are not prerequisites or part of the 48V command.

Start with exactly 320 zero bytes and assign:

| Offset | Value |
| --- | --- |
| 0 | `70` |
| 4 | `13` (same captured framing as gain/input; length interpretation remains a hypothesis) |
| 16 | `51` |
| 17 | preamp number minus one (`00`…`07`) |
| 18 | `01` to enable, `00` to disable |

All other bytes stay zero, including 19…319. This is an explicit Boolean **set**, not a toggle; repeated on/off requests retain the selected state. Validate channels 1…8 before encoding. Do not send the incoming packed flag `10` as the outgoing value. No gain, input-selection, routing, mixer, unlock or subscription command is needed.

| Action | OUT frame / time | Bytes 16…18 | First changed `73` frame / time | Input/flags change |
| --- | --- | --- | --- | --- |
| CH1 on | 1467 / 2.917272 s | `51 00 01` | 1473 / 2.927288 s | byte 41 `00 → 10` |
| CH1 off | 2915 / 5.811119 s | `51 00 00` | 2923 / 5.823317 s | byte 41 `10 → 00` |
| CH8 on | 5229 / 10.434772 s | `51 07 01` | 5237 / 10.447300 s | byte 48 `00 → 10` |
| CH8 off | 7631 / 15.142679 s | `51 07 00` | 7637 / 15.151320 s | byte 48 `10 → 00` |

The first changed states follow the writes by 10.016, 12.198, 12.528 and 8.641 ms respectively. These are observed host-capture intervals, not a guaranteed latency or a dedicated acknowledgement. Every gain and the other preamp mode/flag bytes remain unchanged across these four transitions. Both affected inputs are Mic throughout. CH1 and CH8 addressing/readback are directly verified; CH2…7 use the contiguous shared preamp layout. Enabling 48V while Line/Instrument is selected, and the device's behavior when subsequently changing mode, remain unmeasured. Do not automatically switch mode or gain when a user edits 48V.

The engine API is `Command::phantom(Channel, bool)` with its own per-channel queue key. The GUI exposes one immediate `48V` button per preamp, populated from the startup/periodic `73` flag. It is disabled until synchronized, sends only the affected command, and reconciles pending/recent drafts against observed state using the same bounded wait as gain/input. Refresh/readback never writes 48V. The CLI provides `d8ctl phantom 1 on`, `d8ctl phantom 8 off`, and explicit `all`; `--dry-run --json` shows exact reports without opening hardware. A successful write is not reported as device-confirmed.

Capture-free vectors: CH1 on has nonzero bytes `0=70,4=13,16=51,18=01`; CH8 off has nonzero bytes `0=70,4=13,16=51,17=07`. Both are 320 bytes. A synthetic device applies the Boolean to only bit `10` of the selected preamp's raw status and queues a `73` notification, preserving gain, mode and other channels. This models the captured Mic transitions; inferred mode combinations are not hardware claims.

- Capture SHA-256: `4db736afea3880d10c40a2755931e31b946e7481551fd98580c4ede09cf92f0b`.
- Ledger: [analysis/physical/48v_on_off.json](analysis/physical/48v_on_off.json).
- Independent packet Evidence: [analysis/physical/48v_on_off.rea.json](analysis/physical/48v_on_off.rea.json), EOF scan with all 83 nonempty OUT reports.


## 14. Main monitor/headphone output level, mute and Dim

`Captures/main_volumes.pcap` is labelled with the same eight actions for **Monitor 1**, **Monitor 2**, **Headphones 1**, then **Headphones 2**: volume −96, −60, −30, 0 dB; mute on/off; Dim on/off. These are the four hardware output controls, independent of the 32 input strips of any internal mix. A main output ID does not identify a mix-query index or establish other mixer addresses.

### Complete write specification

Every command starts with **320 zero bytes**. Assign byte 0=`70`, byte 4=`13`, byte 16=opcode, byte 17=target ID and byte 18=value. Leave all other bytes zero. As for preamp commands, the interpretation of the u32 field at 4 as a meaningful length remains a hypothesis; its captured bytes are fixed here.

| Control | Opcode | Byte 18 |
| --- | --- | --- |
| Output volume | `47` | unsigned attenuation: `-volume_db` (`60`, `3c`, `1e`, `00` for −96, −60, −30, 0 dB) |
| Output mute | `48` | `01` enabled / `00` disabled |
| Output Dim | `66` | `01` enabled / `00` disabled |

**Target IDs depend on the command family:**

| Output | Volume/mute ID at 17 | Dim ID at 17 | `73` level/mute byte | `73` Dim mask at byte 69 |
| --- | --- | --- | --- | --- |
| Monitor 1 | `00` | `02` | 28 | `04` |
| Monitor 2 | `04` | `04` | 32 | `10` |
| Headphones 1 | `01` | `00` | 29 | `01` |
| Headphones 2 | `02` | `01` | 30 | `02` |

Use an explicit mapping table, not the order of GUI knobs. In particular, Monitor 2 is volume/mute ID **04**, and Monitor 1 is Dim ID **02**. Volume/mute ID03 is subsequently identified as Line Out in section 20. Dim ID03 remains unidentified. Preserve unrelated fields; do not write them.

Each setting is its own scalar write, with no companion state to include. Volume does not require a mute/Dim write and vice versa. These Boolean commands set explicit state; the captured on/off values are not a single toggle opcode. The engine now exposes `Command::output_level(output, OutputLevel)`, `Command::output_mute(output, bool)` and `Command::output_dim(output, bool)` with separate per-output keys. The GUI uses these scalar writes for its four main-output controls. `Output` is independent of the internal `Mix` enumeration, and `OutputLevel` validates the adopted −96…0 dB range before encoding.

The four captured level points are exact. Whole-dB interpolation and the inclusive software range **−96…0 dB** follow the attenuation pattern; adjacent steps/fractional behavior were not measured. This differs from internal mixer-strip volume (−90…0 dB). Validate a chosen API range before encoding; negative values must not be encoded as signed i8 here. Dim's attenuation depth is **unknown**; no depth parameter or fixed −20 dB assumption is established.

### Incoming state and synchronization

All 13,524 periodic `73` reports were checked. With the normal 320-byte incoming framing (`73 00 00 00 40 01 00 00`), only the following fields among bytes 16…115 vary during the labelled sequence: **28, 29, 30, 32 and 69**. The preamp settings at 33…48 remain unchanged throughout.

For each output's level/mute field, the volume sequence is `60 → 3c → 1e → 00`; mute at 0 dB changes it `00 → 80 → 00`. Therefore bit `80` represents mute. The natural packed interpretation is:

```text
raw_output = report[level_mute_offset[output]]
muted      = bool(raw_output & 0x80)
volume_db  = -(raw_output & 0x7f)
dimmed     = bool(report[69] & dim_mask[output])
```

**Confidence boundary:** mute was exercised only at 0 dB. Retention of nonzero attenuation while muted, and changing volume while muted, remain untested. The low-seven-bit formula for muted nonzero levels is an inference; do not claim that combination was validated. Values outside an adopted −96…0 range should remain unknown. Dim on/off is directly observed as `00 ↔ 04`, `00 ↔ 10`, `00 ↔ 01`, and `00 ↔ 02` at byte 69, with no change in the stored output level. Simultaneous Dim bits were not exercised, so independent combinations are inferred. Keep the raw flags byte and preserve unrelated unknown bits when decoding.

These fields arrive continuously without any new query or subscribe report: there are **no `74` requests or `75` replies** in this recording. An implementation can obtain these output states from its first valid `73` snapshot and follow subsequent reports, sharing the existing read loop. This recording observes Windows-panel changes; physical output knob/button notifications are still unverified. No generic write echo or acknowledgement packet has been identified.

All 32 actions produce exactly the predicted next state segment, preserving other outputs and preamps. The first changed `73` appears **8.372…15.854 ms** after the corresponding OUT submission. Reports immediately following a write can still contain old state. Treat write acceptance and observed state separately, protect queued/recent drafts, then reconcile with a bounded wait. These measured host timestamps are not guaranteed latency.

The initial unlabelled output bytes are `[25,0f,2d,32]` in Monitor 1, Headphones 1, Headphones 2, Monitor 2 order; byte 69 is zero. Under the derived encoding these mean −37, −15, −45, −50 dB, all unmuted/undimmed. They are not defaults and their numeric settings were not independently supplied by the user. Final observed output state is 0 dB/unmuted/undimmed for all four.

### Capture-free examples

Every example is 320 bytes, with only the listed offsets assigned:

- Monitor 1 −96 dB: `0=70,4=13,16=47,17=00,18=60`.
- Monitor 2 −30 dB: `0=70,4=13,16=47,17=04,18=1e`.
- Headphones 2 mute on: `0=70,4=13,16=48,17=02,18=01`.
- Monitor 1 Dim on: `0=70,4=13,16=66,17=02,18=01`.
- Headphones 1 Dim off: `0=70,4=13,16=66,17=00,18=00`.

A synthetic `73` uses the normal incoming header, with bytes 28=`3c`, 29=`00`, 30=`80`, 32=`1e`, 69=`04`. It represents Monitor 1 −60 dB/Dim on, Headphones 1 0 dB, Headphones 2 muted at the captured zero-attenuation case, and Monitor 2 −30 dB. Other unassigned synthetic fields are zero, not a recommendation to write defaults. Use the mapping table rather than inferring output identities from byte adjacency.

### Evidence and reproducible offline checks

The capture is 10,995,393 bytes, 54,172 complete pcap frames, 108.227665 seconds. It contains 32 nonempty 320-byte interrupt OUT submissions and 27,048 nonempty 320-byte interrupt IN reports (13,524 each of `73` and `83`). No pcap record is truncated. `83` does not expose a validated output-setting field here; its changing values must not be confused with stored levels or used to infer Dim depth.

- SHA-256: `a47a086cda7acd8be94ff150212f3589063a6b74f2b4b5208b04105cf7b8d2e3`.
- Ledger with all write bytes, first changed readbacks and 33 state segments: [analysis/outputs/main_volumes.json](analysis/outputs/main_volumes.json).
- Complete OUT Evidence: [analysis/outputs/main_volumes.out.rea.json](analysis/outputs/main_volumes.out.rea.json), `ev_722a5390d1322575078aae3c2e8d011b1875f1c393b42fa6722495e2ae3fcc68`; EOF scan, all 32 matches.
- Independent first/last samples from every state segment: [analysis/outputs/main_volumes.status.rea.json](analysis/outputs/main_volumes.status.rea.json), `ev_86844583533f39b1ec0f6d497cfa933215150d2e9a39a82e09e13b3f4e04675a`; 66 complete matches, same capture digest, no diagnostics.
- Reproduce all 32 full-report comparisons and all 13,524 state checks without hardware: `python3 -B analysis/outputs/analyze_main_volumes.py Captures/main_volumes.pcap --output /tmp/main-volumes-check.json`.

Reamp mode, stereo linking, other output IDs, Dim depth, simultaneous flags and nonzero-volume mute behavior remain explicit follow-ups. The subsequent engine/GUI implementation matches all 32 captured writes and all 13,524 status reports offline. It adds no new startup queries: `Incoming::Status` decodes preamps and outputs from the existing `73` stream, and unknown level values remain explicit. The preview models scalar edits and independent Dim bits; that model does not strengthen the unverified hardware combinations above. Reamp is a labelled preview-only UI interlock, with no command encoder or live mode readback. No hardware was accessed during implementation/testing.


## 15. Four independent internal mixes

The labelled `ch1vol_different_mixes.pcap` resolves the remaining **strip-write IDs**. It contains exactly three nonempty OUT reports, each 320 bytes; they match all bytes of the existing mixer format, changing the mix ID and requested attenuation:

| Mix | Write ID at offset 18 | OUT frame / capture time | Slot 1 payload at 16…21 |
| --- | --- | --- | --- |
| Monitor 1 | `00` | established by earlier volume/pan/mute/solo recordings | `d4 04 00 slot attenuation packed` |
| Monitor 2 | `03` | 4181 / 8.337720 s | `d4 04 03 01 14 20` (−20 dB, centered) |
| Headphones 1 | `01` | 7181 / 14.335138 s | `d4 04 01 01 1e 20` (−30 dB, centered) |
| Headphones 2 | `02` | 9473 / 18.915571 s | `d4 04 02 01 28 20` (−40 dB, centered) |

These are **internal mix IDs**, separate from main-output controls (section 14). In particular, Monitor 2 uses strip ID **03**, main-output level/mute ID **04**, and main-output Dim ID **04**. Do not share one enumeration across these command families.

### Standalone command and readback rules

Build a 320-byte zero-filled strip report: `0=70, 4=16, 16=d4, 17=04, 18=mix_id, 19=slot, 20=-volume_db, 21=(pan+32)|(mute?40:0)|(solo?80:0)`. Slots are one-based 1…32, volume −90…0 dB, pan −30…30, all integer steps. The last byte packs pan in low six bits, mute at bit 6 and solo at bit 7. Every write contains **all four companion values** for that mix/slot; changing volume must preserve its own pan/mute/solo. The same slot in another mix is independent. Never initialize companion values from another mix or from defaults.

**Captured versus inferred:** the new recording directly validates slot-1 volume writes, centered pan and clear flags on all three additional IDs. Pan sweeps and mute/solo changes are directly captured on Monitor 1. Applying that identical packed format and slot range to the other three mixes is the explicitly accepted extrapolation; no new per-control hardware experiment was performed. Main-output mute/Dim flags are unrelated to strip mute/solo.

Both startup recordings already contain requests `selector=04, argument=00…03` and structurally identical `75` replies. Query reports are 320 zero-filled bytes with `0=74,4=10,8=04,12=mix_id`; selector and argument are u32 little-endian fields. Replies echo those fields; for slot `n`, decode attenuation at `16+2*n` and pan/mute/solo at `17+2*n` as in section 10. Bytes 16–17 and bytes 82 onward remain opaque. Mapping a named mix to the **same ID** in this query domain is inferred from the shared `04` domain, observed ID set and matching 32-strip structures; only Monitor 1 has independently labelled startup values. A future labelled refresh can independently strengthen that association. Do not reuse the main-output IDs.

Connection/Refresh now issues **nine queries**: four mixes plus the five shared routing banks. Validate every 32-strip block before publishing the completed snapshot. Require all four distinct mix IDs, all five routing banks and a valid preamp report; missing/malformed blocks keep controls unavailable. Match both reply fields, so a Headphones 1 reply cannot satisfy Monitor 2. Refresh replaces all four mix snapshots while editing is disabled. Unsolicited strip changes from external writers remain undecoded; use Refresh for them. Tab changes send nothing.

### Implemented separation

- Engine: `Mix::{Monitor1,Monitor2,Headphones1,Headphones2}`, explicit `id()` mapping, `Command::mixer`, `Query::mixer`, and `DeviceSnapshot::mixes[mix.index()]`. Array order follows IDs (Monitor 1, Headphones 1, Headphones 2, Monitor 2); `Mix::ALL` is display order (Monitor 1, Monitor 2, Headphones 1, Headphones 2). Incoming blocks retain their mix identity. Queue coalescing keys include both mix and slot.
- GUI: four tabs with 32 strips each. Level/pan/mute/solo drafts, scroll state and widget IDs are independent per mix. Ctrl-click M/S clears only that mix. All four tabs use **one shared source-routing model**, so duplicate sources and global channel assignments retain the established behavior. Readback, tab rendering and source labels never write defaults.
- CLI: `d8ctl mixer monitor2 1 -20 0`, `d8ctl mixer headphones1 32 -30 15 --mute`, `d8ctl mixer headphones2 1 -40 -15 --solo`. Aliases `mon1`, `mon2`, `hp1`, `hp2` and singular `headphone1/2` are accepted. Each call explicitly supplies complete strip state; omitted flags mean false, as before. `status --json` adds a `mixes` object keyed by canonical mix names and retains `monitor1` as a compatibility alias. Text status lists all four mixes; dry-run status prints only the nine queries.
- Synthetic preview: separate 32-state arrays for each mix, correct `75` reply identities and isolated write destinations. It supports all four tabs and Refresh without USB access or capture dependencies.

### Verification and evidence

The new capture has 2,117,797 bytes, 10,440 complete frames and duration 20.844037 s. Its 5,211 nonempty IN reports are 2,605 `73` and 2,606 `83`; no `75` readback appears in this recording. This is not a write-echo capture.

- SHA-256: `4e84b4a0a1fc6b345acefe393cfdd9170bd23d1381d27f6c5d1b027df4c65a33`.
- Ledger: [analysis/mixer/ch1vol_different_mixes.json](analysis/mixer/ch1vol_different_mixes.json).
- Full independent Evidence: [analysis/mixer/ch1vol_different_mixes.rea.json](analysis/mixer/ch1vol_different_mixes.rea.json), `ev_9b97e166bede61206de29c41d3dec0c14fe7e6e61a0fefc728a1531849485d9f`, EOF scan with all three matching OUT reports.
- Golden comparisons verify every byte of all three writes. Both startup captures are checked for all four query shapes and all 32 decoded states in each block. Capture-free tests exercise independent companion flags, slots 1/32, query identity, a missing mix preventing readiness, same-slot queue isolation, simulated roundtrip/refresh and GUI tab rendering without writes.

This mix-ID work is independent of the main-output controls subsequently implemented in section 14. Live Monitor 2/Reamp switching remains undecoded. No real device was opened or written during this implementation/testing.


## 16. Oscillator configuration, selectable pan law and meter leads

The labelled `pan_law.pcap`, `osc1.pcap` and `osc2.pcap` establish two short scalar command families. This investigation adds protocol documentation and offline evidence only; no oscillator, pan-law or meter controls are implemented by it.

### Pan-law command

Start with exactly 320 zero bytes; assign `0=70, 4=12, 16=24, 17=selector`. All remaining bytes, including 18…319, stay zero. The captured meaningful length field is `12 00 00 00` (18 decimal), unlike the 19-byte preamp/output commands. Byte 17 is the value; there is **no channel or mix address** in this command.

| Selected pan law | Byte 17 |
| --- | --- |
| 0 dB | `00` |
| −6 dB | `01` |
| −3 dB | `02` |
| −4.5 dB | `03` |

These are non-linear enum IDs; never encode the dB amount directly or assume enum order follows attenuation. The five actions are −6, −4.5, −3, 0, −3 dB, at OUT frames 1805, 3787, 6113, 8059, 10205. There are no additional OUT reports or `75` replies. Every byte in the `73` settings region 16…115 remains constant throughout this capture, so a dedicated pan-law state field is **not established**. A future implementation may explicitly set a chosen law, but cannot present a fabricated readback value. Its exact device/mix scope is not addressed in the message; several anonymous stereo candidate pairs respond together. The full pan curve at intermediate positions remains unmeasured.

### One shared oscillator configuration byte

Start with 320 zero bytes; assign `0=70,4=12,16=0a,17=raw_config`. All other bytes remain zero. There is no separate oscillator index field: **one packed byte contains both oscillators plus their shared level**.

| Bit(s) | Mask | Captured meaning |
| --- | --- | --- |
| 0 | `01` | OSC1: set = 440 Hz, clear = 1 kHz |
| 1 | `02` | Unknown; preserve |
| 2 | `04` | OSC2: set = 440 Hz, clear = 1 kHz |
| 3 | `08` | Unknown; preserve |
| 4…5 | `30` | Shared level enum, below |
| 6 | `40` | OSC1 mute: set = muted |
| 7 | `80` | OSC2 mute: set = muted |

| Shared level | Packed level bits |
| --- | --- |
| 0 dBFS | `00` |
| −6 dBFS | `10` |
| −12 dBFS | `20` |
| −18 dBFS | `30` |

These four levels and two frequencies are the captured choices; do not extrapolate a continuous oscillator gain range or additional frequencies/waveforms. The notes identify sine wave only. Bits 1/3 might belong to wider internal fields, but their meaning was not exercised. Preserve them rather than clearing them.

For a future controller, obtain `raw_config` from the current `73` report at **offset 20**. Edit only the selected mask, then write the complete resulting byte:

```text
set shared level: raw = (raw & ~0x30) | level_bits[level_dbfs]
set OSC1 mute:    raw = (raw & ~0x40) | (0x40 if muted else 0)
set OSC2 mute:    raw = (raw & ~0x80) | (0x80 if muted else 0)
set OSC1 freq:    raw = (raw & ~0x01) | (0x01 if hz == 440 else 0)
set OSC2 freq:    raw = (raw & ~0x04) | (0x04 if hz == 440 else 0)
```

Validate the selected enum first. Every setting write must preserve the other oscillator, the shared level, and unknown bits. Use **one shared pending configuration/draft and queue key**, merging edits across both oscillators; coalescing independently by oscillator could overwrite newer companion changes. Readback/population must send no writes, and a missing initial raw state must not fall back to a default byte. Pending-draft protection should compare the shared configuration with periodic readback, as for other settings.

### Captured sequences and state readback

The OSC1 capture begins with `raw_config=20`: both oscillators unmuted, both 1 kHz, shared level −12 dBFS, unknown bits clear. Its 12 writes are:

```text
60 20 60     # OSC1 mute, unmute, mute
61 60 61 60  # OSC1 440 Hz, 1 kHz, 440 Hz, 1 kHz
70 60 50 40 50  # shared level −18, −12, −6, 0, −6 dBFS
```

The OSC2 capture begins at `50`: OSC1 muted, OSC2 unmuted, both 1 kHz, shared level −6 dBFS. Its writes are:

```text
d0 50 d0     # OSC2 mute, unmute, mute; OSC1 stays muted
d4 d0 d4 d0  # OSC2 440 Hz, 1 kHz, 440 Hz, 1 kHz
f0 e0 d0 c0 d0  # shared level −18, −12, −6, 0, −6 dBFS
```

All **12,522 `73` reports across the oscillator captures** match 13 expected state segments per file at offset 20. The remaining settings-region bytes 16…115 stay unchanged. Every new configuration appears 8.239…15.328 ms after its OUT write. This is periodic state observation, not a generic transaction acknowledgement. There are no queries or `75` replies in these three captures.

The initial states are captured values, not device defaults. All frequency and level changes occur **after the final mute action** in each file. OSC1 remains muted during its frequency/level sweep; in OSC2's sweep, both oscillators remain muted. This limits how these recordings can calibrate sustained signal meters.

### Meter candidates: observations, not a finished decoder

In `pan_law.pcap`, six `73` bytes form three anonymous equal-valued pairs:

| Offsets | Initial / law 0 | Law −6 | Law −4.5 | Law −3 |
| --- | --- | --- | --- | --- |
| 200, 201 | 42 | 48 | 47 | 45 |
| 202, 203 | 52 | 58 | 57 | 55 |
| 206, 207 | 32 | 38 | 37 | 35 |

The +6/+5/+3 shifts are consistent with quantized positive attenuation values responding to pan-law changes. They do not establish exact audio attenuation, the display rounding rule, or the physical output/channel labels. The stable candidate changes occur 57.894…113.229 ms after the pan-law writes; this timing is not pan-law state readback latency.

In `osc1.pcap`, those six bytes plus offset 208 have stable active values `[45,45,55,55,35,35,12]`. OSC1 mute takes them to `[96,96,96,96,96,96,96]`; unmute restores the original values, and the next mute returns to 96. Offset 209 stays 96. A positive dB-attenuation scale with a silence floor of 96 is a **promising inference**, not yet a validated meter definition. The `73` family therefore contains signal-responsive candidate fields; meter investigation must inspect it as well as `83`.

There are also brief exceptions: at OSC1's 0 dBFS selection, frames 20875…20891 show `[42,42,52,52,32,32,9]` for five reports (about 40 ms), despite its mute flag remaining set. The OSC2 capture has two similar five-report bursts at frames 1401…1417 and 4705…4721, with last values 8 and 9 respectively. Their cause, relationship to meter ballistics and any audio significance are **unknown**. Do not infer audible leakage or invent a clip event from these raw bytes. The ledger retains these transients rather than filtering them away.

These three initial captures alone do not establish source assignment, channel-array stride, stereo order, pre/post-fader position, peak/RMS behavior, clip encoding or the complete scale. The later CH1 study in section 17 confirms the Monitor 1 L/R pair and calibrates a signal-level field. `83` does not show a validated corresponding control/level field in the stable comparison windows. These captures are useful preparation but do not justify activating the GUI meter placeholders yet.

### Next controlled meter capture

Use the available shared levels, rather than the previously suggested uncaptured −60/−40 oscillator settings. Keep a known pan law (0 dB is convenient), OSC1 at 1 kHz, only CH1 assigned to OSC1, its fader at 0 dB/pan center, no FX, and fixed output controls. **Unmute OSC1**, then hold −18, −12 and −6 dBFS for about five seconds each, ending with mute. Record actual displayed meter readings and all starting settings. A separate fader/pan sweep with the oscillator fixed then identifies the tap point and left/right mapping. Keep listening outputs at a safe physical level during test tones.

### Evidence and reproducible validation

| Capture | Bytes / frames / duration | OUT | `73` / `83` |
| --- | --- | --- | --- |
| `pan_law.pcap` | 2,289,941 / 11,288 / 22.542814 s | 5 | 2,817 / 2,816 |
| `osc1.pcap` | 4,829,471 / 23,798 / 47.531027 s | 12 | 5,941 / 5,940 |
| `osc2.pcap` | 5,349,963 / 26,362 / 52.659842 s | 12 | 6,581 / 6,582 |

All pcap records are complete. All 29 outgoing reports match the standalone byte recipes in full, including all zero padding. Checks cover 15,339 `73` reports, pan-law candidate segments and both oscillator state sequences. Independent REA/TShark evidence verifies 115 complete sampled reports: all 29 OUT reports, 64 first/last state samples and 22 additional candidate/transient samples.

- Ledger and capture hashes: [analysis/oscillators/controls.json](analysis/oscillators/controls.json).
- Reproduce without USB access: `python3 -B analysis/oscillators/analyze_controls.py --output /tmp/oscillator-pan-check.json`.
- Complete Evidence files: `analysis/oscillators/{pan_law,osc1,osc2}.{out,status}.rea.json`, plus `osc1.candidates.rea.json` and `osc2.candidates.rea.json` in the same directory. The ledger retains all Evidence IDs and each producer's limitations.
- OUT Evidence IDs: pan law `ev_75dd9fa45bee754357dbf426a4ea095dff8b8f5efe2c1e7dcc6b7c1184f90a4f`; OSC1 `ev_98e203755720c45906a83a7e3781996bf891ebbe9b8d992a1f909167d1cf8dae`; OSC2 `ev_b0942a4a609f5c93f9b53b51bf1c940f245b9fff27facb1d99e8f22e882ee03a`.

No hardware was opened or written, and no app source or meter behavior was changed by this analysis.


## 17. CH1 signal calibration and Monitor 1 stereo meters

`ch1_meters.pcap` records the labelled setup **CH1 assigned to OSC1, CH1 fader −10 dB/pan center, oscillator level 0 dBFS**. The actions are OSC1 unmute/mute/unmute; shared oscillator level −18/−12/−6 dBFS; CH1 pan −30/+30/+10; then CH1 fader −20 dB. The four strip writes are `d4 04 00`, independently identifying the edited mix as Monitor 1. Other source assignments, FX state and displayed numerical meter readings were not supplied, so do not assume additional isolation beyond the notes.

### Established incoming fields

All offsets below are zero-based within a **320-byte `73` report**, with the usual `73 00 00 00 40 01 00 00` header.

| Offset | Derived meaning | Evidence boundary |
| --- | --- | --- |
| 204 | Monitor 1 stereo bus **left** level | Follows its CH1 fader; hard-left pan retains left while right falls to the floor |
| 205 | Monitor 1 stereo bus **right** level | Hard-right pan reverses the two fields |
| 208 | CH1 logical input level, unaffected by its fader/pan | Tracks the four oscillator settings exactly; the subsequent routing capture in section 18 establishes the channel association |
| 209 | Constant 96 in this capture | Section 18 subsequently establishes this as the CH2 input meter |

The derived scale is approximately **negative dBFS as positive integer attenuation**, not linear amplitude. At byte 208, generator settings 0, −18, −12 and −6 dBFS give raw `0`, `18`, `12`, `6`. Muting OSC1 gives raw `96`, which is therefore a floor/silence code. Do not report it as a precise measured −96 dBFS: silence and below-floor levels are not distinguished here. Intermediate integer codes use the inferred same scale; only the captured values are calibrated. Codes above 96, clipping/overload flags and any sentinel variants remain unknown.

A bounded future decoder can expose `dbfs≈-raw` for observed in-range levels and a separate `at_floor` state for raw 96, retaining the raw byte. It must not light a clip indicator merely because raw is zero. Peak-versus-RMS behavior, display rounding and amplitude accuracy are not independently measured by these test tones.

### Settled calibration table

All rows refer to Monitor 1 CH1. Fader stays −10 dB until the final row; oscillator frequency stays at the captured 1 kHz setting. Both oscillator mute flags initially are set; the first action clears only OSC1's mute flag.

| Action / settled state | Byte 208 | Left 204 | Right 205 |
| --- | --- | --- | --- |
| OSC1 muted | 96 | 96 | 96 |
| OSC1 unmuted, 0 dBFS, center | 0 | 13 | 13 |
| OSC1 −18 dBFS, center | 18 | 31 | 31 |
| OSC1 −12 dBFS, center | 12 | 25 | 25 |
| OSC1 −6 dBFS, center | 6 | 19 | 19 |
| OSC1 −6, pan −30 | 6 | 16 | 96 |
| OSC1 −6, pan +30 | 6 | 96 | 16 |
| OSC1 −6, pan +10 | 6 | 22 | 18 |
| OSC1 −6, pan +10, fader −20 | 6 | 32 | 27 |

The center/full-pan difference is consistent with −3 dB center attenuation and unity at the endpoints. No pan-law selection occurs in this recording; −3 dB is an inference supported by these readings and the preceding pan-law capture, not a newly decoded pan-law readback field. Do not fit an exact pan curve from these few points.

Moving the fader from −10 to −20 changes left attenuation by 10 codes and right by 9 codes. Treat this as evidence of coarse/unknown rounding or level quantization, rather than forcing exact arithmetic in a decoder or synthesizing meter readings from control values. Actual Windows meter display values were not supplied.

The output-control state at `73[28]` remains 62 (Monitor 1 output master −62 dB) and Dim flags at byte 69 remain zero throughout. Meter readings matching the CH1 signal/fader/pan without that additional 62 dB are consistent with a **bus tap before the final output master**. A controlled master/Dim change with a steady tone is still needed to independently verify that tap relationship.

### Update timing and retained transitions

The file contains 7,466 `73` and 7,465 `83` reports over 59.732274 seconds—approximately 125 reports/s per family. Ten outgoing messages are exactly the expected six oscillator configurations and four Monitor 1 strip writes. No query, subscription or `75` reply appears.

The monitored bytes 200…209 form 14 exact state segments, including three five-report intermediate plateaus during the pan steps:

- Pan left: `L=19,R=19 → L=16,R=19 → L=16,R=96`.
- Pan right: `L=16,R=96 → L=16,R=16 → L=96,R=16`.
- Pan +10: `L=96,R=16 → L=22,R=16 → L=22,R=18`.

Each intermediate plateau lasts about **40 ms**. The pattern is consistent with independent meter hold/decay or asynchronous updates; the capture does not distinguish these mechanisms. Packets contain both bytes, but their signal-time history should not be assumed atomic. Fully settled vectors appear 52.238…130.241 ms after their corresponding writes; these are observed host timestamps, not guaranteed meter latency. Raw reports continue at roughly 8 ms intervals even when these meter values repeat.

No `83` field follows the calibrated oscillator/fader/pan changes in the same manner: its changing values at 16/18 fluctuate near the floor. That bounded result does not establish that `83` contains no other meters.

### Other meter assignments remain separate

The other three pairs follow oscillator level but **do not respond to the Monitor 1 CH1 pan/fader changes**:

| Pair | At oscillator 0 / −18 / −12 / −6 dBFS | Possible association |
| --- | --- | --- |
| 200/201 | 33 / 51 / 45 / 39 | Headphones 1, if the earlier −30 dB CH1 fader remains in effect |
| 202/203 | 43 / 61 / 55 / 49 | Headphones 2, if its earlier −40 dB setting remains |
| 206/207 | 23 / 41 / 35 / 29 | Monitor 2, if its earlier −20 dB setting remains |

Those names are **inferred from historical fader settings**, not independently isolated by this file. One labelled CH1 fader change in each other mix with a steady tone can confirm their destinations.

This CH1-only capture did not by itself distinguish a dedicated OSC1/source meter from a logical CH1 meter. The subsequent CH2/CH32/CH8 routing capture in section 18 resolves this: the field moves with the assigned channel, establishing `207+channel` for the shared 32-input meter block. Direct calibration of additional source types remains useful, but no per-source address lookup is required for these logical input bars.

### Evidence, validation and implementation scope

- Capture: 6,066,959 bytes; 29,894 complete pcap frames; 59.732274 seconds. No truncated records.
- SHA-256: `c4c3120945a55be41aa5be634e1321b7ef960c9c8455c64d71688a8f6c881a95`.
- Ledger: [analysis/meters/ch1_meters.json](analysis/meters/ch1_meters.json), including all ten complete OUT reports, 14 meter segments, seven oscillator-state segments, settled windows and confidence boundaries.
- Independent OUT Evidence: [analysis/meters/ch1_meters.out.rea.json](analysis/meters/ch1_meters.out.rea.json), `ev_e6213609e1badc42108e48e1114f9cf11d98ddcdb5192ddbd2cfd681bc5704e1`, EOF scan, ten matches.
- Independent status Evidence: [analysis/meters/ch1_meters.status.rea.json](analysis/meters/ch1_meters.status.rea.json), `ev_06da50d9bceadddc701b160a0c4f5d19099d712f471d99513c58d924a1062216`, all 40 selected first/last state samples, including intermediate plateaus. Same capture hash; no diagnostics.
- Reproduce the full-report comparisons, all 7,466 status checks and all 50 independent byte comparisons without USB access: `python3 -B analysis/meters/analyze_ch1.py --output /tmp/ch1-meter-check.json`.

This investigation updates analysis/documentation only. The current engine/GUI meter placeholders are unchanged. Section 18 subsequently establishes the logical input-meter array. Remaining stereo assignments, clip semantics and meter ballistics stay open; no hardware was accessed during the analysis.


## 18. Shared 32-channel input-meter block

`ch2_ch32_meters.pcap` resolves the channel/source ambiguity from section 17. The notes specify preamps unassigned to reduce noise, OSC1 running at −6 dBFS, then CH2 assign OSC1, CH2 unassign, CH32 assign OSC1, and finally CH8 assign OSC1. **CH32 stays assigned when CH8 is added**, giving a useful duplicate-source test.

### Standalone input-meter decoder

For a valid 320-byte `73` report, the logical input meter for channel `n` (1…32) is:

```text
raw = report[207 + n]             # contiguous bytes208…239
raw == 96: floor/silence          # not a precise measurement of -96 dBFS
raw < 96:  level_dbfs ≈ -raw      # calibrated/inferred integer attenuation scale
raw > 96:  unknown/reserved       # retain raw; no invented clip interpretation
```

Validate the normal incoming header `73 00 00 00 40 01 00 00` before using these offsets. The scale is calibrated by the previous CH1 oscillator sweep at raw 0/6/12/18, and by −6 dBFS at CH2/CH8/CH32 here. The one-byte stride and complete 32-field span are strongly supported by these four positions, including the endpoint; intermediate channels follow the same contiguous-layout inference. Exact rounding and non-oscillator calibration remain unmeasured.

| Channel | Offset | Stable value with OSC1 at −6 dBFS |
| --- | --- | --- |
| CH1 | 208 | Previously 6 when assigned; stays 96 throughout this capture while unassigned |
| CH2 | 209 | 6 while assigned, then 96 after unassignment |
| CH8 | 215 | 6 after the final assignment |
| CH32 | 239 | 6 after assignment, remaining 6 when CH8 is also assigned |

Byte 208 stays at 96 in **every one of the 3,943 `73` reports**, despite OSC1 being active on the other channels. This rules out its being a fixed OSC1 meter. With both CH8 and CH32 assigned to OSC1, both 215 and 239 independently read 6. Duplicate sources therefore need neither a shared single meter address nor source-specific lookup for these logical strip meters.

The block is associated with the **shared input channels after source assignment**, before the per-mix volume/pan controls tested in section 17. A UI can reuse the same input-meter array across all four mix tabs, retaining separate fader/pan/mute/solo state. This does not identify 128 independent post-fader meters. The tap relative to strip mute, FX and other processing is not fully measured.

A future implementation should use measured input bytes, not compute them from fader positions. Keep USB reading continuous and pass current meter snapshots to the GUI at a bounded refresh rate. Preview should explicitly model synthetic levels or keep meters unavailable; an all-zero fake report must not accidentally present 32 full-scale inputs. This investigation changes no runtime app behavior.

### Routing and stable meter states

The four logical actions produce seven complete routing writes:

| Action | OUT frames | Routing path | Settled non-floor input meters |
| --- | --- | --- | --- |
| CH2 assign OSC1 | 2917 | Bank08 entry2=`0a 00` | CH2=6 |
| CH2 unassign | 6571 | Bank08 entry2=`09 00` | None |
| CH32 assign OSC1 | 10615,10619,10623,10627 | Direct entry32=`0a 00` in banks09…0c | CH32=6 |
| CH8 also assign OSC1 | 14681 | Bank08 entry8=`0a 00`; CH32 retained | CH8=6 and CH32=6 |

All writes preserve every other raw routing entry. Unused entries in bank08 still contain `00 00`; they are not proof that an active logical slot is assigned preamp1. Source resolution must follow the downstream reference tables, as in section 5.

Fully settled input vectors appear 96.843, 113.078, 59.443 and 34.198 ms after the last write of each logical action. The CH32 action completes four routing-bank writes before its input level appears. Timing is observed, not guaranteed.

There is a retained five-report intermediate state after CH2 unassignment: frames 6609…6625 still show CH2=6 and briefly show raw7 at CH4's offset211, followed by all-floor input values at frame6629. The cause and audio significance remain unknown. Brief stereo-bus transients also occur around assignment changes. The offline validator retains these states instead of filtering them away or treating them as stable routing assignments.

The three other stereo pairs are still not independently named by a labelled per-mix fader/pan change. This capture shows stable right-side responses at 201 and 207 after CH32 assignment, consistent with earlier Headphones1/Monitor2 hypotheses and historical CH32 settings, but those names remain inferred. Monitor1 L/R at 204/205 remains the directly isolated pair from section 17.

### Evidence and verification

The capture is 3,205,471 bytes, 15,798 complete pcap frames and 31.548849 seconds. It contains seven nonempty OUT reports, 3,943 `73` and 3,943 `83` reports; no `74` query or `75` reply appears. All settings-region bytes 16…115 are constant, including oscillator configuration `90` (OSC1 unmuted at −6 dBFS, OSC2 muted). Input-meter changes therefore track routing while oscillator settings remain fixed.

- SHA-256: `a7d45ee5deeb78cc630f9e24db894e4b05565b7b8a7315089a72af2d3f6968e3`.
- Ledger: [analysis/meters/ch2_ch32_meters.json](analysis/meters/ch2_ch32_meters.json).
- Complete OUT Evidence: [analysis/meters/ch2_ch32_meters.out.rea.json](analysis/meters/ch2_ch32_meters.out.rea.json), `ev_60b21076a6a08620ccf7816a938ec3527d9e5e63f98a08935c700403e61775b0`.
- Independent boundary/transition samples: [analysis/meters/ch2_ch32_meters.status.rea.json](analysis/meters/ch2_ch32_meters.status.rea.json), `ev_1b38daa33fb2a2610f6da67697b1e33d53ac3c9161d1bd09426e85c640f11db8`, all16 selected samples, matching digest and no diagnostics.
- Reproduce all seven exact routing-report comparisons, every 3,943-report input-meter check, six input-state segments and 23 independent byte comparisons: `python3 -B analysis/meters/analyze_channel_mapping.py --output /tmp/channel-meter-map-check.json`.

This completes the logical input-meter address mapping needed for 32 strip bars. Remaining work includes implementing meter delivery/rendering, independently confirming the remaining stereo-output pair names and master/Dim tap, and decoding clip/overrange and ballistics. No app source or hardware state was changed by this analysis.


## 19. Live meter implementation (2026-12-03)

The engine now decodes `MeterSnapshot` from each validated periodic `73` report: the shared 32-channel input array at 208…239 and Monitor 1 L/R at 204/205. Both initial synchronization and continuous readback carry these measured bytes. This needs no additional query, subscription or setting write; the nine startup/Refresh queries are unchanged.

`MeterLevel` preserves every raw byte. Codes 0…95 expose approximate `-raw` dBFS; 96 has a separate floor state and no numerical level; 97…255 remain unknown. These ranges use the scale inference/calibration boundaries in sections 17–18. Full-scale raw0 does not establish clipping. No new protocol field or clip flag is inferred by the implementation.

The USB worker replaces one shared latest reading, timestamped at receipt. After live synchronization it waits for a new `73` read instead of refreshing the timestamp of an older collected snapshot. Meter changes do not enter the control-status event queue. Repaint requests for meters are spaced at least33ms; control notifications may repaint independently. The GUI clears the bars after500ms without fresh `73` data and hides them during synchronization/disconnection. A reconnect/Refresh starts fresh. These rates/deadlines are application policies, not device timing guarantees.

All four mix tabs reuse the same measured input array. Per-mix fader/pan/mute/solo do not calculate, scale or dim the input bars. Monitor 1 has two independent compact bars beside its main-output knob, labelled **Bus L/R**; master level, mute and Dim do not alter their measured values in software. A pre-master tap remains supported but unconfirmed by a dedicated sweep. The other three outputs explicitly show **Meter unavailable** pending independently labelled pair mappings; the historical pair-name hypotheses in section17 are not promoted to facts.

Bars use display thresholds from−72 to0 dBFS with green/yellow/red segments, raw-level/floor/unknown tooltips and an always-dark clip segment. Exact device ballistics, peak/RMS, overrange and clipping are still unknown; no smoothing or peak-hold behavior is fabricated. Synthetic preview initializes meter bytes to96, avoiding false full-scale meters from zero-filled reports; it does not generate an audio signal or access hardware.

Rust capture tests check all7,466 CH1 reports against the14 calibrated input/Monitor1 plateaus (including mixed-side pan transitions), and all3,943 routing-study reports against all32 inputs and six exact plateaus, including the retained CH4 transient. Worker tests inject a read-only stream, check latest-reading delivery and bounded repainting, and confirm only the nine startup queries were written. GUI checks cover all mix tabs, no setting writes from rendering, expiry and dark unknown/floor values. Live hardware verification remains outstanding because this host has no matching Discrete8 HID device connected.


## 20. Monitor trim, display brightness and Line Out settings

`settings.pcap` is labelled with seven Monitor Out Trim choices (14…20 dBu), brightness 0/20/40/70/100, Line Out volume −96/−50/−20/0 dB and mute/unmute. `Captures/settings.png` identifies the controls and menu layout. It is not a timestamped state reference: its Line Out readout is −29 dB, whereas the capture's labelled final level is 0 dB. Talkback input/destinations, TB latency, ASIO settings and transition animations are visible but were not exercised; their USB commands remain unknown.

All following reports are exactly 320 bytes, initially zero-filled. Listed offsets are zero-based; unlisted bytes remain zero in every captured report.

### Monitor Out Trim

Assign `0=70,4=54,16=cb,17=42,18=00,19=01,20=20-trim_dbu`.

| Trim | Byte20 | `73` status byte 25 |
| --- | --- | --- |
| 14 dBu | `06` | `19` |
| 15 dBu | `05` | `15` |
| 16 dBu | `04` | `11` |
| 17 dBu | `03` | `0d` |
| 18 dBu | `02` | `09` |
| 19 dBu | `01` | `05` |
| 20 dBu | `00` | `01` |

All seven choices are directly captured. The `54` field denotes 84 decimal, matching the observed long report shape; bytes 21…83 are zero throughout. The roles of the fixed bytes 18/19 and trailing block fields remain unestablished. Preserve this exact observed shape; do not assume other outputs or trim-table entries are addressed the same way.

Incoming byte 25 follows `4*code+1`. Interpreting bits 2…4 as the trim code gives `trim_dbu=20-((raw25>>2)&7)` for codes 0…6. The constant low bits01 and any other bits are not assigned meanings; preserve raw25, and leave code 7 unknown. The packed-field interpretation outside the observed values is inferred. The screenshot's dBu setting is not the digital mixer fader or an independently measured analog calibration; exact affected physical outputs remain unspecified by this capture.

### Display brightness

Assign `0=70,4=12,16=0e,17=brightness`. Captured values are 0,20,40,70,100. The notes specify integer steps of 1; encoding intermediate integers 0…100 is the supported interpolation, not separately swept evidence. Incoming `73[26]` directly reflects the selected value. Values outside 0…100 remain unknown. The control is the physical interface brightness; transition animations are a separate unexercised switch.

### Line Out volume and mute

This identifies the previously unnamed output ID **03**:

- Volume: `0=70,4=13,16=47,17=03,18=-volume_db`.
- Mute: `0=70,4=13,16=48,17=03,18=01` on / `00` off.

The four level values are attenuation 96/50/20/0; the inferred integer software range is −96…0 dB. Incoming `73[31]` gives 96/50/20/0, then 128 on mute and 0 on unmute. Thus it follows the existing main-output packed attenuation/mute pattern, filling byte 31 between Headphones2 and Monitor2. Mute is only captured at 0 dB: retaining a nonzero level in the low seven bits remains inferred, as for the other outputs. No Line Out Dim operation is established. Do not infer which individual physical line outputs are affected from the group label alone.

The revised main-output ID set is Monitor1=00, Headphones1=01, Headphones2=02, **LineOut=03**, Monitor2=04 for level/mute. This does not change internal mix IDs (Monitor2 mix=03), nor establish a corresponding internal Line Out mix or Dim selector.

### Validation and scope

The capture is 8,678,351 bytes, 42,758 complete frames and 85.456055 seconds. There are 18 nonempty outgoing reports, 10,678 `73` reports and 10,677 `83` reports; no `74` query or `75` reply appears. The only changing settings-region bytes 16…115 are 25,26,31. Each labelled action produces exactly the expected next state; all other settings bytes in that region remain unchanged.

- SHA-256: `1e11ed1ecedf77bdffb9d08768e8c8f42d6ceda3146013e1fc2bca8effe26dd1`.
- Ledger: [analysis/settings/settings.json](analysis/settings/settings.json), all 18 complete write payloads and 19 state segments.
- OUT Evidence: [analysis/settings/settings.out.rea.json](analysis/settings/settings.out.rea.json), `ev_75b380818fdca43284e235e5476165a19a3a23fea6787c878fe3ceb93caba3f5`, all 18 EOF-filter matches.
- Status Evidence: [analysis/settings/settings.status.rea.json](analysis/settings/settings.status.rea.json), `ev_5a9bb6ef5843d7361e0def4471f8b6173924f776bc3d4103e345ea4614ec136a`, all 38 first/last state samples. Both Evidence records match the capture digest with no diagnostics.
- Reproduce all 18 full-report comparisons, 10,678 status checks and 56 independent packet comparisons: `python3 -B analysis/settings/analyze_settings.py --output /tmp/settings-check.json`.

This investigation adds analysis/documentation only. App source and hardware settings are unchanged. Talkback, latency/animations, exact analog trim scope and unmeasured flag combinations remain follow-ups.


## 21. Edit-triggered mixer readback between instances

Periodic `73` carries preamp/output state and meters; unsolicited strip-state notifications remain undecoded. The original continuous50ms mixer-query rotation was replaced after investigation of a USB control-write timeout. No new device notification, subscription, acknowledgement or field is inferred.

Instances use local Unix datagram edit notices in a private user-owned runtime directory (`$XDG_RUNTIME_DIR/d8control-sync`, falling back to `/tmp/d8control-sync-UID`). Socket paths are removed on normal exit; stale sockets are cleaned on failed delivery. Notices contain a version prefix, device-session key and mix ID only. Malformed/other-device notices are ignored. No setting values or executable commands are accepted from IPC; receiving an edit notice schedules an actual device read. Independent synthetic previews do not join this bus.

After an accepted local mixer write, notify peers and schedule the affected mix locally. Coalesce notices for80ms, then send the existing 320-byte selector04 query. After the final edit, schedule one settling read after1.1seconds so fresh concurrent/late state can reconcile beyond the GUI draft's one-second guard. A new edit moves this settling deadline; after the settling read, query traffic stops. Idle sessions with no edits send only their nine initial synchronization queries. At most one background read is pending, and validated selector04 replies must match its exact mix. User writes take priority. All cooperating Rust GUI/CLI processes reserve the same HID inode with an advisory exclusive lock for a complete transaction: a query holds it until its matching75 reply plus20ms quiet time; a setting holds it through the single OS write plus20ms. GUI sends defer nonblockingly while another transaction owns the channel, so status reading continues. Before a reserved write, drain old replies so another instance's queued75 cannot satisfy the new query; keep a bounded64-report buffer of non-reply input. A missing reply expires the transport lease after2seconds; the GUI's optional read timeout remains1second. No partial/failed setting is retried. Normal periodic input/status traffic is continuously drained.

Read replies carry their query-start time to the GUI. The whole strip stays protected during queued/in-flight/active edits; a reply from a query begun before the latest local edit/send cannot undo the draft. Matching fresh state clears the guard; the settling read can reconcile a fresh mismatch after the guard expires. Applying readback never generates setting writes or clears unrelated drafts. All32 channels in the notified mix update, including hidden strips/tabs. Same-strip conflicting writes remain last-writer-wins because the wire command contains all four fields.

If a background read times out or its write fails, pause mixer readback and show a warning. Keep the transport and preamp/output/meter stream connected; do not disconnect the whole app because one optional mixer read failed. Explicit Refresh retries complete state read and resets the pause. A genuine transport read error or failed user setting write still ends readiness, and reconnect never replays drafts. IPC setup failure is a warning with manual Refresh available. Background logs retain the latest exact read report and attempt count per mix; normal setting/startup/Refresh history remains separate.

These timing/debounce/timeout values are application policy, not device guarantees. New local instances must all run this implementation to exchange notices. Writes from other applications that do not send these notices still need manual Refresh. No periodic routing polling is added.

### Connection-timeout diagnosis and recovery

On2026-12-03, incoming status remained healthy (250 reports each of`73` and`83` over2seconds) while a standalone Python write of the first known read query failed after5.286seconds with OS error110. No controller process held the HID node; the node was writable, the USB device authorized/active, and autosuspend was disabled (`power/control=on`). A rebuilt pre-polling commit`59d17b4` failed on the first query too, with zero completed queries. This locates the observed failure in the HID output/USB control path below GUI startup; background reads start only after successful synchronization. It does not identify whether firmware, the host driver, prior traffic or another earlier event caused that state.

After the user reported reconnection, the pre-polling and current CLI each completed all nine queries in approximately0.27seconds. Two current native GUI instances subsequently connected and handled local read notices; a further CLI read after closing them still completed. No setting commands, driver detachment, software USB reset or permission changes were used. A later simultaneous read-notice/settling burst reproduced missing replies and OS110, followed by failure of the independent CLI again. This was a temporal association with concurrent readbacks, not proof of their causing the device fault. The user subsequently reported the same symptom on Windows and clarified that disconnecting power for a few seconds restored operation; USB-only recovery is not established. The process-shared transaction lock was added after this reproduction. The lock remains a defensive coordination measure, not a verified remedy for the cross-platform lockup. Final locked two-instance hardware verification was not rerun; the user requested ending this investigation. Query-send failures now identify the particular state query and explicitly report that synchronization sent no setting commands.

Regression checks cover idle silence before edits and after bounded settling, two independent workers sharing a device, preserved local edit guards, wrong-query/timeout/reset behavior, device-scoped IPC, malformed notices, socket cleanup, read-only followers and nonfatal background read failure. Local-socket tests need a host environment that permits Unix sockets; the restricted execution sandbox rejects their creation.


## 22. Preamp polarity, pair linking and sample rate

This implementation uses the labelled `preamp_phase_flip_48.pcap`, `preamp_link.pcap` and `sample_rate.pcap`. Complete packet Evidence and a machine-readable write ledger are retained in `analysis/preamp_controls/`; each file is independently hashed and cross-checked against raw pcap bytes. No hardware was accessed by the implementation or its tests.

### Polarity inversion (phase 0/180 degrees)

For a 320-byte zero-filled report assign `0=70,4=13,16=52,17=channel-1,18=enabled`. Channels are1…8; enabled1 means inverted/180°,0 means normal. This command is an independent Boolean setting, not a packed input write or a toggle. The capture directly exercises CH1 and CH8; other channels use their shared contiguous addressing.

Incoming `73` byte `40+channel` packs polarity at **40**, alongside phantom-power at **10**. Decode input mode by clearing only these two flags: `raw_input & ~50`. Mode0=Mic,1=Line,2=Instrument on CH1/2; preserve all unknown bits and the original byte. For example, raw50 is Mic with both 48V and inversion enabled,40 is Mic/inverted/48V off, and20/30/60 still contain unknown mode/flag bits. Do not clear the entire upper nibble.

The 12 captured reports include eight initial polarity toggles, then CH8 48V on, inversion on, 48V off, inversion off. Incoming bytes41/48 track them independently, including raw50. The GUI uses a selected **Ø** button beside48V, initialized and updated from readback. Queued/recent phase edits receive separate reconciliation protection; phase writes never change gain, input, 48V or a linked companion's phase. CLI: `d8ctl phase 8 on` / `d8ctl phase 8 off` (also `all`), with full dry-run/JSON support.

### Odd/even preamp linking

For a 320-byte zero-filled report assign `0=70,4=14,16=a2,17=00,18=pair_index,19=enabled`. Pair index0…3 means1–2,3–4,5–6,7–8. No other pair is valid. The meaning of the constant byte17 beyond its captured value is not established.

The capture has eight link/unlink actions but **13 reports**: Windows aligns the even channel's input/gain with the odd channel after enabling when they differ. Link1–2 adds CH2 gain+10; link3–4 adds CH4 Line and0 dB; link5–6 needs no companions; link7–8 adds CH8 Line and−6 dB. Unlinks send only the flag command. These companion writes are essential to reproduce the captured behavior; do not pretend the link command alone proves automatic hardware synchronization.

`PreampPair` validates pair starts1/3/5/7. Engine `link_plan(pair, enabled, preamps)` validates the entire plan before transport: on enable, require known left gain/input, then produce the flag and only differing right input/gain writes, in that order. Unknown left state fails without partial I/O. The GUI uses current drafts backed by observed state so queued edits are not lost.

A compact **∞** control sits between each pair of preamp cards. Enabling uses the odd channel as leader. Subsequent GUI gain/input edits from either member explicitly mirror to the other; 48V and polarity remain independent. Pair disable stops this GUI mirroring. Queue keys remain per channel/control, so rapid edits preserve final companion values and unrelated settings.

**Readback limitation:** no link-state field was identified in any periodic `73`/`83` report. Changed gain/input values are not link flags, and equal values do not prove a pair is linked. Live startup therefore marks pair status unknown; clicking∞ explicitly requests link, and right-click “Unlink pair” explicitly requests off. Selected state records this GUI session's requested mode, not independently confirmed device link status. Reconnect forgets it; Refresh preserves session intent while reading actual gain/input. Preview begins with synthetic unlinked pairs. External software link changes, hardware-knob follow behavior, and whether hardware itself mirrors later edits need additional evidence. Readback alone never triggers pair-copy writes.

The engine exports the raw typed link command and the full alignment planner independently of the GUI. The CLI currently exposes gain/input/phase/rate, but does not add a misleading raw-link shortcut that omits the alignment plan.

### Device sample rate

For a 320-byte zero-filled report assign `0=70,4=12,16=03,17=rate_code`:

| Code | Rate |
| --- | --- |
| 00 | 32000 Hz |
| 01 | 44100 Hz |
| 02 | 48000 Hz |
| 03 | 88200 Hz |
| 04 | 96000 Hz |
| 05 | 176400 Hz |
| 06 | 192000 Hz |

All seven codes plus a return to48kHz are captured. Incoming `73[18]` directly carries the rate enum. Unknown codes remain unknown, not a default48kHz. Bytes21…23 also follow the rate as a big-endian24-bit Hz number, and byte27 changes across rate families; those correlated fields are not written or assigned further control meanings. The implementation uses the captured enum, allowing incidental fields to settle independently.

The Settings tab shows a device sample-rate dropdown, separate from appearance settings. Connection/Refresh populate it without writes; changes send one paced command, with independent pending/one-second reconciliation. Periodic changes update it. CLI: `d8ctl sample-rate 48000`, or `--dry-run --json sample-rate 192000`. Invalid rates fail before opening hardware. `status` text/JSON expose observed sample rate and phase; existing startup queries are unchanged, with the additional state obtained from the existing periodic report.

The simulator emits the chosen rate at18, preserves phase/48V during independent edits and supports the same readback path. It accepts the raw link flag, while explicit GUI companion commands model captured alignment; it does not invent hardware follow semantics. Sample-rate switching during an active audio stream and externally controlled linked pairs remain unverified on live Linux hardware.

### Verification

Rust capture tests reproduce all **33 complete captured writes**:12 phase/48V,13 link/alignment and8 sample-rate reports. Every phase and rate status report is decoded against its raw flags/code; synthetic checks cover companion preservation and malformed values. GUI tests cover independent phase reconciliation, paired gain edits, unlink behavior, four-pair placement with eight nonoverlapping preamps at1000px, and controls rendering without writes. Pending commands and logs use dedicated keys for phase, pair and rate.

The Evidence files `analysis/preamp_controls/{name}.{out,status}.rea.json` retain all33 OUT reports plus52 first/last status samples under the exact source digests, without truncated records. The ledger [analysis/preamp_controls/captures.json](analysis/preamp_controls/captures.json) retains metadata and payloads. Reproduce the golden comparison using `cargo test -p d8-engine --test captures phase_rate_and_link_commands_match_the_labelled_captures`. Pan/mute/mixer protocol families and unknown input flags retain their existing handling.


### 2026-12-03 · Controller implementation of sections 16/20

The GUI now implements both oscillator frequencies/mutes and shared level, Monitor Out Trim, display brightness and Line Out level using the exact report shapes above. Raw periodic bytes 20/25/26/31 are retained for GUI readback. Oscillator edits merge into one pending configuration, preserving unknown bits 1/3 and companion controls. The GUI label “Line level trim · DB25” uses the user's supplied physical scope; this clarification does not add captured analog calibration or per-output isolation evidence. No new USB exchange was performed for this implementation.

GUI red clip latches use a documented **0 dBFS observation threshold** (meter raw 0), counted on every received status report before rendering, including synchronization reads. This is not evidence of a hardware clip flag or an audio-sample-accurate overload count. The known clip/overrange and other-output-meter decoding limitations remain unchanged. Captured full-report comparisons and simulated readback/reset tests validate implementation without accessing hardware.


## 23. ClearQ: two instances and five-band parameter writes

`clearQ_1.pcap` records two ClearQ inserts on AFX PREAMP1, filter selection and frequency/gain/Q sweeps. The accompanying two-panel screenshot is actually saved as `Captures/clearQ.png`; it is a layout/value snapshot, not a timestamped final capture state. The effect catalog now contains 20 ClearQ per-band field records, with explicit uncertainty for unexercised controls.

### Chain identity

The two captured chain writes use the existing track 1 recipe (`0=70,4=23,16..18=d7 11 00`). Entry pairs at 19 onward are first `[01,00]`, then `[01,00],[01,01]`, with unused entries zero. **ClearQ effect type is `01`, and the two runtime instance tags are `00` and `01`.** These tags address the two effects independently; neither the tag nor the effect type is the insertion slot. Track 1 is the captured scope. Safe allocation/reuse and other tracks remain unestablished; do not invent new instance tags or assume cached identities survive another writer.

Four availability queries (selectors `0c`/`15`) surround insertion. The only four `75` replies are these availability responses; this recording establishes no band-parameter readback. Eight initial per-band writes appear after insertion, but do not initialize every band in both instances. They are not proof of factory defaults or a complete startup-state acquisition sequence.

### Complete band message

Start with 320 zero bytes. Every captured parameter write is the same **whole-band structure**, even when only one knob moved:

| Offset | Encoding |
| --- | --- |
| 0 | `70` |
| 4…7 | `1c 00 00 00` (28 decimal) |
| 16…17 | `d5 0a` |
| 18 | ClearQ effect type `01` |
| 19 | Runtime instance tag (`00` or `01` captured) |
| 20 | Zero-based band index 0…4 |
| 21…22 | Frequency, unsigned 16 little-endian **Hz** |
| 23…24 | Q, unsigned 16 little-endian, **Q × 100** |
| 25…26 | Gain, signed 16 little-endian two's-complement, **dB × 100** |
| 27 | Filter mode byte |
| 28…319 | Zero in every captured message |

All other header bytes are zero. No float or logarithmic frequency conversion is used in these captured wire fields. For example, 800 Hz is `20 03`, Q 0.71 is `47 00`, Q 18 is `08 07`, gain −24 dB is `a0 f6`, gain +12 dB is `b0 04`. An instance 1/band 4 packet containing 400 Hz, Q 14 and −9 dB has body `d5 0a 01 01 03 90 01 78 05 7c fc 02`.

**Preserve frequency, Q, gain and mode together** for the same instance/band. Changing one field using zeros/defaults for the others would overwrite its companion settings. Retain raw Q/gain even when the UI disables a knob in the selected filter mode. A future coalescing queue key must contain effect identity, instance tag and band, replacing a complete updated band state rather than independently queuing stale knob snapshots. Reading/rendering a panel must never transmit defaults.

### Ranges, scaling and modes

| Human band | Observed frequency coverage | Other observations |
| --- | --- | --- |
| 1 | 20…800 Hz | Labelled low-cut/low-shelf toggles; gain sweep −24…+12 dB on instance 0 |
| 2 | 20…800 Hz | Bell, gain −24…+12, Q 0.5…18 |
| 3 | 125…8000 Hz | Bell, gain −24…+12, Q 0.5…18 |
| 4 | 400…20000 Hz | Bell, gain −24…+12, Q 0.5…18 |
| 5 | 400…20000 Hz | Gain −24…+12 captured; mode stays `01` |

These are capture-covered bounds, not a claim that every intermediate frequency is accepted. Observed frequency steps are nonuniform. Gain sweep values are integer dB (raw multiples 100), while the wire has hundredth units; this does not establish editable 0.01 dB steps. Q sweeps use half-unit values, with initial 0.71 also observed. No outer-band Q edit is captured; its retained packet value 0.71 must not be confused with the screenshot's zero/disabled-looking Q readout.

The labelled band 1 sequence maps **04=low cut**, **00=low shelf**: modes are `04`→`00`→`04`, frequency is swept while `04`, then mode `00` precedes the gain sweep. Middle bands stay `02`, matching their documented bell role. **In this first capture, band 5 stays at `01`; the follow-up below resolves its cut/shelf pair.** At that stage, do not assign high-cut versus high-shelf wire values from a glyph or symmetry alone. The screenshot shows a high-frequency rolloff but does not prove which exact captured mode/state produced it. Additional filter codes, slopes and response-curve coefficients remain unknown.

The notes say bands 4/5 sweep to 2000 Hz, whereas the actual reports reach 20000 Hz. The final notes repeat “band 3 Q”; the actual three Q sweeps address zero-based bands 1, 2, 3, i.e. human bands 2, 3, 4. The ledger follows the wire addresses and preserves the original notes unchanged.

### What this enables and what remains

A controller can encode the captured ClearQ band states and distinguish both instances, provided it has valid current companion values and runtime identities. This is the first parameter-level FX mapping in the project. It does not yet establish a safe live preset load, general insert allocator, chain/band readback, ClearQ bypass, band enable, output gain or the FX OUT meter stream. Do not reuse the captured Tremolo bypass type or parameter addresses without ClearQ evidence. Exact audio filter mathematics/phase/latency are unmeasured; a reconstructed response graph would need separately validated coefficients or a labelled approximation.

The band 5 high-cut↔high-shelf switch is now covered below. Remaining useful follow-ups are ClearQ bypass/unbypass, and opening/reconnecting with known band values to identify any parameter-state readback. No additional full frequency/gain sweep is needed to establish the fields already decoded.

### Reproducible evidence

The capture has 17,187,705 bytes, 84,676 complete frames and 167.136509 seconds. Its 549 outgoing reports comprise 543 band writes, two chain writes and four queries. Incoming reports comprise 20,889 `73`, 20,890 `83`, and four `75` replies. No pcap record is truncated.

- SHA-256: `3ac576308773aee370cb7332ded1e8b119bf892a01e6fa2c4e65f041c178dfe4`.
- Ledger: [analysis/fx/clearq_1.json](analysis/fx/clearq_1.json), all 543 decoded band states, field changes, ranges and complete payloads.
- Complete independent OUT Evidence: [analysis/fx/clearq_1.out.rea.json](analysis/fx/clearq_1.out.rea.json), `ev_d9cb496fbcfb470fd8e9a7e8195bda11732692baea6ee3d6a1999ce07c5609bd`, all 549 EOF-filtered matches, same artifact digest.
- Offline reference encoder/validator: `python3 -B analysis/fx/analyze_clearq.py --output /tmp/clearq-check.json`. It reconstructs all 549 outgoing reports, checks every byte against both the raw capture and REA, verifies both chain identities, and tests the field extrema and labelled mode sequence.
- Structured future implementation data: [fx_catalog.json](fx_catalog.json), effect `clearq`, with null defaults and unresolved mode/readback entries retained explicitly.

This investigation updates analysis/catalog/documentation only. App source and hardware state are unchanged.

### ClearQ follow-up: outer-band modes (`clearQ_2.pcap`)

Eight complete 320-byte writes independently confirm both toggles twice, using instance tag 0. Band index 0 holds 30 Hz, Q 0.71, gain 0 dB and changes mode `04→00→04→00` (low cut/shelf). Band index 4 holds 15000 Hz, Q 0.71, gain 0 dB and changes mode `03→01→03→01` (high cut/shelf). The notes call the band 5 cut “LC”; naming it **high cut** interprets that shorthand using the stated highcut/highshelf layout and high-frequency band. The wire sequences themselves are directly captured. Middle-band bell remains `02`. No filter slope or coefficients are established.

| Mode byte | Meaning and captured scope |
| --- | --- |
| `00` | Low shelf, band 1 |
| `01` | High shelf, band 5 |
| `02` | Bell, middle bands (first capture) |
| `03` | High cut, band 5 |
| `04` | Low cut, band 1 |

No new command format is needed: only offset 27 changes within each band; all companion bytes are retained. Do not assume these modes are accepted on arbitrary bands. This capture contains no insertion, bypass or parameter-state reply; allocation and readback remain unknown.

Evidence: 1,428,815 bytes, 7,046 complete frames, 14.039228 seconds; SHA-256 `d32929d128dbcc546c86efe0f5cd9aad46c1fdf445c874367603177d171cd7ff`. Run `python3 -B analysis/fx/analyze_clearq_modes.py` to verify all eight full reports against the reference encoder and independent REA Evidence, and regenerate `analysis/fx/clearq_2.json`. Full Evidence: `analysis/fx/clearq_2.out.rea.json`. Historical first-capture ledger retains its original uncertainty; this section supersedes that mode limitation.


## 24. Physical preamp meters (voice captures)

The three voice recordings independently excite preamps 1, 2 and 8. In periodic 320-byte `73` IN reports, their raw levels are at **zero-based offsets 116, 117 and 123**, respectively. Identical copies occur at **192, 193 and 199**. Every report in all three captures has `report[116:124] == report[192:200]`. This supports an eight-byte preamp block in channel order; channels 3…7 at 118…122 (mirrored 194…198) are inferred from ordering, not individually excited by these recordings. Use one block, without double-counting its mirror.

The level byte decreases as the voice grows louder and reaches zero during the user-described clipping passages. An implementation can retain the raw byte, show lower values as louder, and reuse the existing approximate negative-dB display convention provisionally. **These uncontrolled voice recordings do not independently calibrate this block to exact dBFS.** They establish neither peak/RMS nor ballistics, pre/post gain or FX position, or a hardware overrange flag. Do not treat raw zero as proof of a separately decoded clipping indicator. Existing GUI full-scale latches are an application policy.

| Excited preamp | `73` reports | Raw range | Reports at zero | First…last zero, seconds from capture start |
| --- | --- | --- | --- | --- |
| 1 | 2510 | 0…81 | 330 | 12.805413…15.437417 |
| 2 | 2584 | 0…78 | 50 | 13.132112…13.523619 |
| 8 | 2911 | 0…72 | 50 | 13.091089…13.483050 |

The zero counts are repeated USB observations, not distinct clipping events or audio samples. After the loud passages the level rises again, so this byte is not a permanent clip latch. All 32 mapped mixer-input bytes 208…239 remain at 96 throughout all three recordings: **physical preamp meters are separate from the shared, source-assigned mixer-input meters**. Bytes 126/127 duplicate preamps 1/2 in these captures, but their independent destination/tap meaning is not established and must not be generalized.

There are **no outgoing reports or requests** in these captures: the meter stream is already running. Only IN families `73` and `83` occur. Across all 320 bytes, the only varying `73` offsets are 116,117,118,119,122,123,126,127,192,193,194,195,198,199, all consistent with the observed level copies. In `83`, only byte 21 varies: mostly zero, with isolated values 192/97/1 across the recordings. It remains zero throughout each first-to-last zero-level interval, so these changes do not establish a clipping flag. Its meaning remains unknown; this does not prove no clip mechanism exists in another message or operating mode.

### Evidence and reproduction

`python3 -B analysis/meters/analyze_preamps.py` regenerates `analysis/meters/preamps.json`, validates all 8,005 `73` reports, scans both report families for variable fields, and matches 15 full selected reports against independent REA evidence. The evidence samples cover start, midpoint, first/last zero and end. Each raw capture is complete, with no truncated records:

| Capture | Bytes / frames / seconds | SHA-256 |
| --- | --- | --- |
| `preamp1_meters.pcap` | 2039033 / 10052 / 20.077444 | `ac50e1458ad7bb5165eedb75af791235ccf158dae93b064436a55ab996cdef29` |
| `preamp2_meters.pcap` | 2098715 / 10346 / 20.675643 | `801dca27580be7647cc9c2faa5fb9ceec281b5ed05aa9562436e4368142b5106` |
| `preamp8_meters.pcap` | 2365008 / 11657 / 23.295091 | `10123927b7109d992c7c2c0d30769588f3b325051b3f4187e9d350da37edecab` |

Independent evidence files: `analysis/meters/preamp1.status.rea.json`, `preamp2.status.rea.json`, `preamp8.status.rea.json`. These are analysis results; no app source or hardware state changed. Controlled known-level signals at several amplitudes, and comparison with a visible clip indicator, would establish scaling and clip behavior more precisely.


## 25. Monitor 2 / Reamp mode and source routing

`reamp.pcap` contains the labelled sequence Reamp → Monitor 2 → Reamp, left Preamp 3 → 4, right Preamp 3 → 4, then Monitor 2. All eight outgoing reports are exactly 320 bytes. Offsets below are zero-based and constants hexadecimal. The mode is global to the second monitor output; it is separate from selecting a mixer tab.

### Output mode

Start with 320 zero bytes; assign `[0]=70, [4]=12, [16]=21, [17]=MODE`. **MODE `00` selects Reamp, `01` selects Monitor 2.** All remaining bytes are zero. These mode values are observed twice each. Do not reverse them using a generic boolean “Reamp enabled” convention. This command does not carry left/right source assignments.

Following each mode write, periodic `73` status byte 25 changes between `00` (Reamp) and `01` (Monitor 2), with first matching reports approximately 8…11 ms after the outgoing write. Section 20 already identifies trim bits 2…4 in this byte; the new capture identifies bit 0 as a mode discriminator **at the captured trim setting**. Interpreting bit 0 independently at other trim values is a supported packed-field hypothesis, not a combined trim/mode sweep. Preserve raw status and other bits; do not treat the whole status byte as an enum once trim bits are nonzero. The write is the separate opcode above, not a raw byte-25 replacement.

Status byte 32, previously mapped as Monitor 2 master attenuation/mute, also changes: `23` (35 decimal) in Monitor 2 mode versus `18` (24 decimal) in Reamp mode. This is an observed additional mode-associated state change. The capture does not establish whether the device restores separate remembered levels, applies a fixed offset, or uses other mode-dependent semantics. Do not invent an automatic 11 dB compensation rule or promise unchanged analog output levels.

### Reamp source selection

Source edits reuse the complete-table command from section 5: `[0]=70,[4]=53,[16..18]=d3 41 04`. **Bank `04` is used here for Reamp source routing**, distinct from the shared mixer-input banks `08`…`0c`. Its first entry (bytes 19/20) selects left; the second (21/22) selects right. Source group `00` is Preamp, with a zero-based index: Preamp 3 = `00 02`, Preamp 4 = `00 03`.

| Action | Bytes 19…22: left group/index, right group/index |
| --- | --- |
| Left → Preamp 3 | `00 02 00 01` |
| Left → Preamp 4 | `00 03 00 01` |
| Right → Preamp 3 | `00 03 00 02` |
| Right → Preamp 4 | `00 03 00 03` |

The right entry starts at `00 01`, consistent with Preamp 2. Every captured write retains the other side and sends all 32 two-byte entries. Remaining entries at bytes 23…82 happen to be zero throughout, as is padding 83…319. **Preserve the complete current bank when editing; do not clear its other entries merely because this capture has zeros.** Source groups beyond Preamp, indices beyond those exercised, and the meanings of remaining bank entries are not independently established here. The final assignment duplicates Preamp 4 on both sides.

There are no read queries or `75` replies in this recording. Section 10's generic routing-bank query contract covers bank `04` as part of the previously captured 0…12 range: zero-fill 320 bytes, `[0]=74,[4]=10,[8]=03,[12]=04`; require a matching `75` reply and take its 64-byte table from offsets 17…80, with bank echo `04` at 16. Use device readback to preserve the full table. The present capture independently proves writes, not a new Reamp-specific query or notification. The periodic `73` settings region changes only at bytes 25/32; it does not reveal literal left/right routing assignments.

### Evidence and limits

The capture is 3,263,486 bytes, 16,083 complete frames, 32.112079 seconds, SHA-256 `b38daaa77c45dc0d4dade7bfa7afc4a0cba29a9dcca5263a31cc461ea7e4d9a5`. It contains eight `70` OUT reports, 4,014 `73` and 4,014 `83` IN reports, with no truncated records.

Run `python3 -B analysis/reamp/analyze.py` to reconstruct all eight full writes, check every settled mode-status report (excluding 150 ms after each write and 50 ms before the next), and compare 12 full sampled packets to independent REA Evidence. Ledger: `analysis/reamp/reamp.json`; complete outgoing Evidence: `analysis/reamp/out.rea.json`; mode-transition status samples: `analysis/reamp/status.rea.json`. Analog calibration, impedance, gain, mode-specific level restoration, and other Reamp controls are not established. This analysis changes no app code and sends no hardware commands.


### 2026-12-03 23:52 · Physical preamp display implementation

The application now decodes the eight physical preamp values from `73[116…123]` into a distinct `MeterSnapshot.preamps` array. The mirrored bytes 192…199 do not generate a second reading or clip count. Preamp meters remain active independently of mixer source selection, and simulated status emits both blocks consistently. No new exchange, subscription or physical-device test was performed.

The requested display policy treats raw **0 as clipping**, counting each received zero observation and latching red until an individual/global reset. This is application behavior based on the mapped level byte, not a newly decoded hardware clip flag. Counts represent USB observations, not distinct overload episodes or audio samples. Display segments provisionally reuse the existing inverse-raw level convention; exact calibration, peak/RMS/ballistics and tap position remain unknown. Channels 3…7 continue to use the contiguous-block inference described above. Complete-capture tests verify 8,005 reports and the 330/50/50 zero observations for channels 1/2/8 without double-counting the mirror.


## 26. Stepped preamp loopback meters and display anchors

The newer underscore-named captures `preamp_1_meters.pcap`, `preamp_2_meters.pcap` and `preamp_7_meters.pcap` use an output fed back into the preamp. The third file was initially named `preamp_3_meters.pcap`; the user renamed it to 7 during analysis. Its responding byte is 122, independently confirming **preamp 7**, mirrored at 198. Combined with section 24, preamps 1/2/7/8 now have independent excitation evidence. Channels 3…6 remain inferred from contiguous ordering.

### Meter scale versus bar position

The raw level is **approximately positive dB attenuation below full scale**, supporting `display_dbfs ≈ -raw` for the measured region. Known settled loopback steps of −32, −20 and −10 produce dominant raw codes 32, 20 and 10 in each recording; the final step produces 0. Near full scale, raw 1 corresponds to the user's −1/maximal-bar observation. This validates the numeric scaling much better than the earlier uncontrolled voice captures, while not independently measuring analog dBu, converter reference level, peak/RMS or exact rounding.

The user-observed original bar is nonlinear in dB:

| Labelled level / original display observation | Interpretation |
| --- | --- |
| −61 / empty | Below the observed display threshold |
| −60 / first segment | Approximate bottom visible threshold |
| −32 / quarter | Visual anchor |
| −20 / half | Visual anchor |
| −10 / three quarters | Visual anchor |
| −1 / maximum readout | Near-full-scale anchor |
| 0 / clipping | Raw reaches zero; original display reports clipping |

These descriptions are approximate positions, not pixel measurements or an exact interpolation formula. **Raw bytes do not encode a percentage of bar height.** A future GUI can use these anchors for a documented display approximation while retaining the raw readings. No source-meter clipping flag, slope between anchors, frequency response or hold behavior is decoded by the descriptions alone.

### What is actually transmitted

The stimulus changes are existing Monitor 1 CH1 whole-strip messages: zero-fill 320 bytes, `[0]=70,[4]=16,[16..19]=d4 04 00 01`, attenuation at 20 and pan at 21. This is a mixer-fader change in the loopback source, not a preamp-gain change or a new meter request. Across all 17,182 `73` reports, the tested preamp retains gain +30 dB and input code 00 (Mic), and the full preamp blocks 116…123 / 192…199 match exactly. The output-to-input path is not an absolute analog calibration established by USB alone.

Some lower-level source steps differ from the notes, so do not derive an exact −60 threshold from these raw plateaus:

| Preamp | First transmitted settled attenuation | Dominant meter raw | Near-full-scale attenuation / meter |
| --- | --- | --- | --- |
| 1 | 56 | 55 | 2 / 1 |
| 2 | 59 | 58 (also 57) | 1 / 1 |
| 7 | 60 | 59 (also 58) | 1 / 1 |

The initial preamp-1 raw plateau is mostly 75/76, while preamps 2/7 start mostly at 62; no initial source-setting write establishes their starting stimulus. Preamp 1 also includes pan 2→30→2 and an extra attenuation-10/pan-30 plateau at raw 12, then attenuation 2/pan-30 at raw 4. These extra actions are retained in the ledger, not folded into the centre-pan calibration. No claim is made that the wire sequence exactly equals the shorthand notes.

### Clipping and verification limits

Every `83` report is byte-for-byte constant within each recording, including the final user-labelled clipping plateau. No field in the `73` header/settings region 0…115 varies in these captures (the verifier records the actual list). Consequently no separate clip flag is established in those regions. Meter raw zero is usable as the existing application-level full-scale condition, but does not distinguish true overrange from exactly full scale. Remaining `73` meter-region variations may include signal copies; absence of a flag in the tested regions is not proof that all protocol mechanisms have been ruled out.

Run `python3 -B analysis/meters/analyze_calibrated_preamps.py` to regenerate `analysis/meters/calibrated_preamps.json`. It reconstructs all 46 complete writes, checks all 17,182 preamp-block copies and fixed preamp settings, validates the 32/20/10/0 plateaus in each file, and matches 69 full independent REA samples (all outgoing writes plus 23 settled-window samples). Windows exclude the first 500 ms after a command and final 200 ms before the next, and omit intervals shorter than one second. Evidence is in `analysis/meters/calibrated_preamp{1,2,7}.rea.json`. Capture hashes, frame counts, durations, actual fader/pan values and per-window raw histograms are in the ledger. This analysis changes no app source or hardware state.


### Preamp display implementation (2026-12-04)

The GUI now positions each physical preamp bar to the right of its gain dial, below 48V. A 16-segment display uses top-to-bottom thresholds −1,−3,−5,−7,−10,−12,−15,−18,−20,−23,−26,−29,−32,−41,−50,−60 dBFS, interpreted using approximately negative-raw scaling. This chosen interpolation reproduces the measured anchors: raw 60 lights one segment, 32 lights four, 20 lights eight, 10 lights twelve, and 1 lights all sixteen. Raw 61 and below-range/floor/unavailable readings are dark. Raw 0 also lights the bar and retains the existing separate full-scale clip latch/counter. These thresholds are GUI policy between observed anchors, not additional decoded hardware behavior. Mixer/output scales are unchanged.


## 27. ADAT output sources: bank 06

`adat_routing.pcap` independently exercises outputs 1…16, in order, with Preamp 1/2/8, Emu Mic 1/2/8, Computer Play 1/2/24, ADAT In 1/2/16, SPDIF In 1/2, Mute, Oscillator 1. All 16 source edits use the existing full-table shape, with a newly identified **ADAT output bank `06`**. This is output routing, separate from the shared mixer input assignments.

### Standalone write and read recipes

Start with a zero-filled 320-byte report. For a write set `[0]=70,[4]=53,[16..18]=d3 41 06`. Copy the full 64-byte current table into offsets 19…82. Each of the 32 entries is `[source_group, zero_based_source_index]`. ADAT OUT n, for n=1…16, occupies offsets `19+2*(n−1)` and `20+2*(n−1)`. Modify only that entry; retain the other 15 outputs **and all 16 trailing opaque entries**. Bytes 83…319 are zero padding; the unused table entries are not padding. They happen to be zero in these captures and must not be cleared on that basis.

| Source | Group byte | Index |
| --- | --- | --- |
| Preamp 1…8 | `00` | channel−1 |
| Emu Mic 1…8 | `0b` | channel−1 |
| Computer Play 1…24 | `01` | channel−1 |
| ADAT In 1…16 | `02` | channel−1 |
| SPDIF In 1…2 | `03` | channel−1 |
| Mute | `09` | `00` |
| Oscillator 1…2 | `0a` | channel−1 |

The capture directly exercises the listed endpoint/channel samples, including Mute and Oscillator 1. Intermediate indices use the previously decoded common group/index model; Oscillator 2 is supported by that common model rather than independently selected on an ADAT output in this capture. Duplicate sources are valid assignments, with no move/steal operation. Unknown existing entry codes remain raw and preserved until explicitly replaced.

To read, zero-fill 320 bytes and set `[0]=74,[4]=10,[8]=03,[12]=06`. Accept only a `75` reply with matching u32 selector 3 and argument 6, and bank echo `06` at offset 16. Take all 32 pairs from offsets 17…80. The incoming header is `[0]=75,[4..7]=40 01 00 00`. The startup capture contains this query at frame 3423 and its reply at 3429; the entire returned table exactly equals the final outgoing table in `adat_routing.pcap`. No default-setting replay is needed to restore the panel.

The final first-16 table bytes are `00 00 00 01 00 07 0b 00 0b 01 0b 07 01 00 01 01 01 17 02 00 02 01 02 0f 03 00 03 01 09 00 0a 00`. This is a reference vector, not a live default.

### Implementation and limits

The ADAT tab displays 16 numbered source menus, with up to four columns and fewer on narrow windows. Explicit selection sends one complete bank-06 write through the usual coalescing/logging path; later choices retain earlier queued changes. Opening the tab sends no settings. Connection and Refresh now read ten tables/mix states total: four mixer queries, five shared-source banks and bank 06. The collector requires all of them before readiness. Snapshot/preview/simulator keep ADAT separate from the shared five-bank cache. `d8ctl status --json` includes `adat_routing` with the raw bank/entries.

The generic source picker is reused by the mixer and ADAT, including grouped menus and wheel/category gestures. ADAT labels name the source; mixer selectors retain their compact icons. A write receipt is not a new device read and does not overwrite newer drafts. Explicit Refresh reads external routing edits; no new unsolicited routing notification or subscription is claimed. ADAT channel availability at higher sample rates/S-MUX and physical link behavior were not measured; the UI exposes the requested 16 logical outputs. No hardware was opened or written during implementation.

### Evidence and checks

- `adat_routing.pcap`: 7,902,079 bytes, 38,934 complete frames, 77.786296 seconds; SHA-256 `0ad7414fdf5333a146f81493e568266a33f1d97927900e993eab14379abfbcb0`.
- `adat_routing_init.pcap`: 6,626,833 bytes, 32,652 complete frames, 64.989215 seconds; SHA-256 `35ea638e548afedadc956fbc5827ce12d1009a5f083ce8abd079b6734d038194`.
- Complete outgoing and bank-06 query/reply Evidence: `analysis/adat/adat_routing.rea.json`, `analysis/adat/adat_routing_init.rea.json`; hashes and payload ledger: `analysis/adat/routing.json`. No truncated pcap records. All 18 selected reports independently match raw parsing.
- Rust golden test: `cargo test -p d8-engine --test captures adat_outputs_match_all_captured_writes_and_startup_restores_final_table`. Reconstructs all 16 exact writes and the final readback, validates channels/banks, and checks simulator synchronization. GUI tests cover opaque-tail preservation, edits on two outputs, full-table coalescing, unavailable/disabled states, read-only rendering/navigation, and 16 aligned selectors at wide/narrow sizes.


## 28. Extended pan experiment and signal visibility policies

### Pan: bit-safe experimental endpoints

Historical experiment, **reverted in section 29**; the current supported range is −30…+30.

The captured strip command stores `pan+32` in the low six bits of offset 21; mute is bit 6 and solo is bit 7. The original Windows sweeps exercise −30…+30 (codes 02…3e). At the user's request the engine, CLI, pan dial and Matrix temporarily permitted **−32…+31**: −32=`00`, −31=`01`, +31=`3f` before flags. These three additional positions are **experimental, not capture-verified hardware behavior**. All older captured encodings remain unchanged. +32 is rejected because its biased value `40` overlaps mute; that value cannot be added to this format as an independent pan position. −33 is rejected too.

Readback still uses `(packed & 63)−32`, with flags decoded separately. Synthetic tests exercise every allowed pan with every mute/solo combination and confirm exact roundtrips and flag independence. GUI geometry keeps center at the midpoint and normalizes each side to its separate endpoint. This establishes software/bitfield consistency only: hardware acceptance, actual attenuation at the new endpoints, and whether the faint opposite-speaker signal improves remain unmeasured. The user's reported leakage at −30 does not alone establish its cause. No experimental command was sent to the real interface by this implementation.

### Quiet preamp pixel

The main 16-segment preamp display still uses section 26's approximate bar anchors. Raw 61…95 can paint **one green pixel** at the bar's bottom when permitted by the saved display threshold below, so all reported sub-floor values below raw 96 can be seen, including levels hidden by the Windows console's approximate −60 threshold. Raw 96 (floor), greater/unknown codes and unavailable/stale readings remain dark. This is a display policy using existing captured meter bytes; no quieter-level analog accuracy, peak/RMS behavior or new hardware data is inferred.

### Muted oscillator indication and empty-channel faders

Compact source selectors show a 5×5 red square beside the sine symbol when the assigned oscillator's mute bit is set: OSC1=`73[20] & 40`, OSC2=`73[20] & 80`. The UI uses the synchronized settings/draft path with pending-edit protection; unknown/disconnected state clears the indicator instead of assuming mute. The indication is shared by mixer/Matrix source icons, follows oscillator identity and adds no query or setting write.

For shared inputs assigned to Mute (no source), fader and volume-value opacity is now 8%. Muted or solo-silenced strips with a real source retain 35%; normal strips retain 100%. These are visual policies: interaction targets and volume state remain intact, and actual meter readings are never faded or synthesized from source/mute/solo controls.


### Oscillator source exclusion from clip latches

Mixer input slots assigned to OSC1 or OSC2 do not accumulate or retain full-scale clip counts. The source is resolved from the shared routing layout, so the same exclusion applies across every mix and Matrix. Assigning an oscillator clears the existing slot count/latch and removes it from the global outstanding count; selecting a non-oscillator source resumes counting future observations from zero. Instantaneous meter levels remain visible. Physical preamp and mapped stereo-output counts are unchanged.

The exclusion lives in the shared receive-time meter feed, rather than filtering displayed totals. Connection/Refresh temporarily buffers input full-scale observations until routing is known, then discards oscillator observations and retains other inputs' observations without losing preexisting non-oscillator counts. Reset also clears any deferred observations. The worker installs synchronized routing before enabling live meter accounting, and the GUI updates the policy after local routing-draft edits. These are application policies; no new USB field, acknowledgement, query or setting write is introduced. External routing changes still require Refresh as described above.


### Saved preamp display threshold

Settings → App → Preamp meter threshold selects **−95, −80, −65 or −50 dBFS**, globally for the eight physical preamp bars. The default is **−65 dBFS** to hide low-level noise-floor flicker. A preamp reading is displayed only when raw ≤ the threshold's positive magnitude; the boundary is inclusive. Thus −65 permits raw 0…65, with the one-pixel extension at 61…65, and hides 66…95. The cutoff gates the entire bar, including ordinary segments at the −50 setting. It does not rescale the existing bar anchors, alter gain/audio/routing, affect other meter types, change raw hover readouts or change clip counters/latches. Floor96, unknown values and stale/unavailable readings remain dark for all choices.

This preference is local app state, available while disconnected and in preview, and sends no USB command. Changing it saves immediately as `preamp_meter_threshold_dbfs` (negative integer) in `$XDG_STATE_HOME/d8control/preferences.json`, falling back to `$HOME/.local/state/d8control/preferences.json`. Example: `{"preamp_meter_threshold_dbfs": -65}`. Hardware synchronization/Refresh does not reset it. Writes use a temporary file and atomic rename; unrelated JSON fields are retained. Missing/invalid saved values fall back to −65; malformed files are not overwritten just by loading, and read/save errors are displayed in Settings. Invalid magnitudes and integer-overflow cases are rejected. The approximate dBFS scale qualification remains unchanged.


## 29. Pan rollback, Matrix floor text and saved mixer layouts

The user reports that −30 is sufficient on Linux. The experimental endpoints are removed: engine validation, CLI, pan dial, Matrix wheel and readback again use **−30…+30**. The established wire packing remains `pan+32` in the low six bits, with mute/solo in bits 6/7. Values outside the supported range are rejected. No hardware state is reset or written merely by upgrading; no new pan encoding is inferred. Regular/Comfortable pan readouts show C at center and signed numbers elsewhere, without L/R prefixes. Condensed uses unsigned magnitudes, including 0 at center; the dial position and signed accessibility state retain direction.

Matrix cells at exactly −90 dB use the theme's weak/gray text color for the volume value, retaining all gestures and flags. This is a visual indication of the minimum fader setting, not disabled state or new hardware mute semantics.

Clicking either mapped Monitor 1 stereo clip indicator clears **both** logical L/R counts/latches (indices 32/33) atomically, including their contribution to the global total. Both output views share the feed, so both update. Input/preamp clip resets remain individual. Future full-scale observations may relatch as before. This policy requires no USB operation and does not alter signal levels.

### Layout profiles and persistence

Settings → App → Mixer layout selects **Condensed, Regular or Comfortable** and saves immediately in the existing preferences JSON as `mixer_layout` = `condensed`, `regular` or `comfortable`. Missing/unrecognized keys use Regular. Existing threshold and unrelated fields are retained. Connection/Refresh does not reset the preference. Layout changes preserve strip settings and issue no device commands.

Component dimensions are centralized in `crates/d8-gui/src/components.rs` (`ComponentSize`); `MixerLayout::metrics` delegates to the selected Small/Medium/Large preset. The four mix strip views, source buttons, pan dials, M/S switches and volume faders use these metrics through one installed display preference. Preamp/master dials explicitly use Large; Matrix cell geometry is unchanged.

| Dimension, pixels | Condensed | Regular | Comfortable |
| --- | --- | --- | --- |
| Strip content width / padding per side | 32 / 2 | 54 / 4 | 86 / 6 |
| Between strips | 1 | 2 | 3 |
| M/S button width × height | 14×14 | 25×22 | 34×26 |
| Pan diameter | 32 | 52 | 86 |
| Fader widget / thumb width | 24 / 16 | 38 / 26 | 44 / 32 |
| Fader thumb height | 24 | 30 | 30 |
| Meter width / gap beside fader | 5 / 1 | 8 / 3 | 10 / 4 |
| Source button width | 30 | 46 | 58 |

Regular retains the preceding geometry. Condensed fits more channels with smaller controls and a closer fader/meter pair. Comfortable enlarges controls/spacing. Fader thumb hit testing uses the same profile width as drawing; pan artwork/font scales with its hit area; navigator geometry uses actual scroll content size. Horizontal offsets are proportionally adjusted on profile changes to retain the approximate channel neighborhood. Interaction values and commands remain identical across profiles.


### Further Condensed sizing and empty-source colors

Condensed now uses a nominal strip pitch of 43 px (38 content + 2×2 padding + 1 gap), down from 53 px: about 19% narrower. M/S buttons, pan and fader/thumb are smaller as listed above. Condensed omits the volume value’s dB suffix and pan’s +/− signs, retaining signed internal values, accessibility metadata, gestures and ±30 bounds. Smaller source icons leave room for source numbers. Fader drawing and hit testing both use the profile’s thumb width/height; grip artwork scales with it. Regular/Comfortable retain signed readouts; current dimensions are in the table above.

For shared inputs assigned to Mute (no source), the entire pan dial and M/S controls render at 50% opacity with their original colors. This reduces prominence without disabling controls or changing mute/solo/pan state. Real sources retain their category/accent colors, even when a strip is muted. Existing low-opacity empty-source faders and actual meter readings retain their separate policies. These refinements add no USB operation.


### Condensed typography and navigator refinement

Condensed M/S buttons use 16×14-pixel targets, a 3-pixel horizontal gap and 10-pixel text matching the PAN label. Generic strip text is 11 pixels, source numbers 12 and channel headings 14; the pan numeric display remains readable at its existing minimum size. Three additional pixels precede the PAN label in every layout. Empty-source pan and M/S controls now use 50% opacity rather than gray color conversion; existing fader opacity remains separately controlled.

The navigator viewport overlay is transparent with a thin, neutral, low-opacity outline at rest. Hovering its rectangle or dragging applies a softened accent (55% blended toward neutral), a faint fill and one-pixel outline. Hovering outside the viewport rectangle does not color it. Navigation hit targets, click/drag/wheel mapping and live meter colors are unchanged; no device operation is added.


## 30. Archived fixtures and capture review status

All 40 `.pcap` fixtures are now stored in verified individual `.pcap.zip` archives. Raw member bytes/names/hashes are unchanged, with a manifest in `Captures/archives.json`. The Rust golden-test loader and Python offline readers prefer ZIPs directly, retaining existing logical fixture names. Python 3 is required for archived Rust capture tests; runtime device control is unaffected. FX catalog source paths now point to ZIPs and identify the raw member/digest scope. Historical REA records remain original evidence. See `Captures/README.md` for extraction when using TShark/REA.

The original reference audit identified **mixes_meters.pcap** as unreviewed; section31 now completes that analysis and the audit is updated. The other supplied captures have saved analysis or golden-test coverage. Partial decoding remains: ClearQ parameter writes/outer modes are mapped, but allocation across tracks/reuse, parameter readback and bypass are unresolved; Reamp mode/sources are decoded but live app control remains unfinished; other stereo-output meter pairs need mapping. The next useful analysis is the existing four-mix meter recording, followed by discrete known-level/left-center-right plateaus if it cannot settle pair mapping or scale. No new hardware commands were sent for this audit.


## 31. Four stereo mix-bus meters (`mixes_meters.pcap`)

Continuous fader/pan motion is sufficient here: four isolated phases plus22 held settings establish the meter identities without a replacement capture. The recording actually moves **CH4**, with mix IDs in chronological order 0,3,1,2 (Monitor1,Monitor2,Headphones1,Headphones2). All825 outgoing reports are complete existing `d4 04 mix 04 attenuation packed_pan` strip writes. Each phase varies only its named pair while all other bus pairs remain at96. No new subscription or read command is needed; all levels are in periodic320-byte `73` reports.

| Named bus | L byte | R byte | Outgoing writes |
| --- | --- | --- | --- |
| Monitor1 | 204 | 205 |196|
| Monitor2 | 206 | 207 |210|
| Headphones1 | 200 | 201 |210|
| Headphones2 | 202 | 203 |209|

Offsets are zero-based. Retain each raw byte; reuse the established approximate `dBFS = -raw` display for0…95, with96 as floor and larger values unknown. The assigned input meter at211 (CH4) stays at7. Oscillator status byte20 is90hex (OSC1 unmuted, shared−6 setting), so the one-dB difference from that source setting is retained rather than inventing a new calibration. At zero fader/center, each tested bus reads10/10; hard left/right reads7/96 or96/7 in Monitor2/Headphones1/Headphones2. These differences are consistent with center loss of about3dB, not a newly isolated pan-law selection.

Monitor1 only reaches pan−25 on its leftward move, giving7/24, then reaches+30 (96/7). Headphones2 returns to+1 (10/9), not exact zero; other small+1 holds also give10/9. Final fader attenuation is83 for Monitor1 and90 for the other mixes; all final bus pairs reach96/96. These discrepancies from the shorthand notes are preserved in the ledger.

Master status attenuation stays47/50/49/35 for Monitor1/Headphones1/Headphones2/Monitor2, with Dim flags0. The much louder bus readings are consistent with a tap ahead of master attenuation; no master/Dim move was recorded, so **exact pre/post-master/Dim placement and physical output calibration remain unverified**. The bars are labelled mix buses, not physical post-master readings. Intermediate left/right updates include transient mixed values; the analysis uses stable windows beginning250ms after a held command and ending100ms before the next, only when the hold exceeds500ms. Exact peak/RMS, ballistics and clip/overrange flags remain unknown.

### Implementation

`MeterSnapshot` now retains all four named L/R pairs and offers `output(Output)`. The simulator emits the same layout. Main output controls and Matrix share the mapping and stale-data policy. Full-scale observation counters include all eight bus channels: input indices0…31, buses32…39 in Output::ALL order (Monitor1,Monitor2,Headphones1,Headphones2), preamps40…47. Clicking either side of a bus clears only that pair; global reset clears all48. Oscillator-input exclusions continue to apply to input slots; bus observations retain their own counting policy. Rendering/readback adds no outgoing writes or new queries.

### Evidence and reproducibility

Capture SHA-256 `4bc3e1288a15496061e50937c3c12cf89ee57c107c802678a9329c2b0089e3ea`; original7,544,350bytes,37,171 complete frames,71.025877seconds. There are825 OUT writes,8,878 `73` and8,877 `83` reports, no truncated records. Original bytes are stored in `Captures/mixes_meters.pcap.zip`.

Run `python3 -B analysis/meters/analyze_mixes.py` to regenerate `analysis/meters/mixes_meters.json`. It validates all825 whole reports, four phases,22 steady holds /2,471 held status reports, and845 full independent REA samples (every write plus20 selected status packets). Evidence: `analysis/meters/mixes_meters.rea.json`, `ev_20db133bc6831f47cf92662385404799876030c2523f0fe720ba00fedf0159b3`. The Rust golden test `all_four_mix_meter_pairs_match_isolated_phases_and_stable_pan_holds` independently checks all decoded bus fields, stable-window values and isolation against the archived fixture. No hardware was opened or written. All currently supplied recordings now have analysis/golden-test coverage; unresolved features remain documented rather than treated as complete.


## 32. Live Monitor 2 / Reamp output selection

Section25's captured mode/source protocol is now implemented in the engine, GUI and simulator. The GUI replaces the preview-only checkbox with a Monitor2/Reamp dropdown. Monitor2 shows the existing mix output level/mute/Dim and bus meters. Reamp hides those normal-mix controls and shows separate L/R source menus. Switching modes sends only the explicit mode command; it does not initialize or replay feed/level settings. Sources remain in the loaded bank04 across mode changes. Feed edits preserve the other side and every opaque table entry.

`Monitor2Mode::{Monitor2,Reamp}` has captured codes1/0. `DeviceSetting::Monitor2Mode` is a separate queue key (Device4), encoded as zero-filled320 bytes with `0=70,4=12,16=21,17=code`. Periodic `73[25]` bit0 updates mode independently of trim bits. The GUI protects queued/in-flight mode drafts and a bounded settling period from stale status, then reconciles to observed mode. It does not force an output-level compensation or overwrite trim. Firmware's additional mode-associated master-level changes remain actual readback, not guessed software defaults. Combined mode+trim semantics outside captured raw25 values0/1 remain a packed-field inference, with synthetic unknown-bit preservation tested.

Connection/Refresh now reads **11** queries: four mixes, five shared mixer banks08…0c, ADAT06 and Reamp04. Reamp routing is a separate required snapshot field. Query04 uses the already captured selector03/bank04 shape described in section25. Startup acquisition/rendering sends no setting writes. The full32-entry reply initializes both source selectors, including unknown raw entries without substituting defaults. Explicit Refresh reads external feed edits; periodic mode status does not establish unsolicited routing readback.

The source picker offers the shared known source groups. Reamp Preamp3/4 selections are directly capture-verified; other groups/channels reuse the common group/index routing model and are inferred for this bank, rather than newly measured. The synthetic device models mode-bit updates and table04 read/write while preserving unknown bits. It does not invent analog mode calibration or independent stored master levels.

CLI: `d8ctl monitor2-mode reamp` / `d8ctl monitor2-mode monitor2`, with ordinary `--dry-run` support. JSON status includes `monitor2_mode` and `reamp_routing` (bank04 plus all32 raw pairs). Invalid mode arguments fail before device access.

Golden tests compare all8 original `reamp.pcap` writes, decode the five observed mode plateaus, and validate simulator mode/trim/feed roundtrips. GUI checks protect pending modes, preserve opaque routing tails and coalesced edits to both sides, keep rendering in either mode write-free, and reject feed writes in normal mode. Native hardware-free interaction verifies the dropdown exposes L/R selectors and returns to the normal control layout by construction; real hardware was not opened or written during validation.


## 33. Integrated AuraVerb: initial capture findings (completed in section36)

**Current status:** section36 now supplies the missing D8 evidence and implements parameters, returns/mutes and readback. The initial evidence limits below are historical.

AuraVerb is one shared reverb fed by the 32 internal mixer input slots; its returns feed the four named mixes. Send sources follow the same global input routing as the mix tabs. There are no per-send mute/solo controls. This is distinct from allocating an insert FX instance.

### Evidence and scope

Four USBPcap249 recordings are archived unchanged. `analysis/auraverb/analysis.json` includes raw SHA-256, sizes, frame/report totals, field runs and limitations; `analysis/auraverb/*.rea.json` retains independent TShark Evidence. Reproduce offline with `python3 analysis/auraverb/analyze.py` (ZIP-aware). All offsets below are zero-based **320-byte HID payload offsets**, not USBPcap offsets. No real device was opened during implementation.

| Recording | Frames | Setting writes | Raw SHA-256 |
| --- | ---: | ---: | --- |
| AuraVerb_sends.pcap | 63430 | 419 | `8b8123177696b642f72514585318da388ececca26f029c262f5bc88eb91af206` |
| AuraVerb_params.pcap | 47630 | 427 | `43fa6c4ad5405a7b1918ffb8cd1f5c50666f6ec359188e152481ad2114818244` |
| AuraVerb_returns.pcap | 29366 | 0 | `2b5c1922d63b5446ce2d62390df23c12a62d7509f9db433f4f2e7e43126e1b30` |
| AuraVerb_init.pcap | 7946 | 0 (75 read queries) | `57b0b2e0a8f48871cfec93daff68a830749bd03418b76057616ca099aff80369` |

### Send writes and state acquisition

**Owner correction (2026-12-05): the original send PAN controls were correct. Restore them, superseding the previous report of an unidentified effect. The mapping below combines captured byte layouts with this owner confirmation; no new capture was needed.**

Start with320 zero bytes. Set `0=70`, `4=16` (hexadecimal22 meaningful bytes), `16..18=e9 04 00`, `19=slot` (1..32), `20=-level_db` (0..96), `21=pan+32` (PAN−30..+30, raw2..62; center32). All other bytes remain zero. Attenuation96 displays−∞. Sends are global across mixes, independently of mixer pan. Editing only level preserves the complete raw pan byte; editing only pan preserves level. An out-of-range raw pan is retained verbatim, displayed unavailable and never clamped during loading/rendering/level edits. Captures contain every attenuation0..96 and raw pan2..62. Golden tests reproduce all419 entire reports, including padding.

Example: send32 at−20dB/PAN+15 gives `0=70,4=16,16..21=e9 04 00 20 14 2f`. At−∞/PAN+30 it is `e9 04 00 20 60 3e`. Editing a send leaves mixer levels, routing, returns and parameters unchanged.

Read with zero-filled320 bytes: `0=74,4=10,8=18`, argumentu32 at12=0. Match a75 reply with header `4..7=40 01 00 00`, selectoru32 at8=24decimal and argumentu32 at12=0. Captured query/reply frames1387/1393. Bytes16/17 are `00 20` and remain opaque. The **32 pairs start at18**: slot n has attenuation at`16+2*n` and raw pan at`17+2*n`. Do not start at17 or swap the pair. Recorded attenuations are96; raw pan bytes are32 for slots1..8 and alternate2/62 for slots9..32. Bytes82..319 are zero. Validate attenuation0..96; preserve raw pan as unrestrictedu8 while permitting explicit PAN edits only−30..30.

Connection/Refresh reads the complete send pairs without writing defaults; startup also reads config and returns for14 total queries (section36). Unsolicited send updates/subscription/confirmation are unestablished. Queue by `AuraSend(slot)` separately from mix strips/routing, preserving the complete latest pair. CLI `aura-send SLOT LEVEL_DB [--pan PAN]` first obtains a fresh snapshot for live edits; omitted PAN preserves it. Dry-run prints only baseline queries. Status JSON exposes `pan` (null for unrecognized codes) and `raw_pan`.


### Parameter block: partial mapping only

All427 writes use `0=70,4=1d` and share `16..19=da 0b 00 01` in this recording, with varying state at20..28; other bytes zero. They are **whole-block replacements**. Section35 explains `0b` as the body length and supplies a sibling-derived Room Size candidate at19: its constant01 in this recording must not be generalized into an unconditional protocol constant. Named moves in the saved notes align with these field runs:

| Offset | Observed meaning | Captured range |
| --- | --- | --- |
| 20 | Color | 0..100 |
| 21 | Predelay | 0..150 |
| 22 | Unassigned, constant | 100 |
| 23 | Early Reflection Gain | 0..100 |
| 24 | Late Reflection Delay | 0..150 |
| 25 | Unassigned, constant | 1 |
| 26 | Unassigned, constant | 1 |
| 27 | Unassigned, constant | 2 |
| 28 | Reverb enabled | 0/1 |

First block16..28 is `da 0b 00 01 01 01 64 01 01 01 01 02 01`; last is `da 0b 00 01 64 96 64 64 96 01 01 02 01`. The on/off sequence is1/0/1/0/1, then Color, Predelay, Early, Late. Last setting write is frame29357 at56.992674seconds; capture continues to93.538496seconds. **Richness, Reverb Time, Room Size and Reverb Level movements described in the notes have no corresponding writes in this recording.** Do not label the constant fields by guessing. Exact unit/scale conversions beyond the observed UI integer ranges remain unverified.

No D8 known-state/differential parameter readback is established. Section35 now identifies a sibling-guided candidate for selector0a’s startup blob; periodic73 setting bytes16..115 and complete83 reports are constant during the parameter recording. Do not replay the first block as a default, change just an isolated field while filling unknown companions, or enable live writes from these data. The tab reserves the8 parameter names and On/Off control as unavailable until the missing writes and a matching known-state startup/readback are captured.

### Returns: commands and readback unknown

The return recording contains7339 periodic73 and7338 periodic83 reports, **no nonempty endpoint01 reports**, and no changing status settings or83 bytes matching the documented moves. Other recorded endpoint payloads are USB control/enumeration traffic, not an established AuraVerb write path. Thus no level/mute opcode, level encoding, target ID or readback can safely be assigned. Selector17's startup payload is not enough to establish return semantics. The4 return placeholders remain unavailable. Section35 adds candidate SET/GET layouts from the Discrete4 source, without promoting them to captured D8 commands. Possible disconnected/offline UI editing is an inference, not a proven cause.

Next capture: connected, audibly responding Richness/Time/Size/Level moves and all4 return level/mute changes; follow with initialization at recorded, unchanged values for all8 parameters, On/Off,4 return levels/mutes and a few nonfloor sends. Keep the source recordings and note pauses/values. This is required to finish live parameter/return controls without overwriting unknown state.

### Application and CLI

The current AuraVerb tab uses the saved strip density,32 send-level knobs, shared source menus and horizontal scrolling. Each send has its own PAN rotary below the input meter; no send M/S controls. Muted source slots retain visual fading. Section36 completes parameter/return support and section37 describes the polished controls. CLI: `d8ctl aura-send SLOT LEVEL_DB [--pan PAN]`, e.g. `d8ctl --dry-run --json aura-send 32 -20`. The engine has no GUI dependency. A successful USB send remains distinct from device readback.


## 34. Capture cleanup and reproducible provenance

All57 source files were audited as classic little-endian USBPcap249, including historical .cpap/.pcapng/.cpapng suffixes. In56 captures, original frames1…6 are the only records for bus1/device1 and its sole descriptor identity is80ee:0021; bus1/device2 has sole identity23e5:a2b4. Full-record parsing and independent TShark descriptor checks agree. These336 foreign-device records can be removed without discarding interface traffic. The remaining `preamp1.pcapng` has no such prefix or descriptor and is retained unchanged; no identity is assumed for cleanup there.

The cleanup copies the24-byte PCAP global header and every retained record byte-for-byte, including absolute timestamps, USB headers, empty requests/completions and full payloads, in original order. No repeated interface status/meter reports, unknown fields or report padding are treated as noise. It is deliberately not a general filter for all non-target addresses, and it does not discard data based on a guessed opcode or device address learned in another capture.

Original total257,494,463 bytes becomes257,475,423 bytes: only19,040 bytes removed. Individually compressed originals would total6,984,968 bytes with the same ZIP/Deflate settings; cleaned archives total6,980,281 bytes (4,687 bytes saved). Removing all57 raw working copies is the substantial folder reduction. All57 ZIPs have a single member under the old basename, CRC checks, cleaned-member SHA-256 and archive SHA-256. All raw working copies were removed after an original backup and full verification; previous Git history is unchanged.

`Captures/archives.json` explicitly retains original SHA-256/bytes/frame count alongside cleaned identity, removed frames, retained-record-stream SHA-256, device descriptor identities, original time origin and timing shift. Original record hashes are provenance, not a claim that cleaned bytes still have the original file digest. Cleaned frame ordinal + `frame_number_offset` gives the original ordinal (6 in56 captures,0 in the unchanged capture). Absolute timestamps are unchanged. Relative time has shifted only for the three initialization captures: add their stored `time_origin_shift_us` to a cleaned Wireshark relative time to compare with historical Evidence.

The shared Python parser emits `frame` in historical original ordinals, `capture_frame` in cleaned ordinals and `time_us` relative to the original origin. Metadata `sha256`/`bytes`/`frames` describe the actual bytes read and include explicit original identity and frame/time reference fields. Independent old REA comparisons check original identity from the verified lineage and still compare each retained payload against its original frame. Existing historical ledgers/Evidence are preserved. Fresh raw imports take precedence over older same-named archives and are not silently assigned their provenance.

Reproduce archive checks with `python3 analysis/verify_capture_archives.py`; supplying `--originals BACKUP.zip` additionally compares each cleaned capture against the exact filtered original records. `analysis/clean_captures.py` audits without changes by default; `--apply` first creates/verifies an original ZIP backup outside the project, and `--delete-raw` additionally removes verified raw inputs. Existing differing archives cause a review error. Source inventories,57 independent identity checks, original REA identity Evidence and validation summaries are in `analysis/capture_cleanup/`. Runtime app/USB behavior is unaffected.


## 35. Sibling project comparison — 2026-12-04 11:17 Africa/Tunis

This review reads external source and compares it passively with our stored Discrete8 recordings. **It adds no runtime commands, queries, GUI controls or hardware tests.** External implementation/schema claims are labelled separately from local capture validation. Matching packet structure alone does not establish parameter scaling, audible behavior, persistent state or complete device compatibility.

### Sources and model scope

- **[bayanisms/AntelopeControl](https://github.com/bayanisms/AntelopeControl/blob/06ae61c3bb6db0dca9e90f560487cf0a2c00a02d/README.md)**, commit `06ae61c3bb6db0dca9e90f560487cf0a2c00a02d` (2026-11-27). Rust protocol/device layers with a Tauri UI; targets original Discrete4 USB `23e5:a270`. Its [framing code](https://github.com/bayanisms/AntelopeControl/blob/06ae61c3bb6db0dca9e90f560487cf0a2c00a02d/crates/ac-proto/src/framing.rs), [report schema](https://github.com/bayanisms/AntelopeControl/blob/06ae61c3bb6db0dca9e90f560487cf0a2c00a02d/devices/discrete4/report_format.json), [link/reverb identities](https://github.com/bayanisms/AntelopeControl/blob/06ae61c3bb6db0dca9e90f560487cf0a2c00a02d/devices/discrete4/link_reverb_map_1.9.22.json) and [reverb display metadata](https://github.com/bayanisms/AntelopeControl/blob/06ae61c3bb6db0dca9e90f560487cf0a2c00a02d/crates/ac-ui/ui/assets/reverb-catalog.js) are especially useful. The repository distinguishes vendor-panel static/schema evidence from saved-device and live checks; those distinctions matter.
- **[diafebus/Antelope-Ctl protocol](https://github.com/diafebus/Antelope-Ctl/blob/4b5a76e627f2240188e4294869cc7af717a971bf/PROTOCOL.md)**, commit `4b5a76e627f2240188e4294869cc7af717a971bf` (2026-11-23). Primary model is Orion Studio SC `23e5:a221`; its [profile](https://github.com/diafebus/Antelope-Ctl/blob/4b5a76e627f2240188e4294869cc7af717a971bf/profiles/orion_studio_sc.json) and [protocol implementation](https://github.com/diafebus/Antelope-Ctl/blob/4b5a76e627f2240188e4294869cc7af717a971bf/antelope/protocol.py) contain the machine-readable contracts. The separate [Discrete8 Pro profile](https://github.com/diafebus/Antelope-Ctl/blob/4b5a76e627f2240188e4294869cc7af717a971bf/profiles/discrete_8_pro_sc.json) targets `23e5:a2b5`, **not our `23e5:a2b4`**; it reports very different passive-read behavior. Its Discrete4 SC stub also names another PID (`a2be`). Similar product names are insufficient to select a contract.

`analysis/external_repositories/sources.json` records40 retrieved source/reference files with repository commit, URL, byte size and SHA-256. Findings below cite the relevant reviewed sections. Sources were read without executing them. AntelopeControl reports MIT licensing; Antelope-Ctl’s engine/docs use GPL-3.0-or-later, while its `profiles/LICENSE` separately permits profile reuse under MIT. We record wire facts/comparisons and links, without importing upstream runtime code into our app. Local observations and reproduction are in `comparison.json` and `compare_captures.py`.

### A. General SET framing — independently checked on our device’s captures

AntelopeControl explains the command prefix as a six-bit payload ID plus a size discriminator. The four header words at0/4/8/12 are little-endian u32. SET word0 is70; word1 is logical packet length; words2/3 are extra selectors (zero throughout our captured SET corpus). At16:

```text
payload_id = report[16] & 0x3f
size_mode  = report[16] >> 6

body length N = 1..3:
    report[16] = payload_id | ((N - 1) << 6)
    body begins at17
    logical length = 17 + N

body length N >= 4:
    report[16] = payload_id | 0xc0
    report[17] = N
    body begins at18
    logical length = 18 + N

Pad the complete logical SET to320 bytes with zeros.
```

An independently expressed offline serializer reproduces **every byte of all2,783 captured SET reports across all57 recordings**, covering23 distinct observed size/prefix shapes. No zero-body SET was observed; do not extrapolate one from this check. The top two bits describe serialized byte count, not a count of semantic controls or a transaction number.

| Our observed operation | Low-six-bit payload ID | Encoded prefix | Body bytes |
| --- | ---: | --- | ---: |
| Gain / input / phantom / phase | 10 / 0f / 11 / 12 (hex) | 50 / 4f / 51 / 52 | 2 |
| Brightness / sample rate / oscillator | 0e / 03 / 0a | unchanged ID | 1 |
| Mixer strip | 14 | d4 04 | 4 |
| Routing table | 13 | d3 41 | 65 |
| AFX chain | 17 | d7 11 | 17 |
| AFX parameters | 15 | d5 plus variable count | 7,10,16 observed |
| AuraVerb configuration | 1a | da 0b | 11 |
| AuraVerb send | 29 | e9 04 | 4 |
| Stereo link / AFX processing flag | 22 / 18 | a2 / 98 | 3 |

All IDs/counts in this table are hexadecimal except the body-byte counts. This resolves why length22 occurs for both d4 mixer and e9 send operations, and why d5 parameter blocks can have different lengths. **Length at4 alone is not an operation ID.** The byte following an extended ID is a byte count, not an arbitrary effect subtype: e.g. d5 0a describes a ten-byte body, da 0b an eleven-byte body, d3 41 a65-byte body. Body fields still need their own capture-derived meanings. Reproduce with `python3 analysis/external_repositories/compare_captures.py --output /tmp/sibling-comparison.json`.

### B. High-value GET candidates already present in our startup recordings

All selectors below are hexadecimal; index0 means the u32 at12 is zero. Their requests/replies already occur in our saved D8 startup data. This review sends nothing new.

| Selector/index | Sibling interpretation | D8 observation / remaining limit |
| --- | --- | --- |
| 0a/0 | AuraVerb configuration | First11 payload bytes fit the D4 config schema. Names beyond locally swept fields remain cross-device candidates. |
| 17/0 | Four packed reverb returns | D8 bytes16..19 are02 60 00 60 in all three startup recordings. Candidate attenuation=raw&7f, mute=raw&80. Named bus order and control transitions remain unvalidated. |
| 18/0 | 33 send pairs (D4 calls the companion pan/flags) | D8 uses offset18: skip16/17, then32 attenuation/pan+32 pairs (owner reconfirmed PAN on2026-12-05). Record0 remains unknown; see section33. |
| 0b/0 | Preamp pair-link flags | Four leading D8 bytes are00 in all three startup recordings; four pairs are plausible. No positive-link readback reference yet. |
| 12/0 | D4 pan-law enum | D8 returns03 in the two original startup files and02 in AuraVerb_init. A useful readback lead, not a differential D8 verification. Orion labels this selector unknown/empty. |
| 15/0 | Remaining-featured-instance counters | D8 table begins `(00,00),(01,10),(02,10)`; resource interpretation is supported by the ClearQ transition below. |
| 0c/0 | AFX available-instance counters | Present in our FX insertion captures. Do not assume the table is a maximum budget or a list of free instance IDs. |
| 19/strip | Loaded AFX type/instance slots | D8 startup walks0..39; preserve its observed bounds. D4 and Orion have different strip/slot counts. |

The Discrete4 response schema includes fields whose meaning is only a static vendor-consumer inference. Our queries prove existence and byte layout; they do not independently prove every borrowed label. Historical original frame numbers and cleaned ordinals are both stored in the comparison ledger.

### C. AuraVerb: candidate config/returns now have specific layouts

The D4 config GET consumes bytes16..26 as `selector, room_size, color, predelay, density, early_ref_gain, late_ref_delay, richness, reverb_time, reverb_level, on`. Its SET has the same fields at18..28. Therefore candidate write/read offsets are:

| Field | SET offset | GET offset | Local validation |
| --- | ---: | ---: | --- |
| Selector | 18 | 16 | Always0 in our config writes/readback prefix |
| Room Size | 19 | 17 | Constant01 in our writes; sibling-derived label |
| Color | 20 | 18 | Write sweep locally captured |
| Predelay | 21 | 19 | Write sweep locally captured |
| Density / wet constant | 22 | 20 | Always100 locally; no extra UI control justified |
| Early Reflection Gain | 23 | 21 | Write sweep locally captured |
| Late Reflection Delay | 24 | 22 | Write sweep locally captured |
| Richness | 25 | 23 | Sibling-derived label; no local sweep |
| Reverb Time | 26 | 24 | Sibling-derived label; no local sweep |
| Reverb Level | 27 | 25 | Sibling-derived label; no local sweep |
| Enabled | 28 | 26 | Write toggles locally captured |

D8’s startup candidate is room81/color100/predelay0/density100/early11/late13/richness24/time66/level50/on1; AuraVerb_init differs at predelay11. These are **candidate decoded saved states**, not asserted factory defaults. The trailing bytes contain repeated-looking records, but the D4 schema consumes only the leading config. Orion interprets a longer tail as four reverb blocks; that does **not** override the owner’s D8 observation of one shared reverb. Tail ownership/independence remains opaque here.

D4 display metadata agrees with our captured predelay/late-delay ranges0..150, rather than Orion’s stated0..100. Its other candidate ranges are0..100 except Reverb Level1..100. The D4 Reverb Level display is nonlinear: raw1→−28dB,25→0dB,100→+12dB, consistent with `20*log10(raw/25)` plus stock rounding. Treat that as a display/scaling lead requiring a D8 reference; do not encode displayed−28…+12 directly into an unsigned wire byte.

D4’s return SET has payload ID28 (hex), two-byte body `(selector, level7|mute1)`: candidate320-byte frame `0=70,4=13,16=68,17=return_index,18=packed`. **68 is hexadecimal**: ID28 plus size-mode1; it is not the extended e8 form. This command has no local D8 capture. D4 labels its returns Monitor/HP1 and HP2/3/4, unlike our Monitor1/2 and Headphones1/2, so its output labels/order must not be copied. Its UI range stops at90 while saved raw states include96; the correct D8 floor needs the replacement capture.

D4 sends declare packed pan/mute/solo bits in their schema; our419 send writes have the high bits clear and our GUI exposes no send M/S. Preserve the distinction between a schema field and a verified D8 control. The existing runtime remains limited to the captured send shape; no new config/return writes are enabled by these notes. Replacement captures and a known-state startup are still useful to validate all8 controls, return mapping/scaling and read-modify-write preservation.

### D. FX allocation, ClearQ readback and meters

The D4 project distinguishes loaded slot identity, capability/feature masks and resource counts. Its schema uses `(type_id, signed count)` records for selector15, while selector0c holds available counts; neither table directly names a free runtime tag. Our `clearQ_1` capture now has a concrete local cross-check: type01’s two tables each move16→15 between the first pair of replies (original frames1219/1237) and the next pair (4519/4527), after the first chain assignment at3575. This supports resource bookkeeping, not a complete allocation/release algorithm. Existing type01 tags00/01 remain separate from insertion slot order.

For allocation work, acquire fresh complete chains within D8’s captured0..39 bounds, separate occupied `(type,instance)` identities from resource limits, preserve unrelated chain entries, and verify after insertion/removal. Do not choose a tag by interpreting a count as the next index or infer the device-wide pool from two instances. AFX geometry is model-dependent: D4’s reviewed schema has36 strip records with4 slots; our D8 startup uses40 strip records and its chain SET can carry8 pairs; Orion has64 outer records with8 slots. Not every stored record necessarily corresponds to a visible physical strip.

The D4 schema’s `set_eq_conf` body matches our ClearQ type/instance/band/frequency-u16/Q-u16/gain-i16/shape encoding. Its `get_eq_configs` suggests selector07, argument1 and8 records of36 bytes each: five7-byte bands plus enabled1, without a per-band selector in the read image. The Orion repository’s imported [ClearQ references](https://github.com/diafebus/Antelope-Ctl/blob/4b5a76e627f2240188e4294869cc7af717a971bf/profiles/afx/eq.json) also describe a captured plain argument0 on one D4 profile and a flagged argument80000001 on Zen Go. **Those request forms are not interchangeable or settled for D8**; our ClearQ captures contain no selector07 request. Capture ClearQ load/startup with both instances at distinct known values before adding its reader.

We do independently have a parameterized effect GET shape in D8’s two original startup captures: selector07, argument80000007, logical request length17, followed by one raw body byte (01 then02). Responses echo the full32-bit argument and carry320 at word4. That corroborates the *existence* of indexed-effect GETs, without identifying ClearQ’s request or the effect type solely by another model’s catalog. Any future generic Query representation would need u32 selectors/arguments plus optional body, rather than truncating to the current typed u8 startup subset.

D4’s [AFX meter decoder](https://github.com/bayanisms/AntelopeControl/blob/06ae61c3bb6db0dca9e90f560487cf0a2c00a02d/crates/ac-device/src/afx_meters.rs) interprets83 payload as topology-dependent peak/gain-reduction records for loaded effects, retaining unknown tails and refusing uncertain topology. This is a promising explanation of our still-opaque83 traffic, not a fixed D8 channel/clip map. Meter offsets and footprints cannot be transplanted; our existing73 input/preamp/bus mappings remain based on local captures.

### E. Differences that prevent unsafe assumptions

- **Pan law:** D8’s captured enum is1=−6,3=−4.5,2=−3,0=0dB. Orion’s document states0=−6,1=−3,2=−4.5,3=0dB. Keep our mapping; even a shared SET payload ID24 does not make its enum universal.
- **Mixer layout:** Orion writes a five-byte body (d4 05) including a send byte, and reads33 three-byte slots. D8/D4 use d4 04 and two-byte level/pan-flags slots; D8 sends have a separate e9 path. Do not append Orion’s send to our mixer writes.
- **Header lengths:** D4’s offline stock/RPC decoder matches a reply length word16 to its request. Our physical HID replies carry320; never copy that offline equality into our HID decoder. Match the complete selector/index and the correct report family/header contract.
- **Transport/report ID:** sibling hidapi/Pro paths discuss a leading00 API report-number byte. Our working direct hidraw path uses320 captured bytes. USB wire format and host API framing are different layers; no transport change is justified here.
- **Query bounds:** Orion reports a device fault after an out-of-range mixer index5. This is external hardware evidence, not a crash reproduced on D8, but reinforces using our captured per-model bounds and avoiding blind sweeps. Silence alone does not diagnose a crashed D8. No hardware query was issued during this review.
- **State ownership:** keep startup snapshots, pending drafts, unrelated fields and resource identities together. Shared family schemas are leads; they do not authorize replaying sibling defaults, borrowing channel counts, assuming licenses, or changing unknown fields.

Additional research leads: Orion describes clock-source SET payload04 with state byte19, and host audio-stream locks affecting clock/rate changes; our startup captures only show raw19=0, so neither enum nor lock behavior is established on D8. It also documents host-side link mirroring: a stored link flag does not guarantee firmware copies subsequent gain/phantom/phase edits. Keep our explicit companion-write behavior and test physical-panel changes separately. Feature/assignment masks and FX resource tables are distinct; sibling mask bits must not be used to invent D8 capabilities or infer purchased FX from remaining counts.

Priority: validate AuraVerb config/returns against the pending replacement recordings; confirm preamp-link and pan-law GETs with known states; capture a ClearQ-specific GET with distinct instance values; then correlate83 meters while changing a single known loaded effect. No app implementation changes or automated probes are part of this documentation review.


### F. Offline FX reference snapshot

The [local FX reference folder](references/antelope-fx/README.md) now stores114 byte-identical files from the same pinned revisions, including80 per-effect JSON profiles, the related Orion FX/protocol documents, model profiles, Discrete4 command/display/meter schemas and relevant framing/readback source. `references/antelope-fx/index.json` makes effect names, categories, control counts, upstream status and implementation models searchable offline. `manifest.json` records source URLs/commits, SHA-256, Git blob SHA-1, sizes and licenses; original licenses/notices are included. This broader reference collection is not a claim that all80 effects have been reviewed or validated on D8.

Verify without network/device access using `python3 analysis/external_repositories/verify_fx_references.py`. Keep upstream files unchanged and add our annotations separately. The reference files are not loaded into the app or merged into `fx_catalog.json`; local captured D8 findings remain the implementation contract. Selecting and validating one FX map at a time remains necessary.


## 36. AuraVerb completion: parameters, returns and readback

`auraverb_finish.pcap` original SHA-256 `58b11af49787fb2bb4a21d4e07d7b2eeaa405ff0262814a79b9943ff8725da4f`,14,740,337bytes,72,620frames,138.684943s. Its cleaned ZIP and original/cleaned ordinal/hash mapping are recorded in the archive manifest. Independent REA evidence and offline validation are `analysis/auraverb/finish.rea.json`, `finish.json` and `analyze_finish.py`. The capture supplies797 complete config writes and689 return writes. The operator's delayed Monitor1 unmute is accounted for: mute at original frame39375, unmute at57575 after the other returns, before restart. No recording needs to be repeated for these controls.

### Configuration

The whole SET is320 zero-padded bytes: `0=70,4=1d,16=da,17=0b`; bytes18..28 contain the eleven-byte configuration. Its indexes0..10 are selector0, Room Size, Color, Predelay, Density, Early Reflection Gain, Late Reflection Delay, Richness, Reverb Time, Reverb Level, Enabled. Density is copied unchanged from readback (100 in this capture), not initialized or exposed as an extra user parameter. Changing one field preserves all ten companions. Enabled is0/1. Existing captures establish Color/Early0..100 and Predelay/Late0..150; the new isolated runs establish Richness0..100 at25, Time0..100 at26, Room Size0..100 at19 and Level1..100 at27. Overshoots/backtracking are ordinary writes, not ambiguous actions.

GET: zero-padded320 bytes `0=74,4=10,8=0a,12=0`. Match the complete75 reply selector/index, with320-byte incoming header. Its first11 payload bytes16..26 equal the SET configuration bytes18..28. Preserve the uninterpreted reply suffix; it is not part of this eleven-byte write and does not establish extra independent reverbs. Two post-reopen config replies exactly match the final complete SET: `00 00 64 15 64 64 92 00 00 01 01`. This locally validates the earlier sibling-derived field alignment. Reverb Level is an integer raw amplitude1..100; GUI display uses the sibling-derived `20*log10(raw/25)` rounded to whole dB, consistent with its−28..+12 endpoints. Intermediate displayed rounding remains a display convention rather than an analog calibration.

### Four returns

SET:320 zero-padded bytes `0=70,4=13,16=68,17=return_index,18=packed`. The index is **0 Monitor1,1 Headphones1,2 Headphones2,3 Monitor2**, independently matched to the ordered movements and mute toggles. `packed = attenuation | (mute ? 80hex : 0)`; attenuation occupies the low7 bits. All689 full reports match the encoder, including preserved level while muting and preserved mute while moving level. Fader moves cover attenuation0..90. Existing startup reports also contain96, treated as−∞; loading it does not clamp/rewrite it. Explicit fader edits use the captured−90..0dB range, and mute edits preserve a loaded96 value.

GET selector17/index0 uses the same74/75 framing; the four bytes16..19 are packed returns in that same index order. Initial values are `00 60 00 60`; after all actions and delayed Monitor1 unmute, final SET/readback is `00 5a 00 5a`. The reopened console reads exactly those final states. No name ordering is borrowed from Discrete4's different headphone topology.

### Implementation and limits

Typed engine `AuraConfig` and `AuraReturn` are independent of GUI. Complete configs coalesce under one key, returns independently by index; all writes preserve companion fields. Startup/Refresh adds configuration0a and returns17 to the prior12 queries, for14 required read-only queries before controls enable. Missing/malformed replies cannot be replaced with defaults. The simulator implements both paths. Explicit Refresh observes external changes; unsolicited config/return echo has not been established. No background subscription is invented.

The tab exposes Reverb FX on/off, all8 parameters and four return levels/mutes below32 send-level knobs. Rendering, reconnect and loading the−∞ sentinel send no settings. CLI edits read a fresh whole snapshot before modifying a field: `d8ctl aura-param richness 50`, `d8ctl aura-param enabled 0`, `d8ctl aura-return headphones1 -30 --mute on`. Parameter arguments are raw integer values, with names color/predelay/early-ref-gain/late-ref-delay/richness/reverb-time/room-size/reverb-level/enabled. Return edits without `--mute` preserve current mute. `--dry-run` for these state-dependent edits prints baseline queries only; it does not invent companion state. CLI JSON status includes config bytes and packed returns. OS acceptance is still not a setting acknowledgement.

Reproduce with `python3 analysis/auraverb/analyze_finish.py`; it checks every write, all four field runs, the mute exception, reopened state and1,640 independent TShark packet payloads. Golden Rust tests compare all1,486 full writes, final readback and preserved density. Simulator tests cover independent returns and whole-state roundtrips; GUI tests cover write-free rendering of loaded values and the96 sentinel. Real Linux hardware validation of the newly implemented controls remains for the owner; this development used captures and hardware-free preview only.


## 37. AuraVerb control corrections and shared navigation

The D8 owner reports no send panning; section34 now treats the second send byte as opaque. `AuraSend::with_level` preserves it exactly, including arbitraryu8 values; the engine encoder/decoder, simulator, GUI and CLI carry it verbatim. No new opcode or query was introduced for this correction.

Reverb Level text displays dB via `20*log10(raw/25)`. Its text parser must perform the inverse `round(25*10^(dB/20))`, clamp1..100, and reject nonfinite input; parsing displayed0dB as raw0 was incorrect. Thus0dB→25,+12dB→100,−28dB→1. Rendering rounded text alone must never write a changed value. Other parameter editors remain raw integer values with the ranges from section36.

GUI:8 parameter dials select shared Medium52px or Large86px geometry according to available width, with wrapped, centered captions and editable values. All32 sends use smaller level dials in place of pan/fader controls. Four horizontal return faders align by column, with red mute buttons; loaded attenuation96 remains−∞ until an explicit edit. One AuraPanel owns the send states used by its tab, the last Matrix row and every mix's optional pink REV knob above PAN. They share the same slot command keys and never create per-mix reverb sends. Settings boolean `show_auraverb_send` is saved with the other user preferences, defaults false, and changes display only. The Matrix uses the same32-channel meter/viewport navigator as mix tabs; eight-channel jump buttons were removed. Dedicated AuraVerb IN/OUT meters remain unimplemented. Compact per-send strips now show the existing shared input meter tap, described below; no readings are synthesized.

**Room-dimension display lookup is already archived.** In `references/antelope-fx/upstream/AntelopeControl/crates/ac-ui/ui/assets/reverb-catalog.js`, `displays.room` contains101 raw/text entries,0..100. Entries0=`4/2/2`,1..3=`5/3/2`,4..5=`6/3/2`,100=`46/25/18`. These match the owner's initial examples. The sibling `reverb-panel.js` reads that lookup for its room-shape label. It is display metadata, not an extra USB parameter or a measured physical dimension. No need to transcribe101 labels. The GUI now draws a proportional twelve-edge room beside Reverb Level using these labels; the raw Room Size editor remains available. The immutable MIT reference and manifest pin commit06ae61c3bb6db0dca9e90f560487cf0a2c00a02d.


Matrix additionally appends an **AuraVerb Return** column after input32. Its four mix rows edit the same returns as the AuraVerb tab using the existing section36 SET command and wire indices0=Monitor1,3=Monitor2,1=Headphones1,2=Headphones2. Drag/wheel edits level; click toggles mute, preserving the other field. There is no pan, solo, source selector or return into AuraVerb itself. Loading attenuation96 does not write−90; an explicit level edit uses the captured−90..0 range. The Matrix navigator has33 tiles (inputs1–32, thenRV); the RV tile has no invented meter. Mix navigators also append RV for their return strip. Navigators are hidden when the complete row fits. No additional USB mapping or read query is introduced.


Matrix mix cells expose two14×14px Small hover switches immediately above their top edge: redM on the left, yellowS on the right, dimmed when inactive. The hover region includes both switches so they remain reachable when leaving the cell body. Muted cells have a red fill; soloed cells a yellow fill; other cells in the same mix retain their neutral fill and receive only a red border while any input in that mix is soloed. Explicit mute takes visual precedence when both flags are set. This does not set mute on solo-excluded peers or recolor/fade their level/pan indicators. Existing body click/right-click and drag/wheel shortcuts remain. AuraVerb return cells expose only mute; sends have neither flag. These are existing whole-state commands, with unchanged USB encodings.

The room drawing uses the101 archived `displays.room` dimensions as a compiled integer lookup with its upstream MIT attribution/license. One fixed projection is fitted to the largest catalogued dimensions46/25/18; every room then shares its origin, axis directions and pixels per display unit. Smaller rooms are physically smaller on screen and each dimension grows independently, without per-preset fitting/recentering. No physical units or acoustic calibration are asserted. Three edges sharing the front lower corner carry length/width/height labels; all twelve edges are drawn and rear edges are fainter. The graphic follows the current raw Room Size field, including readback and local edits, and sits immediately right of Reverb Level in the horizontally scrollable parameter row. Painting/hovering emits no command; no runtime JavaScript or external asset loading is involved.


AuraVerb's horizontal return faders now reuse the channel fader renderer and input handling via a90degree coordinate transform. Track/ticks, grooved cap, highlight/shadow and layout-dependent dimensions match the vertical faders; minimum is left and0dB is right. Return mute buttons also reuse the channel mute renderer, including inactive tint, active fill and layout-dependent sizing. No encoding or range changed: explicit return levels remain−90..0 and the loaded−96 sentinel remains untouched until an edit.


AuraVerb's enable control is a44×28 toggle in a48px column followed by an8px gap before Color; it edits the same whole-config Enabled byte10. The full toggle/eight-parameter/room row is centered, with shared52/86px parameter dials and horizontal scrolling only when needed. AuraVerb send strips have independent layout metrics: Condensed34px strip, Regular38px, Comfortable44px; all use the shared Small32px dial, plus small padding/gaps. Source selectors respect the available width while retaining their existing source-wheel/menu behavior. The ordinary mixer uses the layout-selected shared rotary preset.

A7px-high horizontal meter under each send has exactly the send dial's width and reads `MeterSnapshot.inputs[slot-1]`, the existing shared input tap **before the AuraVerb send attenuation**, not a newly discovered per-send/post-reverb meter. It uses the same−72..0dBFS segment thresholds/colors,500ms freshness gate and input clip latch as the other views. Meter disappearance does not fabricate a disconnect; stale/absent readings leave segments inactive. Click resets only that shared input's clip latch. Existing oscillator exclusions still govern counts. No new USB request, polling stream, readback field or calculated gain/pan-dependent level is introduced. Dedicated AuraVerb summed IN/OUT meter decoding remains future work.


Shared UI channel controls live in `channel_controls.rs`. `ChannelButton` is the reusable egui widget for ordinary M/S controls (including AuraVerb return mute), with explicit kind/on/solo-excluded/empty and size properties; `mini_button` delegates to that same widget at Small size for Matrix hover controls. All uses share the same `ChannelSwitch` labels and semantic colours. `solo_excluded` computes exclusion; `solo_border` supplies the same2px red stroke to monitor mute buttons and excluded Matrix cells. Exclusion alone never changes Matrix fill or indicator colours. Real mute/solo flags retain their red/yellow fills. This UI policy changes no device state or USB encoding.


`room::project` anchors vertex3 (the labelled front lower corner) at a fixed panel position. It uses twice the previous fixed projection scale based on maximum room46/25/18; viewports are176×148,200×164 and224×180 for Small/Medium/Large. There is no Room heading; the diagram has an8px gap after Reverb Level. It subtracts each current room's vertex3 before applying that common scale. The three labelled axis vectors thus depend only on their respective dimension. Raw Room Size still follows the existing device state; no setting is initialized/reset to obtain the small drawing. Dimension-label offsets keep the tiny room legible.

Both AuraVerb control groups use `layout::centered_row`: symmetric padding when they fit, horizontal scrolling when narrow. Return rows use a96px left-aligned name column, flexible100–470px fader,48px readout, the shared profile-sized M button and10px column gaps. Explicit grid widths avoid centering against hidden minimum cell widths. This is display layout only; ranges, state preservation and USB commands are unchanged.


AuraVerb sends now reflow automatically. Use a single row if all32 fit horizontally, or if height is insufficient for two rows plus the existing parameter and return controls. Otherwise draw1–16 above17–32. Width comes from `AuraMetrics::row_width`; height uses measured strip/control geometry, with conservative first-frame estimates, an8px safety margin and allowance for a horizontal scrollbar when16 still cannot fit. Measurements are invalidated on layout, width or pixel-scale changes. If a fresh measurement changes the decision, repaint to settle the layout.

One reusable `SendStrip` widget renders either arrangement. Stable global IDs derive from the AuraVerb page and absolute slot index, preserving focus, send state, routing and clip/meter identity on resize. Fitting rows are centered using `layout::centered_row`; overflow uses one shared horizontal scroll area for both rows. No query, gain, routing or setting write is caused by reflow.


### Shared component sizes and rotary modes

`components::ComponentSize` defines Small/Medium/Large for Condensed/Regular/Comfortable. Labels, source glyphs/numbers, switches, fader/thumb and meter geometry consume these central presets. Prominent preamp/master rotaries explicitly use Large; AuraVerb send controls and source icons explicitly use Small. Comfortable mixer strips are86px wide to accommodate the same Large86px rotary. Source glyph sizes are12/16/20px and source-number fonts10/12/14px.

`rotary::Rotary` is the single renderer and drag/wheel/keyboard interaction path for pan, send, gain, output and AuraVerb parameters. Straightforward `RotaryMode` branches choose labels/units and reset behavior; `ArcOrigin` selects minimum-out or a supplied center value. Props select preset size, optional colour override (theme accent otherwise), known/enabled state, opacity and saturation. Unknown values remain disabled and preserve raw data. Empty-source pan/send controls use50% opacity. Reverb uses shared bright pink RGB255/35/176, including REV labels/knobs and Matrix send row/bars. No formatting framework or new USB mapping is involved.

M/S pairs use top-aligned layout and common preset dimensions, including Small Matrix hover buttons; inactive Solo border strength is0.20 versus Mute0.30. Rendering, changing layout and fading controls never write state. Existing range validation, full-state preservation and whole-dB/integer edits are unchanged.


### Compact Matrix and mix return strips

All four mix views append a pink REV return strip after input32. It reuses the shared channel fader and Mute button, aligns its fader with the input strips, and edits the same `AuraReturn` owned by `AuraPanel` as the AuraVerb tab and Matrix return column. It has no source, pan, solo or synthetic meter. A loaded attenuation96 continues to display infinity; rendering or editing Mute preserves that sentinel. Explicit level edits use−90..0 and preserve Mute and every other mix return. Return commands are unchanged from section36.

Main channel content widths are32/54/86px, each6px narrower. The Small/Medium M/S widths are14/25px so pairs remain within the narrower strips. Matrix uses central48×32px boxes (4px narrower),58px column pitch (6px narrower) and alternating `layout::strip_fill` backgrounds extending through headers and all rows. Header meters reuse the7px-high horizontal `MiniLevelMeter` with48px width, the same fresh shared input reading, segment colours and clip-reset target as AuraVerb. No return meter or new meter stream is inferred.

The shared navigator draws nothing and clears stale offset when content width fits the viewport (0.5px rounding tolerance); resizing can restore it. Mix rows reserve its height only when needed. During a held Matrix gesture, only the cell containing the press origin may expose M/S controls, including its above-cell button area; dragging across another cell cannot reveal that cell's controls. Normal hover resumes on release.

AuraVerb off dims only its parameter captions, knobs, value editors and room to40% opacity. Those controls remain editable to prepare settings while bypassed; the enable toggle, sends and returns keep their normal presentation. Dimming itself sends no command and preserves all parameter values.


## 38. Read-only meter explorer and unassigned byte identities

The Meters tab groups all verified physical preamps, shared inputs and four stereo buses, with the observed preamp mirror block shown separately. Known meters reuse the normal bars, clip latches and preamp display threshold. Raw values appear below each bar. The lower, horizontally scrolling grid retains **452 candidate-byte identities**, not452 asserted physical meters. Labels are stable across packet order, signal activity and scroll position; Jump to goes directly to a number. Hover gives report family, zero-based report offset and decimal/hex value.

| Candidate IDs | Family | Zero-based report offsets | Mapping |
| --- | --- | --- | --- |
|1–68 |73 |124–191 |offset=number+123 |
|69–148 |73 |240–319 |offset=number+171 |
|149–452 |83 |16–319 |offset=number−133 |

For example, Unknown3 is73[126], Unknown149 is83[16], Unknown452 is83[319]. The73[116..123] preamps,73[192..199] observed copies,73[200..207] buses and73[208..239] shared inputs are labelled known rather than duplicated among unknowns. Fields before116 are settings/header rather than selected meter-region candidates. Retain constant bytes and tail bytes; do not filter/reindex based on observed activity. Some candidates may be padding or flags. If a candidate gains a verified label later, preserve its numbered identity for existing observations.

`RawMeterFrame::from_report` accepts only fixed 320-byte73/83 reports with `[1..4]=0,0,0` and `[4..8]=40,01,00,00`, retaining all 304 payload bytes16..319 unchanged. The candidate index and frame parser belong to the engine and have no GUI dependency. The GUI's transport wrapper captures both families on actual reads, including reports interleaved with queries;83 remains `Incoming::Other` for the existing engine synchronization state machine. No query, subscription, SET or activation request is added.

The two raw frames have independent receive times, latest-only replacement and500ms freshness. Expiry removes the value rather than retaining a frozen measurement or substituting zero. Disconnect/Refresh/reconnect clearing removes both frames; startup waits for a fresh stream after synchronization. Preview does not manufacture raw candidate values. Worker redraws stay throttled to about30fps, including when only83 is arriving. Existing primary meter clip accounting runs once per73 report; raw zeroes and mirrored values never add clip counts.

Unknown bars show a linear **raw byte0–255** with no dBFS label or clip inference; higher byte means a taller raw-value bar, not necessarily louder audio. A73 attenuation byte can therefore move opposite to a normal level meter.83 may include topology-dependent FX peak/gain-reduction records (sibling evidence in section35), with different ranges/directions; its addresses must not be assigned fixed FX/channel names from that evidence. Keep the loaded FX chain unchanged when correlating an unknown83 byte, or record the topology change. This explorer is an observation aid, not a new decoder of those quantities.

A shared labelled tile composes known bars and a distinct raw-byte bar. Small/Medium/Large tile dimensions live in `ComponentSize`; the overview explicitly uses Small. The unknown grid uses as many86px tile rows as the remaining visible height permits, with4px row gaps and space reserved for its horizontal scrollbar. Columns are balanced across those rows in numeric order; all rows scroll horizontally together. Rendering is limited to visible columns while the complete payload remains available. Its byte IDs and values continue updating while offscreen. Resizing changes positions, never byte identities. Section40 retires identified candidates and replaces Jump to with a default-checked visibility checkbox.


## 39. Unknown status variables and Windows observation

The Variables tab covers only still-unassigned portions of73[16..115]; the meter regions remain in section38's separate explorer. Its initial84 stable entries are assigned by increasing report offset with the following masks. Each number refers to one byte or its unassigned bits, not an asserted hardware quantity.

- Exclude whole known fields18 (sample rate),20 (oscillators),26 (brightness),28..32 (output level/mute, including Line Out31) and33..40 (preamp gains).
- At25 retain unknown maskE2; mode bit0 and trim bits2..4 are assigned.
- At41..42 retain maskAC, excluding mode bits0..1,48V bit4 and polarity bit6. At43..48 retain maskAE: mode2 has not been established on preamps3..8, so bit1 is not suppressed there.
- At69 retain maskE8; known Dim flags0,1,2,4 are excluded.
- Every other byte16..115 is retained with mask FF, including constant/reserved-looking data. Header bytes 0..15, known values and meter bytes do not become Variables entries.

The catalogue is `unknown_status_fields()` in the engine. Preserve IDs if meanings are later assigned; filtering activity must never renumber observations. Decimal/hex/binary show only the masked unknown value. Alternate signed8 and LE16/32 views are display interpretations, not decoded types; a multibyte view is allowed only when every adjacent byte has mask FF, so it cannot leak known neighboring fields. No unit or semantic name is inferred.

Every accepted73 report updates bounded per-entry min/max, transition count and last-change time in the shared receive feed. A0→1→0 excursion counts twice even if both changes happen between GUI frames. Known-bit changes alone do not increment masked entries. First observation seeds values without recording a transition. Local reset reseeds against the latest frame; connect/refresh/disconnect clearing drops observations. Current values expire with the existing500ms receive freshness; Pause explicitly freezes a local snapshot while USB reading continues. This view sends no requests and does not claim access to query-only parameters or outgoing vendor commands.

Windows uses hidapi2.6.7's Windows backend (now upstream C; section44 supersedes the original Rust-native choice), which requests shared read/write access on the HID collection; this app never uses its output path. Input reads accept the existing 320-byte report or an otherwise complete321-byte zero-ID-prefixed report. Device selection is exact VID23E5/PIDA2B4; prefer captured interface3 only when that metadata exists, otherwise require a unique path. Linux retains its existing hidraw/control locking implementation. The Windows transport rejects all vendor writes. No WinUSB/libusb driver replacement.

The separate Observe worker does not construct/synchronize an Engine, query state, poll mixes, acquire a write lease or send settings. Connect opens the input handle and immediately waits for real cyclic data. Only Meters, Variables and local Settings are exposed; hardware controls remain disabled, and a second guard discards queued GUI commands. The worker also rejects direct Send requests. Refresh clears local observations and waits for fresh input. Unknown routing in a passive session does not invent source assignments or count possibly oscillator-driven logical-input clips. Physical preamp/output readings retain their existing interpretation.

Windows HID shared access permits multiple clients only when the other client/driver also allows it. Our Windows build and Wine preview do not establish coexistence with Antelope's actual console. Microsoft describes shared HID collection access in [HID architecture](https://learn.microsoft.com/en-us/windows-hardware/drivers/hid/hid-architecture); hidapi's [native implementation](https://github.com/ruabmbua/hidapi-rs/tree/v2.6.7/src/windows_native) supplies the backend.


## 40. Owner-correlated AuraVerb meters, screen selection and Talkback

These mappings come from the owner's live Discrete8 readout correlations (December5), not a newly labelled USBPcap capture. Original diagnostic numbers stay fixed when a field is identified; they are never compacted or reused.

| Original ID | Zero-based full-report address | Meaning |
| --- | --- | --- |
| Meter69 |73[240] |AuraVerb mono input |
| Meter71 |73[242] |AuraVerb stereo return/output left |
| Meter72 |73[243] |AuraVerb stereo return/output right |
| Variable36 |73[67] |Talkback active flag08; source high nibbleF0 |
| Variable81 |73[112] |Interface screen meter group0–11 |

Meter70 at73[241] remains unknown. The three AuraVerb bytes use the existing negative attenuation decoder provisionally: raw0 displays0dBFS,1..95 displays negative raw dB,96 is floor and larger codes are unknown. Their exact calibration, pre/post-global-reverb-level tap, ballistics and hardware clip semantics still need correlation; the UI does not compute them from send or return gains. The input is mono, the output pair is global/shared across all four per-mix return strips. Return mute/fader changes do not fade or scale measured meter values in software. Display zero latches use the existing app policy, not an asserted hardware clipping flag; clicking either output latch clears both. Freshness is500ms from actual receipt. Preview initializes all three to96 and manufactures no signal.

The Meters overview now labels AuraVerb IN/L/R. The AuraVerb parameter row has IN below the toggle and OUT beside Reverb Level, and mix return strips show the shared stereo pair. Unknown meters has a checkbox before its heading, checked by default; unchecking hides only its grid/toolbars. Jump to is removed. There are449 remaining unknown candidates, retaining IDs1..452 with69/71/72 absent; all payload bytes remain retained internally.

Screen group codes in73[112]:0 Preamp,1 Computer Play,2 ADAT In,3 S/PDIF In,4 Line Out,5 Headphones1 Out,6 Headphones2 Out,7 Monitor Out,8 Reamp/Monitor2,9 ADAT Out,10 S/PDIF Out,11 Mixer In. Unknown future codes must remain raw/unknown until explicitly edited. This changes the interface screen's meter display, not routing. The selector is below brightness in Settings.

Talkback byte73[67]: `active = (byte & 0x08) != 0`; `source = byte >> 4` with0 internal mic and1..8 Preamp1..8. Source9..15 is unknown. Bits0..2 remain unassigned: Variables retains#36 with mask07, so pressing TB or changing its source alone does not count as an unknown transition. Variable#81 is removed entirely; the unknown-status catalogue now has83 entries, still numbered up to#84. Variable#37 at73[68] remains fully unknown (mask FF): observed28 with internal mic and40 with a preamp does not establish its function, and no control edits it. Alternate multi-byte diagnostic views cannot incorporate the newly known bytes/bits.

### Candidate SET recipes — sibling-derived, pending D8 hardware confirmation

No outgoing D8 recording accompanied these live observations. The implementation borrows only the following SET recipes from the pinned sibling references. These are **inferences**, distinct from the owner-confirmed D8 readback offsets/bit layout. The Orion readback bit layout differs and is not used.

All writes are320-byte reports initially zero-filled, `[0]=70`; byte4 holds the logical length shown below. Unlisted bytes stay zero.

| Control | Byte4 | Payload bytes starting at16 | Allowed value |
| --- | --- | --- | --- |
| Screen meter |13 |49 00 source |0..11 |
| TB source |12 |27 source |0..8 |
| TB momentary |12 |1F active |0 release,1 press |

Screen recipe: `references/antelope-fx/upstream/AntelopeControl/devices/discrete4/report_format.json`, `set_peak_source`, payloadID9/bank0. Talkback recipes: pinned `Antelope-Ctl/PROTOCOL.md`, `talkback_source` and `talkback_button`. Do not substitute packed73[67] for the source/active argument or write byte68. The simulator changes onlyF0 or08 in its stored byte67, preserving the other bits; live devices are expected to implement these distinct commands, but need verification.

TB plus its source selector appear inline immediately after Meters. TB is momentary (hold mouse or focused Space), observes physical active state and emits no SET from rendering/readback alone. Local release, focus loss, disconnect/reconnect and worker shutdown release an app-originated hold; failure cleanup attempts release best-effort. A hold seen only in the physical interface is never automatically released. Windows Observe remains strictly read-only: these controls show state but writes are disabled/rejected; no startup SET or extra query was added.

Native background dragging starts only after a primary press begins outside an enabled interactive widget and moves beyond6px. Buttons/sliders/rotaries/scrollbars retain their gestures. ScrollArea background drag-to-pan is disabled to allow blank-space window dragging; wheel/trackpad scrolling, scrollbars and mixer navigators remain available. Variables is adjacent to Settings in the tab bar.


## 41. Both cyclic families in Variables

Variables now includes the remaining 83 fields/bits from 0x73 and **all 304 payload bytes of 0x83**, for 387 cards when All packets is selected. The packet selector filters All/0x73/0x83 without changing identities. Header bytes 0..15 are excluded. Labels use `73#1`…`73#84` (identified#81 absent), and `83#1`…`83#304`. For0x83, `offset = number + 15`; therefore83#30 means0x83[45]. These same 83 payload bytes remain available as raw bars in Meters: original meter candidate number equals `148 + variable_number`. Showing numeric interpretations does not establish that a byte is a parameter or a meter; FX topology may change its meaning.

Footer `0x73[67] & 07` means report family, zero-based byte offset and unknown-bit mask. Colour the mask digits using the theme accent when mask is not FF, indicating at least one bit has a known meaning; FF remains subdued. Decimal/hex/binary and change statistics reflect only the mask. Alternate LE16/32 views require wholly unknown adjacent bytes in the same family and cannot run beyond byte 319. All 304 fields from packet `0x83` currently have mask FF.

Both families independently record receive-time min/max and transition counts in bounded arrays, with independent 500ms expiry. A report from one family never refreshes or overwrites the other's data. Pause snapshots both together; Reset reseeds both against their latest packets. Changed only applies after family selection, preserving identities. The UI names packet IDs with `0x` prefixes where they could be confused with a decimal count. Card widths are 84/96/112px for Small/Medium/Large, with4px padding/gaps. Numeric values use one space before hex; statistics show `Count N · minimum->maximum` on one compact label instead of separate Changes/Min/Max lines. No new USB request or write is involved; Windows Observe remains read-only.

The archived interrupt-IN audit covered 45 captures and 575,423 full 320-byte reports: 287,442 of 0x73, 540 of 0x75 and 287,441 of 0x83; no other first-byte families appeared on that endpoint. Standard USB management and audio traffic are outside this statement. The Variables catalogue does not include the query-specific 0x75 bodies.

Owner hardware feedback: the momentary TB SET works; the sibling-derived `27 source` SET does not change the Talkback input. Its write mapping remains unresolved even though the 0x73 readback mapping is known. A targeted outgoing source-selection capture is needed before correcting it; no source-write fix is claimed here.

Unknown-meter numeric readouts use a three-second theme-accent highlight after the latest changed incoming byte. Tracking covers both cyclic families and offscreen candidates; the first observation seeds the baseline without flashing. Identical packets do not extend the timer, missing/stale values stay unhighlighted, and disconnect/Refresh clears timestamps. The candidate ID, bar and tile background do not change colour. This local display aid adds no USB requests or semantic inference.


## 42. Meter overview groups and ADAT source mirrors

The overview uses compact, non-stretched outlined groups in this order: Preamps8, Preamp mirrors8, Mixer Inputs32, Mix buses8, Line Outs8, ADAT In16, ADAT Out16, S/PDIF In2, S/PDIF Out2, AuraVerb3. Line Outs, ADAT In and both S/PDIF groups have empty unavailable readings and `(soon)` legends; no stream-byte assignment is inferred for them. Blocks wrap in order with viewport width; individual groups wrap channels only when a complete group is wider than the viewport. Alternating channel backgrounds are shared with the mixers and apply to unknown tiles too. Settings and the overview use one legend/outline component, with centrally sized typography and padding.

ADAT Out is a **source mirror**, not a new measured output tap. Use the current bank06 source assignment for each of16 outputs. For a Preamp source, show the corresponding fresh physical preamp reading; for Mute with a fresh known snapshot, show floor96. For other source groups, reuse a fresh shared-input reading only when the known shared mixer routing assigns that exact group/channel to a logical input (first matching slot; duplicates are valid). If routing, source identity or the matching measurement is unavailable, show an empty meter. Do not derive level from oscillator settings, gain, send or output attenuation. Reuse the source’s existing clip latch; do not count the mirror as a new clipping stream. Tooltips identify source mirrors rather than claiming an output meter. Passive Windows Observe has no query-read routing tables, so its ADAT mirrors remain unavailable.

All physical/logical known bars share one dark track renderer and common inactive-segment/clip colours. Vertical, horizontal and stereo variants and the raw candidate bars use that same track. Active segment colours, calibration, freshness, threshold preferences and clip/reset behavior are unchanged. No new USB read or write is added.


## 43. Windows discovery diagnosis and HID descriptors

The reported Windows VM failure is not yet localized to enumeration, collection selection, opening or input reading; obtain the exact GUI error and `d8ctl devices --json` before changing transport behavior. A host-side check confirms that the matching 23e5:a2b4 device is captured by the running VM. This establishes pass-through ownership, not Windows HIDClass registration or permission to open its collection. A read-only VM screenshot also shows successful 320-byte interrupt-IN traffic in USBPcap; that does not prove our HID API can access it.

The saved `winapp_init.pcap.zip` full configuration descriptor is 243 bytes. Interface 3/alternate 0 has class03/subclass00/protocol00, two interrupt endpoints82/01, each with max packet size 0140 (320) and interval06. Its HID descriptor is `09 21 11 01 00 01 22 36 00`: HID 1.11 and a 54-byte report descriptor. The exact report descriptor is:

```text
06 a0 ff 09 01 a1 01 09 02 a1 00 06 a1 ff 09 03 09 04
15 80 25 7f 35 00 45 ff 75 08 96 40 01 81 02 09 05
09 06 15 80 25 7f 35 00 45 ff 75 08 96 40 01 91 02 c0 c0
```

It declares a top-level Application collection at usage page FFA0/usage 1, a nested Physical collection and320 8-bit input/output values; there is no Report ID item. This supports the existing 320-byte unnumbered payload framing. Windows API prefix handling still follows the backend contract; the descriptor does not identify the currently bound Windows driver or establish the cause of failed discovery.

Before the section44 compatibility change, Windows discovery enumerated native HID collections and filters the exact VID/PID, preferring interface 3 when available. That Rust-native implementation can omit interface paths it cannot open for metadata, and normal transport opening initially requests shared read/write access even though our observer never calls its vendor-write functions. Neither fact alone proves this failure’s cause. Retain strict device identity and observation-only behavior until Windows evidence distinguishes the failure.

`scripts/diagnose-windows-usb.ps1` and its batch launcher collect the CLI’s filtered HID list plus Antelope-specific PnP IDs, status, hardware IDs, service and signed-driver information. CIM queries provide a fallback when PnP cmdlets are unavailable. The report records failures instead of substituting empty success, and sends no vendor commands or driver changes. The packaged launcher is `diagnose-usb.bat`. Windows execution of this helper still needs the owner’s report.

Windows background: [Microsoft HID collection discovery](https://learn.microsoft.com/en-us/windows-hardware/drivers/hid/finding-and-opening-a-hid-collection) and [device service property](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/devpkey-device-service). Captured USB descriptors, host ownership checks and API inferences above are distinct evidence sources.


## 44. Healthy Windows HID collection with empty application enumeration

The owner’s d8-usb-diagnostics.json reports successful CLI discovery with an empty device list, while both PnP and CIM identify the expected HIDClass collection and interface 3. The hardware IDs include VID 23E5/PID A2B4, MI03 and usage page FFA0/usage 0001. Microsoft’s USB Input Device is bound to HidUsb, both it and the vendor-defined collection have ProblemCode 0/Status OK, and the Antelope audio parent remains on its vendor driver. The diagnostic helper itself reports no errors. A sanitized summary/source hash is saved in analysis/windows/discovery_report_summary.json; serial/instance identifiers are not copied into the repository.

This rules out an absent HID collection in the supplied inventory. It does **not** reveal which low-level enumeration call omitted it, or prove simultaneous streaming with the console. Our previous Rust-native HIDAPI backend can omit paths on metadata-open failures; exact cause is still unknown. Avoid treating this as evidence to reinstall or replace the audio driver.

The compatibility build disables the `windows-native` feature of pinned hidapi2.6.7, selecting its bundled upstream Windows C implementation, statically linked. This is a backend change inside the application, not a USB driver change or a WinUSB/libusb transport. Native Windows source builds need the C/MSVC tools already documented. VID/PID validation, interface 3 preference, fixed 320-byte report parsing and the transport’s prohibition on all vendor writes remain unchanged. Device-level confirmation is pending; no successful D8 open/read is claimed from compilation or Wine tests.

On Windows, `d8ctl devices --json` now includes backend=`hidapi-windows-c`, total enumerated HID collections and metadata for Antelope-looking candidates: path, reported VID/PID, usage page/usage and interface number. Path hints qualify **diagnostic output only**; matching/opening still requires the actual VID/PID. This distinguishes missing collections from unexpected metadata without loosening device identity. Errors identify the backend and enumeration count, and separate discovery from opening. The existing PowerShell helper automatically retains this expanded JSON.

The extended helper also calls Windows HID interface enumeration directly and probes metadata, read-only and read/write **handle access** for Antelope paths, recording CreateFile/GetAttributes errors and VID/PID results. These are metadata-only probes: no input reports are read and no feature/output reports are sent. This distinguishes library filtering from native listing, handle permissions and attribute-read failures. This extension still requires an owner-run validation; failures are retained in the JSON instead of blocking the other report sections.

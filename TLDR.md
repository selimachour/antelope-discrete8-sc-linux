# USB control protocol: the short version

This is a practical introduction to what we know about the **Discrete 8 Synergy Core over USB**. It explains the control connection, not the audio stream, and does not cover Thunderbolt. For the evidence, all capture details, and the implementation contract, see [Technical.md](Technical.md). For project setup, see [DEVELOPMENT.md](DEVELOPMENT.md).

**How certain is this?** The bytes and examples below come from recorded Windows control-panel traffic. Some meanings are derived by comparing the bytes with the user's actions; extending a pattern to uncaptured channels or values is an inference. The Python controller's preamp-1 gain write was also tried successfully on real hardware. Do not assume that a successful USB write means the hardware applied a setting, or that an untested control has the expected behavior.

All byte offsets below start at **0** and refer to the HID report, not the capture file header. Values such as `70`, `4f` and `0a` are **hexadecimal** unless explicitly described as decimal.

## The connection

The interface identifies itself as USB `23e5:a2b4`. USB interface 3 is a vendor-specific HID control interface. Linux exposes it as `/dev/hidraw*`. The audio interfaces are separate and normally handled by `snd-usb-audio`.

| Direction | Endpoint | Data |
| --- | --- | --- |
| Computer → interface | `01` (interrupt OUT) | One 320-byte report per command |
| Interface → computer | `82` (interrupt IN) | 320-byte reports containing state or query replies |

There is **no HID report ID** in the captured device format. Write the 320 bytes as one report; don't prepend a zero byte. A short write is an error, not a reason to send the remainder as another report. In a USB capture, the OUT submission and its successful completion are two records for one transfer, not two commands.

The first byte helps identify a report:

| Byte 0 | Direction | Known use |
| --- | --- | --- |
| `70` | Out | Set a parameter or send a complete state table. |
| `74` | Out | Ask for a state block. |
| `75` | In | Reply to a `74` query. |
| `73` | In | Periodic report containing preamp state. |
| `83` | In | Observed, but mostly undecoded. |

Bytes 4–7 look like a little-endian meaningful-message length (`13` for a 19-byte preamp command, for example), but that meaning is still a hypothesis. Regardless, captured HID reports are always 320 bytes.

## A small write: preamps

Start with 320 zero bytes. For gain, input selection or phantom power, fill in these positions:

| Offset | Value | Meaning |
| --- | --- | --- |
| 0 | `70` | Setting write |
| 4 | `13` | Observed preamp header |
| 16 | `50`, `4f`, or `51` | Gain, input type, or 48V respectively |
| 17 | `00`–`07` | Preamp number minus one |
| 18 | See below | Setting value |

**Gain (`50`):** byte 18 is a signed 8-bit number in dB. The controller accepts whole values from −12 to +65. For instance, −12 = `f4`, 0 = `00`, +20 = `14`, and +65 = `41`. Encode with `gain_db & 0xff`; decode values ≥ 128 by subtracting 256. The listed endpoints and examples were captured on channels 1, 2 and 8; intermediate values and other channels follow the inferred pattern.

**Input (`4f`):** byte 18 is `00` for mic, `01` for line, or `02` for instrument. Mic and line were captured on channels 1, 2, 3 and 8; instrument was captured on 1 and 2. The Rust controller restricts instrument mode to 1 and 2.

**48V (`51`):** byte 18 is `01` for on or `00` for off. This is an explicit setting, not a toggle. Writes and matching status changes were captured on channels 1 and 8; other channel addresses follow the inferred layout. Behavior when switching input modes with 48V enabled is not established.

For example, set **preamp 2 to +20 dB**: create 320 zero bytes and set `report[0]=70`, `report[4]=13`, `report[16]=50`, `report[17]=01`, and `report[18]=14`. Channel 2 becomes `01` because preamp addresses start at zero.

## Reading preamp state

The device sends periodic `73` reports. For a **one-based** preamp number `ch` from 1 to 8:

```text
gain byte       = report[32 + ch]     # signed 8-bit dB
input/flags     = report[40 + ch]
48V on          = (input/flags & 0x10) != 0
input mode      = input/flags with the known 0x10 flag cleared
```

After clearing `0x10`, known mode values are 0 for mic, 1 for line, and 2 for instrument on channels 1–2. Preserve unknown flag bits and show an unknown mode instead of guessing. Captures independently label several channels; the remaining contiguous channel layout is inferred. An observed `73` state change is useful readback, but it is not a decoded transaction acknowledgement.

## Reading a state block

Normal queries are also 320 bytes, initially zero:

| Offset | Value |
| --- | --- |
| 0 | `74` |
| 4–7 | `10 00 00 00` |
| 8–11 | Selector, little-endian 32-bit integer |
| 12–15 | Argument, little-endian 32-bit integer |

The matching `75` reply repeats the selector and argument at offsets 8 and 12, and contains data starting at 16. For normal queries, byte 4 of the reply begins `40 01 00 00` (320 in little-endian). Some selector-`07` requests have a different captured format; do not apply this simple recipe to those exceptions. Periodic `73` reports can arrive between a request and its reply.

- **Monitor 1:** set byte 8 to `04`, argument zero. For slot `n` (1–32), the reply's volume attenuation is at `16 + 2*n`, and packed pan/mute/solo is at `17 + 2*n`. Bytes 16–17 and the rest after the known strip region remain opaque.
- **Routing bank:** set byte 8 to `03` and put the bank number at byte 12. In the reply, byte 16 repeats that bank and 32 two-byte entries occupy bytes 17–80. The current source resolver reads banks `08`–`0c`.

The app reads the preamps, the Monitor 1 snapshot and these five banks before enabling the corresponding live controls. Refresh reads again; it does not write default settings. Other query selectors and other mix identities are not fully understood.

## Monitor 1 mixer writes

A mixer slot is a position in Monitor 1, not necessarily a physical preamp. Its source is set separately. A write carries the **whole strip state**: volume, pan, mute and solo together. Preserve the other three fields when changing one.

Start with a zero-filled 320-byte report:

| Offset | Value |
| --- | --- |
| 0 | `70` |
| 4 | `16` |
| 16–18 | `d4 04 00` — observed Monitor 1 prefix |
| 19 | Slot **1–32 directly** (`01`–`20`), unlike preamp addressing |
| 20 | Positive attenuation: `-volume_db` |
| 21 | `(pan + 32) | mute_flag | solo_flag` |

Volume is −90…0 dB, so −20 dB is decimal 20 or `14`; 0 dB is `00`. Pan is −30…+30, with center encoded as decimal 32 or `20`. Set mute with `0x40` and solo with `0x80`; read pan from the lower six bits and subtract 32. Combining both flags is inferred from their separate bits. Do not assume byte 18 selects another mix: its role is unknown.

Example: slot 2, −20 dB, centered, not muted or soloed: `report[0]=70`, `[4]=16`, `[16..18]=d4 04 00`, `[19]=02`, `[20]=14`, `[21]=20`. All other bytes are zero. The same state fields are decoded from the `75` Monitor 1 reply described above.

## Changing a shared input source

Sources are shared across mixes; multiple slots may use the same source. A routing write sends an **entire 32-entry table**, not just the changed slot. Start from a fresh read and preserve all unaffected entries.

Set byte 0 to `70`, byte 4 to `53`, bytes 16–17 to `d3 41`, and byte 18 to the bank (`08`–`0c` in the observed resolver). The 32 entries occupy bytes 19–82. For slot `n`, its pair starts at `19 + 2*(n-1)` and is `[group, index]`:

| Source | Group | Index |
| --- | --- | --- |
| Preamp 1–8 | `00` | channel minus one |
| Emulated mic 1–8 | `0b` | channel minus one |
| Computer playback 1–24 | `01` | channel minus one |
| ADAT input 1–16 | `02` | channel minus one |
| S/PDIF input 1–2 | `03` | channel minus one |
| Mute | `09` | `00` |
| Oscillator 1–2 | `0a` | channel minus one |

Code `04` is an **internal reference**, not a user-selectable source. The captured layout suggests that some slots point through bank `08`, while direct slots use banks `09`–`0c`; the exact vendor meaning of those banks is not established. The engine follows the actual loaded entries, preserves opaque bytes and refuses inconsistent reference paths. See [Technical.md's routing section](Technical.md#5-shared-mixer-input-source-routing) before implementing writes.

## FX: what is known and what isn't

For the captured AFX track 1, adding or removing an effect writes a complete ordered chain. The 320-byte report starts with `70` at byte 0, `23` at byte 4, `d7 11 00` at bytes 16–18, then `[effect type, instance tag]` pairs starting at byte 19. Example type codes include Tremolo `35`, Space Flanger `36`, and AutoWah `43`. The same effect can have different instance tags. Four populated positions were observed; an apparent eight-pair area does **not** establish an eight-effect limit.

A captured Tremolo bypass/enable uses `70` at byte 0, `14` at byte 4 and `98 tag 35 enabled` at bytes 16–19, where enabled is `00` for bypass and `01` for on. Notice that the tag and effect type are reversed compared with a chain pair. Other tracks, allocation rules, many bypass cases and **FX parameter wire encodings are unknown**. [fx_catalog.json](fx_catalog.json) records additional captured effect type mappings and their evidence; a mapped type code does not mean its parameters are decoded or that the app can control it.

## A sensible control loop

1. Open the matching USB HID device and read its current state; never treat a cached layout as a fresh device snapshot.
2. Validate values and retain unknown fields. Read complete mixer or routing state before editing a single member.
3. Build one full, zero-padded 320-byte report using the appropriate recipe and write it once.
4. Watch the appropriate state reports or explicitly query again where supported. USB transfer completion is not proof that the desired setting took effect.
5. On disconnect or error, discard pending writes and read fresh state before allowing more edits. Avoid simultaneous writers unless their interaction has been investigated.

See [Technical.md](Technical.md#11-standalone-implementation-contract-no-captures-required) for the detailed implementation contract, packet examples, confidence levels and remaining unknowns.

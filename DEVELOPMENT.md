# Discrete 8 control app

The Rust workspace separates the device engine from its two front ends:

```text
d8ctl (command line) ───┐
                       ├── d8-engine ── Linux hidraw ── Discrete 8 SC
d8control (egui/wgpu) ──┘
```

| Package | Responsibility |
| --- | --- |
| `d8-engine` | Typed commands, queries, report decoding, synchronization, synthetic preview and Linux HID I/O. Uses rustix for safe nonblocking open flags. |
| `d8-cli` | Arguments, readable output and JSON output. Builds without the GUI. |
| `d8-gui` | egui layout rendered with wgpu; a worker thread owns the engine and USB connection. |

Both front ends call the engine directly. There is no daemon, IPC protocol or GUI subprocess dependency. A GUI does not need to be running for the CLI to work. If a shared background service becomes useful later, the engine can move into it without changing the packet encoder.

## Build and run

Install Rust with Cargo (Rust 1.89 or newer). Linux desktop builds also require a C toolchain, pkg-config, Wayland/X11 development libraries, and a working Vulkan or OpenGL driver for wgpu. The CLI needs no display or graphics libraries.

```sh
# CLI only (the workspace default)
cargo build
cargo run -p d8-cli -- --help

# Preview complete commands without opening any device
cargo run -p d8-cli -- --dry-run gain 2 -12
cargo run -p d8-cli -- --dry-run --json gain all 20
cargo run -p d8-cli -- --dry-run input 2 inst
cargo run -p d8-cli -- --dry-run phantom 1 on
cargo run -p d8-cli -- --dry-run mixer monitor1 32 -20 15

# List devices using sysfs only
cargo run -p d8-cli -- devices

# GUI preview; never accesses hardware
cargo run -p d8-gui -- --dry-run

# Normal GUI: starts disconnected and sends nothing until explicitly requested
cargo run -p d8-gui
```

Once USB permissions are set as described in the original README, these commands change the actual hardware immediately:

```sh
cargo run -p d8-cli -- gain 1 0
cargo run -p d8-cli -- input 2 line
cargo run -p d8-cli -- --device /dev/hidraw0 gain 2 20
cargo run -p d8-cli -- mixer monitor1 32 -20 15
```

`--dry-run`, `--device` and `--json` can go before or after the CLI subcommand. JSON runtime errors are written to stderr and exit nonzero; partial batch failures include the completed commands. Clap argument-parsing errors use its standard text format. Explicit device paths are checked against the Discrete 8 USB identity before opening.

The existing `d8ctl.py` remains available and unchanged.

## Device state and current limits

This version controls preamp gain/input type/48V, the Monitor 1 internal mixer, and shared mixer input-source selection. [Technical.md](Technical.md) is the command reference, with capture evidence and remaining unknowns.

- Gain is limited to whole numbers from -12 to +65 dB. Captures cover five values on channels 1, 2 and 8; other values and channels use the same inferred encoding.
- Mic and line selection are exposed on all eight inputs. Instrument mode is limited to channels 1 and 2 in this version; unlike the Python script, the Rust engine rejects unverified instrument commands on other channels.
- Each preamp has an immediate `48V` on/off button, populated from device readback. CLI: `d8ctl phantom 1 on`, `d8ctl phantom 8 off`, or explicitly `all` (alias `48v`). Each action sends only the Boolean setting; it never changes gain/input selection. CH1/8 write and flag readback are capture-verified; other channels follow the shared addressing layout.
- Live connection reads actual preamp, Monitor 1 and shared routing state before enabling controls. It sends six read-only queries and waits for matching replies plus a preamp report, with a five-second overall deadline. Missing/invalid snapshots stop the session instead of applying defaults or a historical layout.
- Preamp gain, input icons and 48V buttons follow periodic device reports. Pending/recent edits retain their draft until a matching value is seen, or the one-second reconciliation interval expires; older reports cannot undo queued edits. The known `0x10` phantom-power flag is decoded separately, so Mic remains selected with 48V on; CLI JSON exposes `phantom_power`. Other unknown input bytes display a `?` with the raw value in a tooltip. Unknown gain disables that gain control. Instrument writes remain limited to inputs 1/2.
- Monitor 1 has 32 narrow strips with source selection, M/S, volume −90…0 dB and pan −30…+30 in unit steps. Each edit writes all four strip values, preserving the companions populated from readback. Populating/rendering controls sends no settings.
- Sources are global to all mixes and allow duplicates. There is no Routing Live switch. Connected choices send only affected complete table(s), retaining every unrelated raw entry. The device snapshot supersedes any saved layout. Reading and successful routing writes atomically update `routing.d8routes`, or `--routing PATH`; a cache-save failure blocks source edits and reports the error.
- Refresh rereads preamps, Monitor 1 and routing while controls are temporarily disabled. Mixer/routing changes from external writers are not followed continuously; use Refresh and one active writer. Startup and Refresh never write settings.
- Preview uses a synthetic engine transport, with no hardware discovery/access or capture files. It reads the same six queries, simulates edits and supports Refresh. A saved routing layout can seed the preview; simulated changes are never saved to the live profile. An explicitly invalid preview layout is reported.
- CLI readback: `d8ctl status --json`, optionally `--routing PATH` to save observed routing for later source commands. `d8ctl --dry-run status --json` prints only the six encoded queries and returns no invented device snapshot. Live `status` sends no setting writes.
- CLI source control still preserves a complete saved layout: `d8ctl source 32 computer-play:24 --routing routing.d8routes`. Mixer control takes complete state: `d8ctl mixer monitor1 SLOT VOLUME_DB PAN [--mute] [--solo]`; omitted flags mean false.
- Rapid edits coalesce per setting or complete mixer strip. Sequential setting writes are spaced at least 20 ms apart. Disconnect/failure cancels pending writes; reconnect rereads state and never replays drafts. HID reads/writes run on the worker thread. EOF/I/O errors stop the session; automatic reconnect is not implemented.
- Log retains every outgoing query/setting attempt with full 320-byte payload, timestamps, target and Written/Preview/Failed outcome across reconnects. Written means OS acceptance; decoded state is observed separately. Incoming periodic reports and external programs' traffic are outside this outgoing log.
- Other mixes, master controls, FX control, clock/sample rate and meters remain unimplemented. Technical.md defines the decoded protocol independently of current GUI coverage.

The GUI follows the Omarchy accent color by re-reading the current theme every two seconds, with yellow as a fallback. It does not write desktop settings. Translation and app-launcher packaging can be added when the initial controls are settled.

## GUI resource measurements

Measure a comparable idle preview after changes and record the result here. CPU is process CPU time divided by elapsed wall time (100% is one fully used logical core); RSS is resident memory. Compare the same build type, mode, workload and sampling interval before drawing conclusions.

| Local time | Build and workload | Idle window | CPU | RSS | Comparison |
| --- | --- | --- | --- | --- | --- |
| 2026-12-03 07:56 Africa/Tunis | Existing debug binary, GUI `--dry-run` preview; sampled after 3 seconds | 5 seconds | 0.60% of one core | 256.22 MiB | Initial baseline; no previous comparable measurement recorded. |
| 2026-12-03 07:57 Africa/Tunis | Same debug binary and idle preview | 5 seconds | 0.20% of one core | 256.62 MiB | CPU −0.40 percentage points; RSS +0.40 MiB. Small short-sample variation, with no app code change. |
| 2026-12-03 07:59 Africa/Tunis | Same debug binary and idle preview | 5 seconds | 0.40% of one core | 257.02 MiB | CPU +0.20 percentage points; RSS +0.40 MiB compared with the previous sample. Small short-sample variation. |
| 2026-12-03 08:03 Africa/Tunis | Existing debug binary rebuilt at 08:01, idle `--dry-run` preview; sampled after 3 seconds | 5 seconds | 0.80% of one core | 257.80 MiB | Previous sample: 0.40% and 257.02 MiB. The binary changed, so this is not a like-for-like comparison and the difference cannot be attributed to the documentation. |

## Verification

```sh
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
```

The existing write-encoder tests read twenty capture fixtures and compare 129 messages byte for byte: 31 preamp/input, 4 phantom-power, 37 mixer (including mute/solo) and 57 source-routing writes. Additional tests cover value validation, complete mixer-state preservation, queue coalescing/cancellation, no setting writes on render/connect, complete startup/readback, unknown-field handling, missing replies/timeouts and simulated refresh, exact transport observation and full log export, internal routing paths, duplicate sources, layout preservation/persistence, transport errors, and CLI preview behavior. The readback decoder is also checked against the labelled startup capture. Capture-free synthetic vectors and fake transports cover the same core paths without recordings. Tests do not communicate with hardware.

| Shortcut | Action |
| --- | --- |
| Q | Close the app when not editing a value |
| ? / F1 | Toggle shortcut help |
| Tab / Shift+Tab | Move keyboard focus |
| Arrow keys | Adjust a focused slider |
| Enter / Space | Activate a focused button |


---

## Original README: historical capture and setup notes

The following is preserved from the original README. It is a historical snapshot: for current implementation details use the sections above, and for current protocol evidence use [Technical.md](Technical.md).

# Antelope Audio Discrete 8 Synergy Core: USB control protocol notes

The new Rust engine, command-line controller and egui/wgpu app are documented in
[DEVELOPMENT.md](DEVELOPMENT.md). The original protocol notes follow below.

[Technical.md](Technical.md) is the current command reference, including the later
Monitor 1 volume/pan/mute/solo and shared mixer input-source routing analysis and capture evidence.

Reverse engineered from USB captures of the Windows control panel, so the unit can be
controlled from Linux without the vendor app. The name "Discrete" fits: the preamp gain moves
in whole 1 dB steps, and the protocol stores it as a whole number.

Status: **gain and input type decoded and verified against captures**. Writing the gain command
to the real device from Linux was confirmed working on preamp 1. Monitor 1 mixer volume/pan/mute/solo
and shared source routing have since been decoded from captures; see Technical.md for the
observed bytes, inferred routing paths and remaining limits. Other command families remain unknown.

`d8ctl.py` implements the preamp gain and input-type commands below. The Rust engine,
CLI and GUI also implement per-preamp 48V switching, the mixer and shared source-routing commands.

## Device

| | |
|---|---|
| USB ID | `23e5:a2b4` (Antelope Audio Discrete8 SC) |
| Connection | USB (the unit also exists in a Thunderbolt version, which this does not cover) |

USB interfaces, from `lsusb -v`:

| Interface | Class | Endpoints | Purpose |
|---|---|---|---|
| 0 | Audio (control) | none | clock |
| 1 | Audio (streaming) | `0x05` OUT, isochronous | playback |
| 2 | Audio (streaming) | `0x84` IN, isochronous | recording |
| 3 | HID | `0x01` OUT and `0x82` IN, interrupt, 320 bytes each | **control channel** |

The audio interfaces are handled by the normal kernel driver (`snd-usb-audio`) and are not
touched here. All control traffic goes through interface 3, which the kernel exposes as
`/dev/hidraw*`. That means no kernel driver has to be detached and audio keeps working.

### HID report descriptor

```
06 a0 ff  09 01  a1 01  09 02  a1 00  06 a1 ff  09 03 ...
```

In plain terms: a vendor-defined usage page, with one **320-byte input report** and one
**320-byte output report**, values declared as signed 8-bit (-128 to 127). There is **no report
ID**, so on hidraw you write exactly the 320 bytes. The first byte is data, not an ID.

## Control protocol (host to device)

Each setting is one 320-byte write to the HID output endpoint. Nearly every byte is zero.
The fields seen so far:

| Byte | Value | Meaning |
|---|---|---|
| 0 | `0x70` | message type, "set parameter" |
| 4 | `0x13` | constant in all captured commands |
| 16 | parameter id | `0x50` = preamp gain, `0x4f` = input type, `0x51` = 48V |
| 17 | channel | zero based: channel 1 is `0x00`, channel 8 is `0x07` |
| 18 | value | see below |
| all others | `0x00` | |

### Preamp gain (parameter `0x50`)

The value is the gain in dB as a **signed 8-bit integer** (two's complement), range -12 to +65.

| Gain | Byte 18 |
|---|---|
| -12 dB | `0xf4` |
| 0 dB | `0x00` |
| +20 dB | `0x14` |
| +40 dB | `0x28` |
| +65 dB | `0x41` |

### Input type (parameter `0x4f`)

| Input | Byte 18 |
|---|---|
| mic | `0x00` |
| line | `0x01` |
| instrument | `0x02` |

### 48V phantom power (parameter `0x51`)

Byte 18 is `01` for on and `00` for off; byte 17 selects preamp 1…8 as zero-based 0…7. CH1 and CH8 are verified against application writes and periodic `0x73` state changes. The GUI has a `48V` button per preamp; CLI: `d8ctl phantom 1 on` / `d8ctl phantom 8 off`. See [Technical.md, section 13](Technical.md#13-per-preamp-48v-switching) for exact bytes and evidence.

### Example: set preamp 2 to +20 dB

320 bytes, all zero except:

```
[0]=0x70  [4]=0x13  [16]=0x50  [17]=0x01  [18]=0x14
```

### What was verified

| Setting | Channels captured | Values captured |
|---|---|---|
| gain | 1, 2, 8 | -12, 0, 20, 40, 65 |
| input type | 1, 2, 3, 8 | mic, line (all four channels); instrument on channels 1 and 2 only |

Channels not listed follow the same pattern but were never captured. Instrument input was only
tested on channels 1 and 2. Sending it to other channels may be ignored or may not exist on the
hardware.

Two things worth knowing about the data:
- The channel number is the **only** difference between channels. Byte 16 and byte 18 use the
  same encoding on every channel that was captured.
- Both preamp capture files end with `0x41` (+65), which fits the control panel's maximum.

## Status reports and readback (device to host)

Later analysis identified preamp state in periodic `0x73` reports: signed gain at offset `32 + channel`, and an input-mode byte at `40 + channel` (one-based channels). The recorded input enum is mic=0, line=1, instrument=2 after clearing the known `0x10` phantom-power flag; other unknown bits remain preserved. Physical CH1 changes independently confirm gain, mode and 48V readback with no outgoing control reports. Gain/input sweeps validate 31 changes against all 22,113 settled reports. Some unlabelled channels still rely on the inferred contiguous layout.

The startup captures also identify explicit `0x74` requests and `0x75` replies: selector `0x04`, argument 0 returns Monitor 1's 32 strip states, while selector `0x03` reads routing banks. The labelled second startup confirms the mixer volume/pan/mute/solo fields. `0x83` remains largely undecoded, and a generic write acknowledgement or subscription/renewal mechanism has not been identified.

See [Technical.md, section 10](Technical.md#10-startup-queries-and-settings-readback) for byte layouts, evidence and limitations. The GUI now reads initial state on connection, follows periodic preamp updates and provides Refresh for mixer/routing. The CLI exposes the same initial read as `d8ctl status [--json] [--routing PATH]`.

## Not yet explored

Everything else the control panel does, including:
- pad, phase invert, low cut
- monitor and headphone output levels, routing, and mixer functions beyond Monitor 1 strip volume/pan/mute/solo
- the Synergy Core effects and DSP
- sample rate and clock source
- whether the device needs any initialization before it accepts commands (it did not for gain
  and input type: the first write worked with no handshake)
- how settings behave when set from two places at once (the vendor app and this tool)

## How the captures were made

1. The Discrete 8 is passed through to a Windows VM in VirtualBox (USB 3.0 controller, which
   needs the Extension Pack, plus a USB filter for the device). The Antelope control panel was
   installed in the VM.
2. In the VM, an administrator command prompt ran:
   ```
   cd "C:\Program Files\USBPcap"
   USBPcapCMD.exe
   ```
     The resulting file opens in Wireshark.
3. One control was changed at a time, with about 5 seconds between changes, and the order was
   written down. Captures were 2 to 3 MB for about 20 seconds.
4. Stop the capture with Ctrl+C. If USBPcapCMD keeps running, kill it with
   `taskkill /IM USBPcapCMD.exe /F`. The file is already written to disk.

Quirk: the capture files are classic pcap format even when named `.pcapng`. Standard tools
handle both.

### Analysis

[`usb-rea`](https://github.com/emirmrkaljevic/usb-rea) was used for the first analysis:
```
usb-rea report capture.pcapng --labels "gain -12; gain 0; gain 20; gain 40; gain 65"
```
It correctly found the 320-byte command on endpoint 0x01 and the changing byte at offset 18.
It lists gain as a lookup table of the captured values only, because it does not try the signed
byte reading. The later captures (other channels, input types) were compared directly in Python.

The most useful trick: the commands show up in the capture as exactly one 320-byte write on
endpoint `0x01` per action, so counting those and lining them up with the actions written down is
usually enough to separate commands from the constant stream of audio and status traffic.

## Using it from Linux

1. Release the device from the VM (shut it down or untick the device in Devices > USB).
2. Give your user access to the hidraw node. With a udev rule in
   `/etc/udev/rules.d/70-antelope-discrete8.rules`:
   ```
   KERNEL=="hidraw*", ATTRS{idVendor}=="23e5", ATTRS{idProduct}=="a2b4", TAG+="uaccess"
   ```
   then `sudo udevadm control --reload-rules`, and `sudo udevadm trigger --action=change
   /dev/hidraw0` (or replug the device).
3. Run `d8ctl.py`, for example `./d8ctl.py gain 1 0` or `./d8ctl.py input 2 line`. Add `-n` first
   to print the bytes without sending.

The hidraw number can change between replugs. `d8ctl.py` finds the right one by USB ID, and
udev also provides a stable path under `/dev/input/by-id/`.

## Safety

Gain changes act immediately on the live preamp. Turn monitors and headphones down before raising
gain, and be careful above about +40 dB. These notes come from observation of one unit. Treat
any parameter not listed in the verified table above as untested.

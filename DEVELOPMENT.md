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

# Normal GUI: connects automatically and reads current state without changing settings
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

This version controls preamp gain/input type/48V, all four internal mixers, shared mixer input-source selection, and four main-output levels/Mute/Dim. [Technical.md](Technical.md) is the command reference, with capture evidence and remaining unknowns.

- Gain is limited to whole numbers from -12 to +65 dB. Captures cover five values on channels 1, 2 and 8; other values and channels use the same inferred encoding.
- Mic and line selection are exposed on all eight inputs. Instrument mode is limited to channels 1 and 2 in this version; unlike the Python script, the Rust engine rejects unverified instrument commands on other channels.
- Each preamp has an immediate `48V` on/off button, populated from device readback. CLI: `d8ctl phantom 1 on`, `d8ctl phantom 8 off`, or explicitly `all` (alias `48v`). Each action sends only the Boolean setting; it never changes gain/input selection. CH1/8 write and flag readback are capture-verified; other channels follow the shared addressing layout.
- Live connection reads actual preamp, all four mixes and shared routing state before enabling controls. It sends nine read-only queries and waits for matching replies plus a preamp report, with a five-second overall deadline. Missing/invalid snapshots stop the session instead of applying defaults or a historical layout.
- Preamp gain, input icons and 48V buttons follow periodic device reports. Pending/recent edits retain their draft until a matching value is seen, or the one-second reconciliation interval expires; older reports cannot undo queued edits. Known `0x10` phantom-power and `0x40` polarity flags are decoded separately, so Mic remains selected with 48V on; CLI JSON exposes `phantom_power`. Other unknown input bytes display a `?` with the raw value in a tooltip. Unknown gain disables that gain control. Instrument writes remain limited to inputs 1/2.
- Monitor 1, Monitor 2, Headphones 1 and Headphones 2 each have 32 narrow strips with source selection, M/S, volume −90…0 dB and pan −30…+30 in unit steps. Each edit writes all four strip values, preserving the companions populated from readback. Populating/rendering controls sends no settings.
- Sources are global to all mixes and allow duplicates. There is no Routing Live switch. Connected choices send only affected complete table(s), retaining every unrelated raw entry. The device snapshot supersedes any saved layout. Reading and successful routing writes atomically update `routing.d8routes`, or `--routing PATH`; a cache-save failure blocks source edits and reports the error.
- Refresh rereads preamps, all four mixes and routing while controls are temporarily disabled. Mixer/routing changes from external writers are not followed continuously; use Refresh and one active writer. Startup and Refresh never write settings.
- Preview uses a synthetic engine transport, with no hardware discovery/access or capture files. It reads the same nine queries, simulates edits and supports Refresh. A saved routing layout can seed the preview; simulated changes are never saved to the live profile. An explicitly invalid preview layout is reported.
- CLI readback: `d8ctl status --json`, optionally `--routing PATH` to save observed routing for later source commands. `d8ctl --dry-run status --json` prints only the nine encoded queries and returns no invented device snapshot. Live `status` sends no setting writes.
- CLI source control still preserves a complete saved layout: `d8ctl source 32 computer-play:24 --routing routing.d8routes`. Mixer control takes complete state: `d8ctl mixer monitor1 SLOT VOLUME_DB PAN [--mute] [--solo]`; omitted flags mean false.
- Rapid edits coalesce per setting or complete mixer strip. Sequential setting writes are spaced at least 20 ms apart. Disconnect/failure cancels pending writes; reconnect rereads state and never replays drafts. HID reads/writes run on the worker thread. EOF/I/O errors stop the session; automatic reconnect is not implemented.
- Log retains every outgoing query/setting attempt with full 320-byte payload, timestamps, target and Written/Preview/Failed outcome across reconnects. Written means OS acceptance; decoded state is observed separately. Incoming periodic reports and external programs' traffic are outside this outgoing log.
- Live Reamp switching, FX control, clock source remain unimplemented; sample-rate switching is implemented and measured input/Monitor 1 meters are live. Technical.md defines the decoded protocol independently of current GUI coverage.

All eight preamps stay visible above the tab area in a single row at 1000 logical pixels. Smaller windows scroll the preamp row horizontally. Gain uses an 86 px rotary dial: drag vertically, scroll, or use arrow keys for whole-dB steps; Shift slows dragging. Unknown gain displays a dash and remains disabled until readback establishes it. Input buttons are 30 px vector icons.

Log is the far-right tab when Debug is enabled, with Settings immediately to its left. The active tab joins the content panel; inactive tabs have raised folder-style edges. The Debug checkbox beside Connect/Disconnect reveals Todo, Changelog and Log; hiding Debug returns an active debug tab to Monitor 1. Logs continue collecting while hidden. Todo.md and changelog.md are embedded with `include_str!`, so Cargo recompiles the GUI when either changes. The executable does not need the repository files at runtime.

Settings offers OS theme (default), Midnight (blue/cyan), Copper (warm charcoal), and Paper (ivory/teal). OS follows Omarchy background, foreground and accent colors every two seconds, including theme symlink changes; without Omarchy colors it follows the OS light/dark preference. Custom themes apply to preamps, mixer strips and tabs. Theme selection is for the current app session. The GUI does not write desktop settings. Translation and app-launcher packaging can be added when the initial controls are settled.

Mixer source buttons show only a category icon and channel number. Preamp uses a three-pin XLR icon in Mic mode and a jack in Line/Instrument mode, following the referenced preamp’s draft/readback state; unknown modes show a question mark. Other source icons are a vintage microphone (EMU MIC), computer screen (COMPUTER PLAY), square wave (ADAT), cinch connector (SPDIF), and sine wave (OSCILLATOR). Mute sources are blank. Each category has a distinct color shared by its icon and number, with light/dark variants that retain their hue while the OS theme continues updating. Full source names remain in tooltips and in the unchanged category/channel menu, which also includes the icons.

Mixer strips use 60 px content width, 4 px padding and 2 px gutters, with very light alternating backgrounds and no strip borders. Source buttons remain 52×30 px; M/S buttons are 28×22 px. Fader travel is capped at 190 px to keep the strips shorter. Each fader has a 26×30 px beveled metal-style cap with grip ridges and a center mark. Dragging preserves the grabbed point on the cap; clicking the track positions it directly.

Wheel input works anywhere over the fader track, using 1 dB per scroll line with fractional accumulation for touchpads; arrow keys and the readout also remain available. Values stay within −90…0 dB. Vertical wheel input over a fader is consumed so it changes volume instead of scrolling the enclosing mixer. Disabled controls and idle rendering send no edits.

When any channel in the current mix is soloed, every nonsolo channel gets a red border around its Mute button and a faded fader/readout, including when the soloed channel is offscreen. This is inferred solo feedback and does not set mute flags or send extra mute commands. Clearing the last solo removes the borders. Explicit Mute and a selected Mute source also fade the fader/readout to 35% opacity; the controls remain usable.

The header and window title are “Discrete 8 Synergy Core”. Connect/Disconnect, Debug and Help sit on the right, with Refresh and Preview alongside them. Narrow windows place these controls on a second row.

Mute buttons use a red background and Solo buttons use yellow, with desaturated tints when off. Ctrl-click any Mute button to clear every mute in the current mix, or any Solo button to clear every solo. This includes channels outside the visible bank and sends complete states only for channels whose flag changed, preserving their volume, pan and companion flag. Changes use the existing coalesced, paced command queue.

Pan is a 52 px rotary dial above each fader, labelled C at center or L/R with the amount. Drag, wheel and arrow keys retain the integer −30…+30 range; double-click centers it. Gain and pan share the dial interaction code, including disabled-state protection.

A persistent main-output sidebar groups four 86 px dials with Dim and Mute buttons underneath. Their −96…0 dB range is separate from the internal faders. The engine uses a dedicated `Output` type with separate level/mute and Dim target mappings. Startup/Refresh still send nine read-only queries; main-output state arrives in the same periodic `73` report as preamps. `Incoming::Status` carries both arrays, and `DeviceSnapshot::outputs` uses `Output::index()` (display order). Level, Mute and Dim have separate pending keys, so queued/recent drafts survive older reports and reconcile independently. Out-of-range levels remain unknown and disable only the level dial. Readback preserves raw output bytes and the shared Dim flags.

Monitor 2 has a **preview-only Reamp interlock**, explicitly accepted for this stage. It disables the Monitor 2 level dial in synthetic preview and sends no USB command. Live Reamp switching and mode detection are still undecoded, so the live checkbox is unavailable and does not claim to report hardware mode.

Each mixer fader and main-output dial has a segmented meter placeholder: dark green/yellow/red LEDs and a separate dark clip segment. They stay off regardless of control values, with an unavailable-data tooltip; no meter levels or clip events are fabricated. The shortcuts window is centered in the app, with a striped shortcut/action table and accent-colored key badges.

## GUI resource measurements

Measure a comparable idle preview after changes and record the result here. CPU is process CPU time divided by elapsed wall time (100% is one fully used logical core); RSS is resident memory. Compare the same build type, mode, workload and sampling interval before drawing conclusions.

| Local time | Build and workload | Idle window | CPU | RSS | Comparison |
| --- | --- | --- | --- | --- | --- |
| 2026-12-03 07:56 Africa/Tunis | Existing debug binary, GUI `--dry-run` preview; sampled after 3 seconds | 5 seconds | 0.60% of one core | 256.22 MiB | Initial baseline; no previous comparable measurement recorded. |
| 2026-12-03 07:57 Africa/Tunis | Same debug binary and idle preview | 5 seconds | 0.20% of one core | 256.62 MiB | CPU −0.40 percentage points; RSS +0.40 MiB. Small short-sample variation, with no app code change. |
| 2026-12-03 07:59 Africa/Tunis | Same debug binary and idle preview | 5 seconds | 0.40% of one core | 257.02 MiB | CPU +0.20 percentage points; RSS +0.40 MiB compared with the previous sample. Small short-sample variation. |
| 2026-12-03 08:03 Africa/Tunis | Updated debug binary, idle `--dry-run` Monitor 1 with persistent preamps; isolated 1000×760 Xvfb display using Mesa software rendering | 5 seconds | 2.00% of one core | 290.70 MiB | New baseline for this virtual-display workload. Previous desktop sample was 0.40% / 257.02 MiB; differing renderer and visible mixer make direct attribution to this change unreliable. |
| 2026-12-03 08:07 Africa/Tunis | Same updated debug preview and virtual display; idle Monitor 1 after dial interaction | 5 seconds | 1.60% of one core | 290.98 MiB | CPU −0.40 percentage points; RSS +0.28 MiB versus the matching virtual-display sample. Small short-sample variation; memory is stable. |
| 2026-12-03 08:08 Africa/Tunis | Final debug binary, same preview and virtual display; idle Monitor 1 after verified 0→+10 dB dial drag | 5 seconds | 1.60% of one core | 290.86 MiB | Same CPU; RSS −0.12 MiB versus the previous matching sample. Resource use is stable. |
| 2026-12-03 08:03 Africa/Tunis | Existing debug binary rebuilt at 08:01, idle `--dry-run` preview; sampled after 3 seconds | 5 seconds | 0.80% of one core | 257.80 MiB | Previous sample: 0.40% and 257.02 MiB. The binary changed, so this is not a like-for-like comparison and the difference cannot be attributed to the documentation. |
| 2026-12-03 08:26 Africa/Tunis | Updated debug binary with compact source icons; idle `--dry-run` Monitor 1 after source/mute checks, same 1000×760 Xvfb/Mesa software display | 5 seconds | 1.60% of one core | 291.84 MiB | Same CPU; RSS +0.98 MiB versus the 08:08 matching sample (290.86 MiB). Small difference in this short sample; no material resource increase observed. |
| 2026-12-03 08:33 Africa/Tunis (run 1) | Unchanged 08:26 debug binary, fresh idle `--dry-run` Monitor 1/preamps; 1000×760 Xvfb/Mesa software OpenGL; 3-second warmup | 5 seconds | 3.00% of one core | 165.24 MiB | Earlier 08:26 virtual-display sample: 1.60% / 291.84 MiB. Current CPU +1.40 percentage points, RSS −126.60 MiB; earlier run followed interactions. No GUI code changed; the cause of this large cross-run RSS difference is unestablished. |
| 2026-12-03 08:33 Africa/Tunis (run 2) | Same unchanged debug binary, fresh idle preview, display/renderer and warmup as run 1 | 5 seconds | 2.80% of one core | 165.86 MiB | Like-for-like repeat: CPU −0.20 percentage points, RSS +0.61 MiB. The fresh-run pair is stable; it does not explain the older interaction-warmed RSS value. |
| 2026-12-03 08:40 Africa/Tunis | Updated debug binary with pan dials and styled tabs; idle `--dry-run` Monitor 1 after Ctrl-click/pan checks, Debug enabled, same 1000×760 Xvfb/Mesa software display | 5 seconds | 1.80% of one core | 292.12 MiB | CPU +0.20 percentage points and RSS +0.28 MiB versus the previous 08:26 matching sample (1.60%, 291.84 MiB). Small differences in short samples, consistent with the changed visible controls and menu state. |
| 2026-12-03 08:59 Africa/Tunis | Four-mix debug binary, fresh idle `--dry-run` Monitor 1/preamps; same 1000×760 Xvfb/Mesa software OpenGL, 3-second warmup | 5 seconds | 3.40% of one core | 170.90 MiB | Versus matching fresh 08:33 run: CPU +0.60 percentage points, RSS +5.04 MiB. Includes intervening GUI improvements as well as four-mix support; modest growth, without isolated attribution. |
| 2026-12-03 09:00 Africa/Tunis | Same four-mix debug preview, idle Monitor 1 after multi-mix fader/mute/solo/Refresh checks, Debug enabled; same virtual display | 5 seconds | 3.40% of one core | 171.32 MiB | Versus 08:40 after-interaction sample: CPU +1.60 percentage points, RSS −120.80 MiB. Interaction history differs; the large RSS difference remains unexplained. Same-run fresh→warm RSS grew only 0.42 MiB. |
| 2026-12-03 09:02 Africa/Tunis | Debug preview with compact striped strips, custom faders and solo feedback; idle Monitor 1 after wheel/solo checks, same 1000×760 Xvfb/Mesa display | 5 seconds | 1.60% of one core | 292.84 MiB | Versus 08:40: CPU −0.20 percentage points; RSS +0.72 MiB. Concurrent multi-mix additions are included, so this difference cannot be attributed to fader changes alone. |
| 2026-12-03 09:03 Africa/Tunis | Final four-mix debug rebuild, fresh idle preview; same 1000×760 Xvfb/Mesa software display and 3-second warmup | 5 seconds | 3.20% of one core | 171.16 MiB | Versus initial four-mix fresh sample: CPU −0.20 percentage points, RSS +0.26 MiB. Versus 08:33 fresh baseline: CPU +0.40 percentage points, RSS +5.30 MiB, including other intervening GUI changes. Short-sample resource use is stable. |
| 2026-12-03 09:39 Africa/Tunis | Debug `--dry-run` preview with four main-output knobs and dark meter placeholders; idle after level/Dim/Mute, Reamp-interlock and shortcuts checks; 1000×760 Xvfb/Mesa display | 5 seconds | 1.80% of one core | 293.47 MiB | Compared with 09:02 (1.60%, 292.84 MiB): CPU +0.20 percentage points, RSS +0.63 MiB. Small differences in short samples; the sidebar replaces some visible mixer strips. |
| 2026-12-03 10:15 Africa/Tunis | Existing 09:40 debug binary, fresh idle `--dry-run` Monitor 1/preamps; same 1000×760 Xvfb/Mesa software OpenGL, 3-second warmup; oscillator analysis changes no GUI source | 5 seconds | 3.40% of one core | 168.20 MiB | Versus fresh-idle 09:03 reference: CPU +0.20 percentage points, RSS −2.96 MiB; intervening GUI work changed the binary. RSS fell 173.87→168.20 MiB within the sample. The newer 09:39 interaction-warmed result (1.80%, 293.47 MiB) is not directly comparable. No runtime effect is attributable to these analysis files. |
| 2026-12-03 10:32 Africa/Tunis | Existing 10:25 debug binary; fresh idle `--dry-run` Monitor 1/preamps; 1000×760 Xvfb/Mesa software OpenGL, 3-second warmup; CH1 analysis changes no app source | 5 seconds | 3.60% of one core | 168.50 MiB | Versus 10:15 fresh sample (3.40%, 168.20 MiB): CPU +0.20 percentage points, RSS +0.30 MiB. The binary was updated independently; these small short-sample changes cannot be attributed to analysis files. |
| 2026-12-03 10:46 Africa/Tunis | Same existing 10:25 debug binary and fresh idle `--dry-run` Monitor 1/preamps; 1000×760 Xvfb/Mesa software OpenGL, 3-second warmup | 5 seconds | 3.60% of one core | 168.33 MiB | Versus 10:32: same binary/workload, CPU unchanged, RSS −0.17 MiB. Short-sample resource use is stable; channel mapping adds no runtime behavior. |

| 2026-12-03 11:30 Africa/Tunis | Existing 11:26 debug binary; fresh idle hardware-free preview, 1000×760 Xvfb/Mesa software OpenGL, 3-second warmup | 5 seconds | 3.60% of one core | 168.94 MiB | Versus 10:46: CPU unchanged; RSS +0.61 MiB. Independent app updates changed the binary; settings analysis adds no runtime behavior. |

| 2026-12-03 14:27 Africa/Tunis | Initial phase/link/rate debug build; fresh idle Monitor 1 preview, private1000×760 Xvfb/Mesa software OpenGL, 3-second warmup | 5 seconds | 3.40% of one core | 169.01 MiB | Comparable settings-analysis fresh sample:3.60%,168.94MiB; includes intervening GUI changes. |
| 2026-12-03 14:32 Africa/Tunis | Final phase/link/rate debug build; same fresh preview/display/renderer and warmup | 5 seconds | 3.60% of one core | 168.31 MiB | Versus initial preamp/rate build: CPU+0.20 percentage points, RSS−0.70MiB. Stable short-sample resource use; no isolated regression observed. |


Resource samples for the main-output analysis are retained in [analysis/outputs/gui_resources.json](analysis/outputs/gui_resources.json). These measurements use the existing app; the protocol analysis adds no GUI runtime behavior.

Four-mix samples are retained in [analysis/mixer/four_mix_gui_resources.json](analysis/mixer/four_mix_gui_resources.json). CPU values use one logical core as 100%; measurements are short idle observations, not performance guarantees.

CH1 meter analysis resource samples: [analysis/meters/gui_resources.json](analysis/meters/gui_resources.json). The existing binary ran only in hardware-free preview.

## Verification

```sh
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
```

The existing write-encoder tests read twenty-five capture fixtures and compare 197 messages byte for byte: 31 preamp/input, 4 phantom-power, 40 mixer (including mute/solo and three additional mix IDs), 57 source-routing writes 32 main-output writes and33 new phase/link/rate reports including alignment companions. Additional tests cover value validation, complete mixer-state preservation, queue coalescing/cancellation, no setting writes on render/connect, complete startup/readback, unknown-field handling, missing replies/timeouts and simulated refresh, exact transport observation and full log export, internal routing paths, duplicate sources, layout preservation/persistence, transport errors, and CLI preview behavior. The readback decoder is also checked against the labelled startup capture. Capture-free synthetic vectors and fake transports cover the same core paths without recordings. GUI regression checks also verify automatic preview connection with nine read-only queries, eight nonoverlapping preamp cards within 1000 px, hidden debug-tab fallback, theme changes that queue no commands, pan centering/disabled input, Ctrl-click clearing that includes offscreen channels while preserving companion settings, wheel-over-track input with clamped bounds, cap dragging without jumps, and solo feedback that sets no mute flags. Output tests also match all 32 captured scalar writes and all 13,524 status reports, protect independently pending drafts, and exercise simulated companion preservation. Tests do not communicate with hardware.

| Shortcut | Action |
| --- | --- |
| Q | Close the app when not editing a value |
| ? / F1 | Toggle shortcut help |
| Tab / Shift+Tab | Move keyboard focus |
| Arrow keys | Adjust a focused gain dial or slider |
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

Later analysis identified preamp state in periodic `0x73` reports: signed gain at offset `32 + channel`, and an input-mode byte at `40 + channel` (one-based channels). The recorded input enum is mic=0, line=1, instrument=2 after clearing known `0x10` phantom-power and `0x40` polarity flags; other unknown bits remain preserved. Physical CH1 changes independently confirm gain, mode and 48V readback with no outgoing control reports. Gain/input sweeps validate 31 changes against all 22,113 settled reports. Some unlabelled channels still rely on the inferred contiguous layout.

The startup captures also identify explicit `0x74` requests and `0x75` replies: selector `0x04`, argument 0 returns Monitor 1's 32 strip states, while selector `0x03` reads routing banks. The labelled second startup confirms the mixer volume/pan/mute/solo fields. `0x83` remains largely undecoded, and a generic write acknowledgement or subscription/renewal mechanism has not been identified.

See [Technical.md, section 10](Technical.md#10-startup-queries-and-settings-readback) for byte layouts, evidence and limitations. The GUI now reads initial state on connection, follows periodic preamp/output updates and reads mixes after local or peer-instance edits. Unannounced external writers and routing still require explicit Refresh; local mixer synchronization is described below. The CLI exposes the same initial read as `d8ctl status [--json] [--routing PATH]`.

## Not yet explored

Everything else the control panel does, including:
- pad, phase invert, low cut
- output Reamp mode/stereo link, routing, and mixer functions beyond Monitor 1 strip volume/pan/mute/solo (main output level/mute/Dim protocol is decoded; see below)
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


## Main-output protocol analysis (2026-12-03)

`main_volumes.pcap` establishes **level, mute and Dim writes/readback for Monitor 1/2 and Headphones 1/2**. These controls are implemented in the engine and GUI. CLI status JSON also includes their observed state; dedicated CLI output-setting subcommands remain unexposed. [Technical.md, section 14](Technical.md#14-main-monitorheadphone-output-level-mute-and-dim) contains the complete standalone byte layouts and evidence.

Writes are zero-padded 320-byte `70` reports with `13` at byte 4, opcode at 16, target ID at 17, scalar at 18. Level opcode `47` uses positive attenuation (captured −96, −60, −30, 0 dB); mute opcode `48` and Dim opcode `66` use explicit Boolean 1/0. The inferred whole-dB range −96…0 differs from the internal strips' −90…0.

| Output | Level/mute ID | Dim ID | `73` level/mute offset | `73` Dim mask at 69 |
| --- | --- | --- | --- | --- |
| Monitor 1 | `00` | `02` | 28 | `04` |
| Monitor 2 | `04` | `04` | 32 | `10` |
| Headphones 1 | `01` | `00` | 29 | `01` |
| Headphones 2 | `02` | `01` | 30 | `02` |

Use separate mappings for Dim and level/mute. The level byte follows attenuation; mute at 0 dB sets `80`. Decoding low seven bits as retained attenuation while muted at nonzero levels is inferred and needs a capture. Dim's mask changes without changing the stored volume; its attenuation depth is unknown. Simultaneous Dim masks, physical output control notifications, stereo linking and Monitor 2/Reamp mode remain unverified.

No extra query/subscription appears in this recording: output state is in the existing periodic `73` stream. All 32 writes match exact expected 320-byte reports, and all 13,524 `73` packets form the 33 expected states without preamp/unrelated output changes. The first changed state follows its write by 8.372…15.854 ms; intervening reports may still be old. A future controller should read the first observed state, preserve pending drafts, reconcile periodic readback, and log each scalar write. No general acknowledgement/echo was decoded.

The machine-readable ledger, complete REA Evidence and standalone offline validator are under `analysis/outputs/`. Run `python3 -B analysis/outputs/analyze_main_volumes.py Captures/main_volumes.pcap --output /tmp/main-volumes-check.json` to reproduce the assertions without USB access. No app source or hardware settings were changed by this investigation.


## Four internal mixes (2026-12-03)

The GUI now exposes Monitor 1, Monitor 2, Headphones 1 and Headphones 2 tabs, each with independent 32-strip volume/pan/mute/solo and scroll/widget state. All use one shared input-source routing model. Ctrl-click M/S clears flags only in the selected mix; switching tabs queues no writes.

`ch1vol_different_mixes.pcap` directly confirms strip IDs Monitor 2=`03`, Headphones 1=`01`, Headphones 2=`02`, alongside the previous Monitor 1=`00`. These differ from the main-output control IDs. The additional mixes reuse the Monitor 1 packed strip format by extrapolation: only slot-1 volume/centered-pan/no-flags is newly captured. The four structurally identical startup read blocks use selector `04`, arguments 0…3; mapping named readback to the corresponding write ID is inferred and documented in [Technical.md, section 15](Technical.md#15-four-independent-internal-mixes).

Connection and Refresh read all four mixer blocks and five routing banks: **nine queries**, then require a complete snapshot plus periodic preamp state before enabling edits. `DeviceSnapshot::mixes` is indexed by `Mix::index()` (wire-ID order), while `Mix::ALL` is display order. Pending commands include mix and slot in their key. The simulator keeps four independent blocks and returns matching reply IDs.

CLI examples: `d8ctl mixer mon2 1 -20 0`, `d8ctl mixer hp1 32 -30 15 --mute`, `d8ctl mixer hp2 1 -40 -15 --solo`. Canonical JSON names are `monitor1`, `monitor2`, `headphones1`, `headphones2`. Status JSON adds `mixes` and retains the old `monitor1` key; text status lists every mix. `--dry-run` remains hardware-free.

Validation includes all three exact captured reports, every state in the four mixer blocks from both startup captures, same-slot isolation across mix queues, companion-value preservation, missing-block readiness, synthetic refresh and tab rendering without writes. Hardware pan/mute/solo sweeps in the new mixes and independently labelled readback remain optional confidence-strengthening captures. Main-output knobs are implemented as described in section 14; live Monitor 2/Reamp switching remains pending.


## Oscillator and pan-law analysis (2026-12-03)

The three new captures decode the oscillator configuration and selectable pan-law commands; they add analysis/evidence only. The app has no new oscillator/pan-law controls and real meters remain unavailable. [Technical.md, section 16](Technical.md#16-oscillator-configuration-selectable-pan-law-and-meter-leads) is the standalone specification.

Both commands are 320 zero-padded bytes with `70` at 0, `12` at 4, opcode at 16 and **value at 17**. Pan law uses opcode `24`, with selectors 0 dB=`00`, −6=`01`, −3=`02`, −4.5=`03`. These are enum values, not dB amounts. No dedicated pan-law readback field was found in the unchanged `73` settings region 16…115.

Oscillators use opcode `0a` and one shared packed byte, read back at `73[20]`: OSC1 440 Hz flag=`01`, OSC2 440 Hz flag=`04` (clear selects 1 kHz); shared level bits `30` encode 0/−6/−12/−18 dBFS as `00/10/20/30`; mute flags are `40` and `80`. Preserve unknown bits `02/08`. A future implementation needs one merged configuration draft/queue key for both oscillators, based on observed raw state, so a change to one control preserves its companions. Only the captured two sine frequencies and four shared levels are established.

All 29 OUT reports match full expected payloads. The offline validator checks 15,339 `73` reports and independently compares 115 complete REA samples, including state transitions and candidate-meter bursts. Ledger, hashes, Evidence and the reproducible validator are under `analysis/oscillators/`.

Useful meter leads appear in `73`: offsets 200/201, 202/203 and 206/207 shift with pan law, and these plus offset 208 fall to 96 when OSC1 is muted and restore on unmute. An attenuation scale/silence floor is inferred; named channels, calibration, peak/RMS, clip flags and tap points remain unknown. Brief five-report non-floor bursts also occur while mute flags are set, with unknown cause/audio significance. These observations do not activate meter placeholders.

All oscillator frequency/level changes in these captures were made after the final mute action. For the next meter capture, explicitly unmute OSC1 at 1 kHz and sweep the supported −18/−12/−6 dBFS settings, with CH1 fader/pan/output settings fixed and a known pan law; capture displayed readings. Use a separate fader/pan sweep afterward. No −60/−40 dBFS oscillator setting is established by this dropdown capture.

The analysis-only GUI resource check is retained in [analysis/oscillators/gui_resources.json](analysis/oscillators/gui_resources.json); it uses the existing debug app with no hardware access.


## CH1 meter calibration (2026-12-03)

`ch1_meters.pcap` establishes **Monitor 1 stereo bus meter left/right at `73[204]`/`73[205]`**. Raw values track source level, the Monitor 1 CH1 fader and pan; hard-left/right pan isolates the side assignment. **`73[208]` follows OSC1's 0/−18/−12/−6 dBFS settings as 0/18/12/6 and ignores CH1 fader/pan.** That capture alone left source-versus-channel association unresolved. The subsequent routing study below now establishes the logical channel array at offsets208…239.

Observed levels use approximately negative dBFS as positive integer attenuation; raw 96 denotes floor/silence. Exact peak/RMS, clipping, rounding and overrange meanings remain unknown. At center with the −10 dB fader, the stereo pair is 13/13 for oscillator 0, consistent with −3 dB center attenuation. At oscillator −6 it is 19/19; pan −30 gives 16/96, pan +30 gives 96/16, pan +10 gives 22/18, and lowering the fader to −20 gives 32/27. Preserve the observed quantization rather than generating values from controls.

The output master remains −62 dB with Dim off, supporting a bus tap before the master; a controlled master change is still needed for independent verification. Three other pairs respond to oscillator level but not Monitor 1 fader/pan; their apparent Headphones1/2/Monitor2 assignments rely on historical fader values and remain inferred. Pan steps retain mixed old/new side values for five reports (~40 ms), with independent hold/decay versus asynchronous update behavior unresolved.

The offline checks compare all ten outgoing reports, every one of 7,466 status reports, 14 meter-state segments and 50 independent REA packet samples. Full standalone rules, scale limits and the next source-assignment test are in [Technical.md, section 17](Technical.md#17-ch1-signal-calibration-and-monitor-1-stereo-meters). Reproduce with `python3 -B analysis/meters/analyze_ch1.py --output /tmp/ch1-meter-check.json`. The ledger/Evidence are in `analysis/meters/`.

This is analysis-only work: no meter GUI/engine source was changed and no hardware was accessed. The subsequent routing capture below completes the proposed assignment test and establishes the logical input array. Other stereo pair names, clip behavior and implementation remain on the TODO list.


## Logical input-meter mapping (2026-12-03)

`ch2_ch32_meters.pcap` confirms a contiguous logical input-meter block in `73[208..240]` (exclusive upper bound): **channel n uses offset207+n**. Together with the CH1 calibration, directly checked channels are CH1=208, CH2=209, CH8=215 and CH32=239. The remaining channels use the supported one-byte stride inference.

OSC1 stays unmuted at −6 dBFS throughout. CH2 reads raw6 on assignment and falls to96 on unassignment. CH32 then reads6, and adding the same source to CH8 leaves both CH8 and CH32 at6. CH1's byte208 stays96 in every report while unassigned, resolving the former dedicated-OSC1/source-meter alternative. The shared input bars therefore need channel indexing, without source-specific meter-address lookup. Reuse this input-level array across mix tabs; these are not separately measured post-fader levels for every mix.

Scale remains approximately negative dBFS as positive integer codes, with raw96 a floor/silence indication and overrange/clip semantics unresolved. A five-report CH4 raw7 transient after CH2 unassignment is retained as unexplained. Exact strip-mute/FX placement, other source calibration, remaining named stereo pairs and master/Dim tap are not established by this capture.

The validator checks all seven full routing reports, all 3,943 status reports, six input-state segments and 23 independent REA packet samples. Evidence, hashes and the complete reproduction command are in [Technical.md, section 18](Technical.md#18-shared-32-channel-input-meter-block) and `analysis/meters/`. Run `python3 -B analysis/meters/analyze_channel_mapping.py --output /tmp/channel-meter-map-check.json` without USB access.

This investigation updates analysis and documentation only. The mapping is ready for a separate engine/GUI meter implementation; preview data must remain clearly synthetic or unavailable, and an all-zero preview report must not accidentally show full-scale meters. The remaining meter TODOs are preserved.

The channel-mapping resource check is saved in [analysis/meters/channel_mapping_gui_resources.json](analysis/meters/channel_mapping_gui_resources.json).


## Live meter delivery and display (2026-12-03)

`d8-engine::MeterSnapshot` now travels with validated `73` state and completed connection/Refresh snapshots. It contains all32 logical input meters and the independently isolated Monitor1 stereo bus. `MeterLevel` retains raw bytes, returns approximate dBFS only for0…95, distinguishes floor96, and leaves larger codes unknown. No new metering requests or writes are added. [Technical.md, section19](Technical.md#19-live-meter-implementation-2026-12-03) records runtime policy and evidence boundaries.

The worker publishes to a single latest-reading mailbox instead of accumulating meter events. Meter repaint requests are spaced33ms, with independent control repainting retained. Live synchronization waits for a new periodic report instead of re-dating an older collected snapshot. GUI timestamps expire after500ms; disconnected/synchronizing sessions do not display old levels. All mix tabs use the same actual input bytes, independently of their separate fader/pan/mute/solo settings. Monitor1 renders measured bus L/R beside its output dial. Other output pairs are labelled unavailable until their names are independently isolated; master/Dim tap and clip/overrange/ballistics remain TODOs.

The segment thresholds (−72…0dBFS) are display choices, not decoded ballistics. Raw0 can illuminate the top level segment but never the separate clip indicator. Default preview explicitly serializes silence/floor96, including unused candidate meter bytes; it never accidentally emits full-scale input meters from zero-filled reports. Preview contains no generated meter animation or hardware access.

Verification checks all11,409 new captured `73` reports against independent plateau/count expectations, including dual-source routing and40ms mixed-side transitions. A transport-injected worker test proves meter bursts publish the latest readings without new USB requests or per-report repainting. GUI tests render measured levels on every mix tab, preserve read-only rendering and expire stalled data without inventing a disconnect. No matching Antelope HID node is connected on this host, so actual hardware playback/meter comparison remains untested.


### GUI resource check · 2026-12-03 11:26 Africa/Tunis

Final debug `d8control --dry-run`, idle Monitor 1 with persistent preamps and four output controls, private 1000×760 Xvfb/Mesa display through egui/wgpu; 3-second warmup followed by a 5.000-second `/proc` sample: **1.60% of one CPU core, 293.80 MiB RSS**. The interface is disconnected; this measures idle preview with dark meters, not an active hardware meter stream.

A fresh pre-change baseline using the same binary workload/display/harness measured **1.80%, 293.39 MiB**. The final change is−0.20 percentage points CPU and+0.41 MiB RSS, consistent with short-sample variation; no material idle regression was observed. This also remains close to the earlier09:39 GUI sample (1.80%,293.47MiB). The analysis chat's later3.60%/168.33MiB sample used a different renderer/run setup and is not a direct comparison. Raw measurements are retained in [analysis/meters/live_gui_resources.json](analysis/meters/live_gui_resources.json).


## Settings capture analysis (2026-12-03)

`settings.pcap` and its screenshot identify Monitor Out Trim, physical display brightness and Line Out volume/mute. This is analysis-only work; no app source or hardware setting was changed. Full standalone recipes and confidence limits are in [Technical.md, section 20](Technical.md#20-monitor-trim-display-brightness-and-line-out-settings).

Monitor trim 14…20 dBu uses a 320-byte report with `0=70,4=54,16..20=cb 42 00 01 code`, where `code=20-trim`. All remaining bytes are zero in these captures; the larger block's other fields remain unknown. Incoming `73[25]` follows `4*code+1`; reading bits 2…4 as the enum is inferred beyond the seven captured values, with other raw bits preserved.

Brightness uses `0=70,4=12,16=0e,17=value`, with direct readback at `73[26]`. The notes specify integer 0…100 steps; captured points are 0/20/40/70/100.

Line Out fills output ID 03: level opcode 47, mute opcode 48, target 03, scalar at 18, common70/13 framing. Attenuation96/50/20/0 maps to−96/−50/−20/0 dB. Readback is `73[31]`, with mute bit 80 observed at 0 dB. Nonzero-level mute retention, its physical output scope and a Dim command remain unverified. This is distinct from Monitor2 internal mix ID 03.

Talkback, latency, ASIO and animation controls visible in the screenshot were not exercised. The image's−29 dB Line Out readout is a layout reference, not the labelled final capture state. The offline validator in `analysis/settings/` checks all 18 reports,10,678 statuses and 56 independent Evidence samples without USB access. Remaining TODOs stay open.

Settings-analysis resource measurements: [analysis/settings/gui_resources.json](analysis/settings/gui_resources.json).


## Automatic mixer synchronization · 2026-12-03 14:07 Africa/Tunis

This initial continuous polling implementation is superseded by the edit-notice design below.

Mixer strips now follow changes from other instances through the existing selector04 query/reply decoder. A nonblocking background loop reads one mix every50ms (all four approximately every200ms), with one outstanding query and a one-second reply deadline. User writes take priority and share20ms spacing with reads. Background state resets on Refresh/disconnect/reconnect; source routing remains explicitly refreshed.

`Event::Mixer` carries the actual32-strip block and the query start time. `MixerPanel` protects the whole strip during queued/in-flight edits, fader/pan dragging and numeric editing, rejects queries predating the latest local edit/send, and reconciles fresh unmatched readback after one second. Hidden channels/tabs receive updates. Incoming readback cannot enqueue settings or call the full-snapshot path that clears other drafts. See [Technical.md, section21](Technical.md#21-edit-triggered-mixer-readback-between-instances).

Background queries use a separate bounded log: latest exact320-byte attempt plus total count for each mix. User/startup/Refresh history and copy/export remain separate. Unchanged replies do not force GUI repainting, while deferred local edits schedule short reconciliation checks. Preview queries do not create fake live meter activity.

A shared-device regression runs two independent workers, writes all four mixer fields on CH1/CH32 in every mix through one session, and observes them on the other without Refresh. It verifies that the follower never writes settings, spacing remains at least20ms per handle and routing is not polled. Tests also cover stale queries, edit guards, timeout/correlation/reset and constant-size background logs. Native hardware verification was attempted with two offscreen instances and only read queries, but the USB session timed out (OS error110) before synchronization. No levels/mutes were changed; live cross-instance change testing remains outstanding.


### Mixer synchronization resource check · 2026-12-03 14:10 Africa/Tunis

Final debug `d8control --dry-run`, idle Monitor1 while all four mixes are polled, isolated1000×760 Xvfb/Mesa with egui/wgpu:3-second warmup and5.000-second sample give **1.60% of one CPU core,294.13MiB RSS**. Fresh previous-build sample under the same harness/workload was **1.60%,293.78MiB**: unchanged CPU and+0.35MiB RSS, with no material idle regression. The earlier recorded meter build was1.60%/293.80MiB, also comparable.

Two offscreen hardware connection attempts were also measured after4seconds over5.000seconds:34.20%/287.10MiB and34.00%/287.26MiB. Both were part of a failed-connect/USB-timeout workload, not a steady live-meter baseline; these numbers are not directly comparable with idle preview. Read queries were the only outgoing operations. Raw samples and workload labels are in [analysis/mixer_sync/gui_resources.json](analysis/mixer_sync/gui_resources.json).


## Matrix and compact control refinements · 2026-12-03 14:23 Africa/Tunis

The Matrix tab shares the four `MixerPanel` models with the strip tabs. It presents32 shared input-source selectors across the top and four rows in display order: Monitor1, Monitor2, Headphones1, Headphones2. Vertical input lines and horizontal bus lines meet behind52×32px level boxes. Mix labels and compact stereo meters remain fixed on the left while the64px input columns scroll horizontally. Range buttons jump immediately to inputs1–8,9–16,17–24 or25–32, keeping the view usable at1000px. The right-hand output controls remain visible.

Wheel input changes the selected intersection in1dB steps using the same bounded/fractional wheel handling as faders. Primary click toggles mute; secondary click toggles solo. Each command carries the preserved pan and companion flags. Muted/solo boxes use red/yellow tint and M/S markers; indirect solo muting has a red outline. Rendering, scrolling and switching tabs produce no setting writes. Edits use the existing coalesced queue, readback protection and background synchronization. Shared source selection updates the same routing model as the strips.

Both meter views use one output-meter mapping helper and the same per-frame fresh snapshot. Monitor1 shows the known bus L/R; unmapped output pairs stay unavailable in both views. This UI introduces no new USB field or command. Pan's text is raised2px, guitar selectors are omitted on preamps3–8, and enabled48V uses red text on white.

Regression checks cover wheel/click/right-click preservation of pan/flags, disabled input, shared mixer state, no default writes and input32 navigation. Existing view-switch and fader-wheel tests also pass. Native1000×760 hardware-free preview confirms a matrix edit to−89dB with mute+solo appears in the strip view, and verifies the last input group, hidden guitar controls, pan positioning and48V styling.


### Matrix resource check · 2026-12-03 14:25 Africa/Tunis

Debug hardware-free preview on an isolated1000×760 Xvfb/Mesa display through egui/wgpu. Fresh idle Monitor1,3-second warmup then5.000-second sample: **1.60% of one CPU core,293.76MiB RSS**. Previous recorded same-workload sample was **1.60%,294.13MiB**: CPU unchanged and RSS−0.37MiB, consistent with short-sample variation.

The new Matrix view, idle after native wheel/mute/solo edits, strip-view comparison, last-input navigation and a preview48V toggle, measured **1.40%,293.76MiB RSS** over5.000seconds. Treat this as the Matrix workload baseline, not evidence of a performance improvement over a different view. Both runs contain synthetic floor meters; active connected-hardware metering was not measured. Raw observations are in [analysis/matrix/gui_resources.json](analysis/matrix/gui_resources.json).


## Sample rate, phase and preamp pairs (2026-12-03)

Settings now includes the seven captured sample rates (32/44.1/48/88.2/96/176.4/192 kHz), populated from periodic `73[18]`; edits send03/code reports, and pending drafts reconcile independently. CLI: `d8ctl sample-rate 48000`, including dry-run/JSON. Snapshot/status include sample rate; unknown codes remain unknown.

Each preamp has **Ø** beside 48V, controlling independent polarity inversion (`52`, zero-based channel, Boolean). Readback is bit 40 in the existing input byte; clear only 40/10 to decode mode and preserve unknown bits. CLI: `d8ctl phase 8 on` / `off` / channel`all`.

An **∞** button sits between each odd/even pair. Engine `PreampPair`, `Command::preamp_link` and `link_plan` remain GUI-independent. Enabling emits the captured `a2 00 pair enabled` report, then copies differing right input/gain from the left; subsequent GUI gain/input edits mirror in either direction. Phase and 48V do not mirror. Plans validate known left state before any writes. Unlink stops GUI mirroring; right-click explicitly unlinks an initially unknown pair.

No link readback field was found: live initial pair status remains unknown, selected∞ records session intent, reconnect forgets it and Refresh preserves intent. External link changes and hardware-knob follow remain unverified. The simulator models explicit alignment commands without inventing hardware follow. Full recipes, evidence and limitations are in [Technical.md, section 22](Technical.md#22-preamp-polarity-pair-linking-and-sample-rate).

Capture tests compare 33 exact phase/link/rate payloads including companion writes and phase-plus-48V. GUI/synthetic tests cover draft reconciliation, pair isolation, malformed rates, preserved modes/flags and compact pair layout. No hardware commands were sent during development/testing.

Preamp/rate resource samples: [analysis/preamp_controls/gui_resources.json](analysis/preamp_controls/gui_resources.json). Preview also verified linked Line selection, independent phase/48V, and a96kHz selection surviving Refresh.


## USB connection recovery and edit-driven sync · 2026-12-03 15:21 Africa/Tunis

The failure was reproduced below the GUI: passive reads returned250`73` and250`83` reports in2seconds, but a single valid read-query write timed out with OS errno110 after5.286seconds. The pre-polling build from`59d17b4` also failed before completing any query. The device was authorized/active, writable and not autosuspended; no controller processes held the node. These observations locate the current fault in the HID output path; they do not prove its original trigger or rule out earlier polling as a contributor.

After the user reported reconnection, the old and current nine-query reads succeeded (0.270s and0.268s respectively). The later power-cycle clarification below means this is not proof of USB-only recovery. Two native instances then connected and accepted read-only local edit notices; a subsequent CLI status read still passed (0.271s). Neither control levels nor routing/sample-rate settings were changed during these checks.

Replace continuous20queries/second per idle instance with local Unix datagram notices keyed by the device session. After a successful mixer write, peers and the writer read only that mix after80ms coalescing, plus a bounded settling read1.1seconds after the last edit. Initial/settled idle instances issue no recurring USB queries. Messages cannot carry settings or device-state claims; the receiving app obtains the actual state through the existing decoder. Runtime sockets are private to the user, cleaned on exit, and unavailable IPC produces a warning rather than a connection failure. Independent previews remain independent.

A background read failure now pauses only mixer synchronization, preserving periodic preamp/output/meter readback and readiness for other controls. Refresh retries synchronization. UI warning handling clears readback repaint waits; expired waits stop scheduling frames. User-write/transport-read failures retain the existing disconnect behavior. Startup query failures now name the query and state that no setting commands were sent.

The suite covers zero idle traffic before/after edits, notice coalescing/settling and all four mix fields on CH1/CH32 across two independent workers; the follower sends no settings. It also covers malformed/other-device notices, socket cleanup, first-write errno110 diagnostics and a missing optional mixer reply that leaves other controls usable. Run socket tests in a normal host environment; the restricted sandbox denies Unix socket creation. [Technical.md, section21](Technical.md#21-edit-triggered-mixer-readback-between-instances) is the current implementation contract. The continuous-polling notes/resource rows above are historical.


### Timeout observations and defensive transaction serialization

The first edit-notice-only change was insufficient: another two-instance read burst reproduced a missing Monitor1 reply in one instance and OS errno110 in the other. Both still received periodic status, but the subsequent standalone CLI failed its first write again. Preserve this failure in the diagnosis ledger; do not treat green status indicators as proof that control writes work.

Add a process-shared exclusive advisory lock on the validated HID node. A query owns the channel until its matching75 reply and20ms quiet interval; a setting owns its one OS write plus20ms. GUI `try_send_observed` defers a busy write without logging/sending it and continues receiving reports. Standard CLI/startup sends wait up to5seconds for the reservation. Old queued75 replies are drained before a reserved write, with up to64 non-reply reports buffered. An unanswered query's transport lease expires after2seconds, preventing a permanently held lock. File close releases the reservation; there is no automatic setting retry or USB reset. Old controllers that do not honor the lock must be closed.

A real HID-node metadata-only probe confirmed exclusion between independent descriptors without sending USB reports. Deterministic file-lock tests cover matching/mismatching replies, quiet periods, settings and lease expiry. Engine tests prove a deferred write neither writes nor logs an attempted report. This adds missing cross-process coordination. It does not establish the original device-lockup cause or prove that serialization repairs it.


### Serialized-control preview resource check · 2026-12-03 15:46 Africa/Tunis

Debug hardware-free idle Monitor1, isolated1000×760 Xvfb/Mesa,3-second warmup then5.000-second sample: **1.60% of one CPU core,294.07MiB RSS**. The previous comparable preview was1.60%/293.76MiB: CPU unchanged and RSS+0.30MiB, within short-sample variation. Earlier two-window live/software-rendered measurements are explicitly marked as failed/paused readback workloads, not a working-connection baseline. [analysis/connection_recovery/diagnosis.json](analysis/connection_recovery/diagnosis.json) preserves the failure/recovery/reproduction sequence; [gui_resources.json](analysis/connection_recovery/gui_resources.json) preserves workload-labelled samples. The final locked hardware scenario was not rerun; the user reported power-cycle recovery and requested ending diagnosis.


### Power-cycle clarification · 2026-12-03 16:00 Africa/Tunis

The user reports that disconnecting **power** for a few seconds restored operation, and that the same issue occurs on Windows. Withdraw the earlier Linux/two-instance causal inference: the original trigger remains unknown, and the observations do not establish an OS-wide Linux fault or an app-specific defect. Retain transaction serialization and edit-driven readback as defensive implementation changes, with the existing automated checks. Do not present them as a confirmed remedy for this cross-platform device condition. No additional hardware testing or resets were performed after the user requested ending the investigation.


## Paired controls and matrix feedback · 2026-12-03 16:18 Africa/Tunis

Odd/even preamps now touch at a straight shared edge, with rounded outer corners and a26×26px link badge painted above their seam between the gain dials. The badge consumes no layout width. Gaps remain between the four pairs, and the existing layout regression verifies every pair touches and all eight preamps fit1000px. Link behavior, right-click unlink and independent48V/phase handling are unchanged. Dim uses orange text/borders with a stronger orange active fill; phase uses purple with a strong active fill. Enabled48V uses softer gray-white with dark red lettering instead of pure white, adapting to the light/dark palette.

Each matrix input column now has a38px measured input meter between its source selector and vertical connection line. These use the same32-channel snapshot, raw-code handling and freshness policy as the strip meters. Cells have a78%-opacity fill, opaque readable text and a3px gain indicator on the left. Its height maps the stored−90…0dB level; it is not an audio-signal meter. Mute/indirect solo muting dims/tints that gain indicator while preserving its level. Top meters remain actual input readings, independent of per-mix gain/mute/solo.

Primary vertical drag changes a cell by1dB per4px and clamps to the existing bounds; wheel edits retain fractional scrolling behavior. A completed drag does not count as a mute click. Primary click still toggles mute and secondary click toggles solo; every edit preserves pan and companion flags. Active matrix cells protect their draft across incoming readback, including when the pointer moves outside the box. Both matrix and strip views retain the same state/queue path.

Native hardware-free preview verifies touching pairs, floating/selected links, active48V/phase/Dim, visible header meters, transparent cells, gain bars and a drag from−90 to−51dB followed by independent mute/solo toggles. Regression checks cover drag direction, bounds, release without a flag toggle, input32's measured header level, and write-free navigation/rendering. No hardware connection or new USB protocol operation was used for this work.


### Paired-control and matrix resource check · 2026-12-03 16:18 Africa/Tunis

Debug synthetic preview, private1000×760 Xvfb/Mesa through egui/wgpu,5-second samples after a3-second initial warmup and the described interactions. Monitor1 after48V/phase/link/Dim checks: **1.60% of one CPU core,293.66MiB RSS**, versus the previous comparable1.60%/294.07MiB—unchanged CPU and−0.41MiB RSS.

The Matrix first input group after drag/mute/solo checks initially measured **2.80%,294.14MiB RSS**. A final run allowing two additional seconds for edit readback to settle measured **2.40%,294.12MiB RSS** over5.000seconds. This is a baseline for the new visible-meter workload. The previous Matrix last-group sample was1.40%/293.76MiB, with fewer visible columns and no header meters; additional meter/indicator painting and viewport differences make this an imperfect CPU comparison. RSS remains essentially unchanged. These are software-rendered synthetic idle checks, not an active hardware meter benchmark. Raw samples are in [analysis/ui_refinements/gui_resources.json](analysis/ui_refinements/gui_resources.json).

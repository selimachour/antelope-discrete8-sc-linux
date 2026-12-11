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
- GUI command results and errors are reported without retaining outgoing-report history. There is no Log tab, per-query report collection or copy/export UI.
- Live Reamp switching, FX control, clock source remain unimplemented; sample-rate switching is implemented and measured input/Monitor 1 meters are live. Technical.md defines the decoded protocol independently of current GUI coverage.

All eight preamps stay visible above the tab area in a single row at 1000 logical pixels. Smaller windows scroll the preamp row horizontally. Gain uses an 86 px rotary dial: drag vertically, scroll, or use arrow keys for whole-dB steps; Shift slows dragging. Unknown gain displays a dash and remains disabled until readback establishes it. Input buttons use shared Small/Medium/Large vector sizing (22/26/30px hit areas).

Settings remains on the right of the tab bar. The active tab joins the content panel; inactive tabs have raised folder-style edges. The Debug checkbox beside Connect/Disconnect reveals Todo and Changelog; hiding Debug returns an active debug tab to Monitor 1. Todo.md and changelog.md are embedded with `include_str!`, so Cargo recompiles the GUI when either changes. The executable does not need the repository files at runtime.

Settings offers OS theme (default), Midnight (blue/cyan), Copper (warm charcoal), and Paper (ivory/teal). OS follows Omarchy background, foreground and accent colors every two seconds, including theme symlink changes; without Omarchy colors it follows the OS light/dark preference. Custom themes apply to preamps, mixer strips and tabs. Theme selection is for the current app session. The GUI does not write desktop settings. Translation and app-launcher packaging can be added when the initial controls are settled.

Mixer source buttons show only a category icon and channel number. Preamp uses a three-pin XLR icon in Mic mode and a jack in Line/Instrument mode, following the referenced preamp’s draft/readback state; unknown modes show a question mark. Other source icons are a vintage microphone (EMU MIC), computer screen (COMPUTER PLAY), square wave (ADAT), cinch connector (SPDIF), and sine wave (OSCILLATOR). Mute sources are blank. Each category has a distinct color shared by its icon and number, with light/dark variants that retain their hue while the OS theme continues updating. Full source names remain in tooltips and in the unchanged category/channel menu, which also includes the icons.

Mixer strips use 60 px content width, 4 px padding and 2 px gutters, with very light alternating backgrounds and no strip borders. Source buttons remain 52×30 px; M/S buttons are 28×22 px. Fader travel is capped at 190 px to keep the strips shorter. Each fader has a 26×30 px beveled metal-style cap with grip ridges and a center mark. Dragging preserves the grabbed point on the cap; clicking the track positions it directly.

Wheel input works anywhere over the fader track, using 1 dB per scroll line with fractional accumulation for touchpads; arrow keys and the readout also remain available. Values stay within −90…0 dB. Vertical wheel input over a fader is consumed so it changes volume instead of scrolling the enclosing mixer. Disabled controls and idle rendering send no edits.

When any channel in the current mix is soloed, every nonsolo channel gets a red border around its Mute button and a faded fader/readout, including when the soloed channel is offscreen. This is inferred solo feedback and does not set mute flags or send extra mute commands. Clearing the last solo removes the borders. Explicit Mute and a selected Mute source also fade the fader/readout to 35% opacity; the controls remain usable.

The header and window title are “Discrete 8 Synergy Core”. Connect/Disconnect, Debug and Help sit on the right, with Refresh and Preview alongside them. Narrow windows place these controls on a second row.

Mute buttons use a red background and Solo buttons use yellow, with desaturated tints when off. Ctrl-click any Mute button to clear every mute in the current mix, or any Solo button to clear every solo. This includes channels outside the visible bank and sends complete states only for channels whose flag changed, preserving their volume, pan and companion flag. Changes use the existing coalesced, paced command queue.

Pan uses the shared layout-sized rotary dial (32/52/86px): unsigned magnitude in Condensed, C at center and signed values in the other layouts. Drag, wheel and arrow keys retain the integer −30…+30 range; double-click centers it. Gain and pan share the dial interaction code, including disabled-state protection.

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


| 2026-12-03 19:04 Africa/Tunis | Existing 19:03 debug binary; fresh idle `--dry-run`, 1000×760 Xvfb, Mesa software OpenGL, 3-second warmup | 5 seconds | 4.20% of one core | 172.16 MiB | The 14:32 software-OpenGL preview measured 3.60% / 168.31 MiB: +0.60 percentage points / +3.85 MiB. Intervening app changes and renderer setup may affect the comparison; the skill edit changes no app code. |

| 2026-12-03 23:21 Africa/Tunis | Existing 21:27 debug binary; fresh idle hardware-free `--dry-run` Monitor 1, 1000×760 Xvfb/Mesa software OpenGL, 3-second warmup | 5 seconds | 5.80% of one core | 172.24 MiB | Versus the previous matching software-OpenGL sample (19:04): +1.60 percentage points CPU, +0.08 MiB RSS. Intervening app changes prevent attribution to this analysis-only work; newer interaction-warmed previews use a different renderer/workload. Evidence: `analysis/fx/clearq_gui_resources.json`. |

Resource samples for the main-output analysis are retained in [analysis/outputs/gui_resources.json](analysis/outputs/gui_resources.json). These measurements use the existing app; the protocol analysis adds no GUI runtime behavior.

Four-mix samples are retained in [analysis/mixer/four_mix_gui_resources.json](analysis/mixer/four_mix_gui_resources.json). CPU values use one logical core as 100%; measurements are short idle observations, not performance guarantees.

CH1 meter analysis resource samples: [analysis/meters/gui_resources.json](analysis/meters/gui_resources.json). The existing binary ran only in hardware-free preview.

## Verification

```sh
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
```

The existing write-encoder tests read twenty-five capture fixtures and compare 197 messages byte for byte: 31 preamp/input, 4 phantom-power, 40 mixer (including mute/solo and three additional mix IDs), 57 source-routing writes 32 main-output writes and33 new phase/link/rate reports including alignment companions. Additional tests cover value validation, complete mixer-state preservation, queue coalescing/cancellation, no setting writes on render/connect, complete startup/readback, unknown-field handling, missing replies/timeouts and simulated refresh, exact engine transport observation, internal routing paths, duplicate sources, layout preservation/persistence, transport errors, and CLI preview behavior. The readback decoder is also checked against the labelled startup capture. Capture-free synthetic vectors and fake transports cover the same core paths without recordings. GUI regression checks also verify automatic preview connection with nine read-only queries, eight nonoverlapping preamp cards within 1000 px, hidden debug-tab fallback, theme changes that queue no commands, pan centering/disabled input, Ctrl-click clearing that includes offscreen channels while preserving companion settings, wheel-over-track input with clamped bounds, cap dragging without jumps, and solo feedback that sets no mute flags. Output tests also match all 32 captured scalar writes and all 13,524 status reports, protect independently pending drafts, and exercise simulated companion preservation. Tests do not communicate with hardware.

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

The original background query logging and user/startup/Refresh history/export described in this historical change were subsequently removed with the Log tab; query scheduling/readback remain. Unchanged replies do not force GUI repainting, while deferred local edits schedule short reconciliation checks. Preview queries do not create fake live meter activity.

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


## Mixer overview navigator and source scrolling · 2026-12-03 18:56 Africa/Tunis

The four mix strip views omit their range buttons and built-in scrollbars. A48px navigator spans the channel mixer width below the faders, with32 alternating striped cells, channel numbers and miniature measured input meters. Its single outlined overlay maps the actual scroll offset and viewport/content width, including partially visible strips. Dragging retains the grab position within the overlay; clicking outside centers the viewport at that point. Navigation clamps to the first/last channel and changes no device settings. Each mix retains its own offset, and ordinary scrolling updates the outline.

All shared input selectors, including the Matrix headers, consume wheel events and step through the same category/input list shown in their menu: Preamp, Emu Mic, Computer Play, ADAT, SPDIF, Oscillator, then Mute. Down advances, up reverses; category boundaries are crossed and global endpoints clamp. Fractional trackpad steps accumulate. Disabled/unknown selectors do not invent a source. Existing routing writes/preservation and pending-command handling are reused; wire IDs and protocol encoding are unchanged.

Tests check navigator drag/clamping and forward/backward category transitions, including Oscillator2↔Mute. Native1000×760 synthetic preview verifies a wheel change from Preamp1 to2 and navigator dragging to the view ending at32, with no hardware access. Resource samples use debug egui/wgpu on isolated Xvfb/Mesa after3-second warmup,5-second observation: fresh idle first-channel view **2.20% of one core,294.57MiB RSS**; idle after source-wheel/navigation checks at the last channels **1.80%,295.20MiB RSS**. Previous comparable first-group idle was1.60%/293.66MiB; added navigator meters/painting are consistent with the modest increase, although these short samples do not isolate renderer cost. Last-group workload differs in visible columns. Raw measurements are in [analysis/mixer_navigator/gui_resources.json](analysis/mixer_navigator/gui_resources.json).


## Compact preamp alignment and source-wheel isolation · 2026-12-03 19:07 Africa/Tunis

Preamp input icons are centered as a group, accounting for the two-icon inputs3–8 and three-icon inputs1–2. The header keeps the channel number on the left and right-aligns48V, with phase immediately before it. Inactive Dim/phase/48V lettering and borders are muted/desaturated; enabled controls retain orange/purple/red differentiation and the softened phantom fill. Pair boundaries and floating links are preserved.

Source selectors consume both axes of raw/smoothed scrolling, including disabled selectors and frames without a fresh raw wheel event. A short context-level guard suppresses egui's remaining smoothing tail after leaving the selector. Any new raw wheel gesture cancels that guard; a selector under the pointer re-arms it as needed, so intentional scrolling elsewhere remains available. Existing source-category stepping and routing commands are unchanged.

The regression renders enabled/disabled source selectors in a160×100 viewport with two-axis overflowing content, sends a diagonal wheel event, moves the pointer off the selector, and checks fourteen input/momentum frames without parent movement. Existing source-step/layout tests also pass. Native synthetic preview checks centered icon groups, header ordering, and active/inactive switch contrast; no hardware operations were used.


Compact-control preview resource check (2026-12-03 19:08 Africa/Tunis): debug synthetic first-channel view, isolated1000×760 Xvfb/Mesa,3-second warmup plus5.000-second sample after preview48V/phase/Dim toggles: **2.00% of one CPU core,294.80MiB RSS**. Previous same-view sample was2.20%/294.57MiB: CPU−0.20 percentage points and+0.24MiB RSS, essentially stable. No active hardware metering was measured. Raw data: [analysis/compact_controls/gui_resources.json](analysis/compact_controls/gui_resources.json).


## 2026-12-03 19:25 Africa/Tunis · Settings fieldsets and persistent full-scale indicators

Settings now uses a two-column, two-row grid of HTML-style outlined fieldsets with legends: App (theme), Oscillators (both frequency/mute controls and shared level), Outputs (global DB25 line level and monitor trim), and Hardware (sample rate and brightness). All fields fit at the default 1000×760 viewport. Theme descriptions appear after a 1.2-second hover; live OS/Omarchy theme following is retained. Slider rails have visible contrast. Mixer scroll content now shrinks vertically and has only a two-pixel gap before the navigator.

The engine adds validated oscillator, monitor-trim, brightness and Line Out level commands using the existing capture evidence in Technical sections 16/20. Periodic status retains raw bytes 20/25/26/31; the simulator and GUI observe them without replaying values. One shared oscillator draft/queue key preserves companion and unknown bits across both oscillators. Pending edits wait for matching readback or a bounded grace period. Unknown slider values remain unchanged when merely displayed. DB25 scope follows the user's hardware description; the capture independently establishes the Line Out command group, not individual analog-output calibration.

Full-scale detection is a GUI policy, **not a decoded hardware clipping flag**: each received valid status reading at raw 0 (approximately 0 dBFS) increments that logical meter's saturating counter and latches its red indicator. It counts status observations, not individual audio samples or distinct clipping episodes. A transport tap counts every incoming status, including those consumed by startup/refresh synchronization, before latest-only meter storage and 30 fps repaint throttling. Shared views do not duplicate counts. Latches survive silence, stale data and disconnect until clicked individually or reset by the red title-bar `Clipping N` button; global count sums outstanding per-meter counters. Only the mapped 32 inputs and Monitor 1 L/R participate; other output mappings and hardware clip/overrange flags remain unknown.

Validation: 114 workspace tests, Clippy with warnings denied, formatting and diff whitespace checks. Golden tests compare 40 complete 320-byte setting/oscillator writes and decode 23,200 captured status reports. Synthetic tests cover range rejection, readback roundtrip, unknown bits/values, pending drafts, fieldset fit without writes, 125 received observations between draws, synchronization-time peaks, individual latch reset and header reset including hidden inputs. Native Xvfb preview checked fieldset alignment, visible controls and navigator proximity. No hardware was opened or changed.

Resource check (debug build, `--dry-run`, 1000×760 isolated Xvfb/Mesa egui/wgpu, initial three-second warmup, five-second idle samples): Settings **2.00% of one CPU core / 294.62 MiB RSS**; first-channel mixer after returning from Settings **2.60% / 294.63 MiB**. Previous comparable compact-control mixer preview was **2.00% / 294.80 MiB**: mixer CPU +0.60 percentage points, RSS −0.18 MiB. The CPU difference is small in absolute terms over this short interval; this synthetic preview does not measure live USB stream cost. Evidence: `analysis/settings_gui/gui_resources.json`.


## 2026-12-03 19:39 Africa/Tunis · Preamp and tab icon polish

Preamp microphone/jack/guitar selectors now paint only their icons, retaining the 30×30 click targets, accent selection, hover text and keyboard-focus underline. Monitor tabs include vector speakers; Headphones tabs include vector headphones; Settings includes a vector gear. Icons follow active/normal theme colors and require no installed symbol fonts. Tab widths reserve icon space; small/debug layouts retain horizontal overflow scrolling.

Validation: all 60 existing GUI tests pass, including eight-preamp fit and switching every mix without sending settings. GUI Clippy with warnings denied, formatting, native 1000×760 preview inspection and whitespace checks pass. No hardware access or protocol changes.

Resource check: debug `--dry-run`, isolated Xvfb/Mesa egui/wgpu at 1000×760, three-second startup warmup and five-second idle observations. Settings: **1.80% of one CPU core / 294.92 MiB RSS**. First-channel mixer after returning from Settings: **2.20% / 294.93 MiB**. Previous same-workload samples were Settings **2.00% / 294.62 MiB**, mixer **2.60% / 294.63 MiB**: mixer CPU −0.40 percentage points and RSS +0.30 MiB, essentially stable for these short samples. Evidence: `analysis/tab_icons/gui_resources.json`.


## 2026-12-03 19:46 Africa/Tunis · Matrix pan feedback and Shift+wheel

Matrix numbers and their left vertical bars continue to show volume. A three-pixel yellow bar below each cell extends from its center toward left/right proportionally to the existing −30…+30 pan range; center draws no bar or track. Shift+wheel over a number edits pan by one step per line, retaining fractional touchpad movement. Both vertical wheel events and platform-converted horizontal Shift+wheel events are handled and consumed; ordinary wheel and vertical dragging still edit volume. Pan, mute, solo and volume remain in the same shared complete strip state/command path used by mix faders, with pending-write protection unchanged. Hover text includes the pan value and gesture; accessible labels include pan.

Validation: all 62 GUI tests pass, with new checks for pan bounds, fractional movement, horizontal Shift+wheel, event consumption, disabled controls, preserving volume/mute/solo, and center/half/full bar geometry. Existing matrix/strip synchronization and volume/click/drag checks remain green. GUI Clippy with warnings denied, formatting and diff whitespace checks pass. Isolated native preview visibly confirms full-right, full-left, partial-right and hidden center bars while all number values remain −90 dB. No hardware access or new protocol assumptions.

Resource check: debug build, synthetic `--dry-run`, 1000×760 isolated Xvfb/Mesa egui/wgpu, three-second startup warmup, five-second idle observations. First-channel mixer before entering Matrix: **2.00% of one CPU core / 294.74 MiB RSS**, versus the most recent **2.20% / 294.93 MiB** (−0.20 percentage points, −0.18 MiB). Matrix first input group after pan gestures and two seconds settling: **2.40% / 294.77 MiB**, versus the earlier settled first-group matrix sample **2.40% / 294.12 MiB** (CPU unchanged, RSS +0.65 MiB). These short synthetic samples are essentially stable and do not measure live USB stream cost. Evidence: `analysis/matrix_pan/gui_resources.json`.


## 2026-12-03 19:57 Africa/Tunis · Revised wheel gestures and cyclic source navigation

Matrix pan now uses Ctrl+wheel instead of Shift+wheel. Existing wheel and drag step sizes remain unchanged, including one-unit matrix volume/pan wheel steps; the proposed coarse/fine changes were canceled. Noncenter pan bars have at least two pixels of horizontal extent in either direction, remain three pixels tall and disappear at zero. Matrix footer, hover/accessibility text and shortcut help document the revised gesture.

Channel source wheel selection wraps across the full ordered list, including Mute → Preamp 1 and the reverse. Ctrl+wheel moves to the next/previous category's first input, wrapping at both ends. Ordinary/category gesture remainders are independent and raw event order is preserved. The existing disabled-selector and smoothing-tail capture remains in effect on tiny displays. Navigator wheels use the same raw event capture to move the viewport horizontally: each line advances about one channel width, with horizontal wheels/touchpads supported and offsets clamped at the endpoints. Navigation emits no device commands and does not alter source assignments.

Validation: all 66 GUI tests pass, GUI Clippy with warnings denied, formatting and diff whitespace checks pass. Checks cover Ctrl-pan while preserving volume/mute/solo, existing Shift-wheel volume steps, minimum bar width, source/category wrap in both directions and actual category selection, navigator wheel directions/limits/raw event consumption, and full-mixer navigation preserving every source with zero setting commands. Isolated native preview confirms navigation to channel 32 and back and Ctrl-wheel pan feedback without volume edits. No hardware access or new USB protocol facts.

Resource check: debug `--dry-run`, 1000×760 isolated Xvfb/Mesa egui/wgpu, three-second startup warmup and five-second idle samples. Initial mixer: **2.40% of one CPU core / 294.68 MiB RSS**, versus previous **2.00% / 294.74 MiB** (+0.40 percentage points, −0.06 MiB). Matrix after navigator checks and Ctrl-pan edits, with two seconds settling: **2.40% / 295.05 MiB**, versus previous comparable **2.40% / 294.77 MiB** (CPU unchanged, RSS +0.28 MiB). Essentially stable over these short synthetic samples. Evidence: `analysis/wheel_navigation/gui_resources.json`.


## 2026-12-03 21:27 Africa/Tunis · Navigator wheel reversal

Navigator wheel deltas now move the viewport in the opposite direction on both axes. Click/drag navigation, clamping and other wheel controls retain their behavior. All three existing navigator regressions pass, including full-mixer navigation without source changes or setting writes. GUI Clippy with warnings denied, formatting and diff whitespace checks pass; native preview confirms upward wheel reaches the last channels and downward wheel returns to the first group. No hardware access.

Resource check: debug `--dry-run`, 1000×760 isolated Xvfb/Mesa egui/wgpu, three-second startup warmup, navigator wheel checks followed by two seconds settling and a five-second idle first-group sample: **2.60% of one CPU core / 295.15 MiB RSS**. Previous first-group mixer preview was **2.40% / 294.68 MiB** (+0.20 percentage points CPU, +0.47 MiB RSS), essentially stable in short idle samples; the live OS theme colors also changed between sessions. Evidence: `analysis/navigator_reverse/gui_resources.json`.


## ClearQ band protocol (2026-12-03)

The first parameter-level FX capture is decoded: ClearQ effect type `01`, runtime tags `00`/`01`, and five zero-based bands. A 320-byte whole-band write uses `0=70,4=1c,16..20=d5 0a 01 tag band`, then frequency u16LE Hz at 21, Q u16LE hundredths at 23, gain i16LE hundredths of dB at 25, and mode at 27. All other bytes stay zero. Every knob write must preserve all companion band values and the instance identity.

The capture verifies 543 band writes, two track 1 chain writes and four availability queries, all independently matched byte-for-byte to REA. The offline encoder/validator is `analysis/fx/analyze_clearq.py`; the ledger and complete Evidence sit alongside it. `fx_catalog.json` now has 20 ClearQ per-band field records, capture-derived type/addressing and null defaults. The panel image is `Captures/clearQ.png` (the supplied filename differs from clearQ_1.png).

Observed frequency coverage is 20…800 Hz for bands 1/2,125…8000 for band 3,400…20000 for bands 4/5. Gain spans −24…+12 dB; middle-band Q spans 0.5…18 with 0.71 initialization values also observed. Mode `04` is labelled low cut and `00` low shelf on band 1; middle bands use `02`/bell. Mode `01` on band 5 remains unresolved without a labelled toggle. The notes' upper-frequency2000 Hz and repeated final band 3-Q entries differ from the wire: the maxima are20000 Hz, and Q sweeps address human bands2/3/4.

No band-state readback, safe allocator/reuse, ClearQ bypass/output-meter encoding or exact EQ response mathematics is established. This is analysis/catalog work; the app is unchanged. The full standalone specification is in [Technical.md, section 23](Technical.md#23-clearq-two-instances-and-five-band-parameter-writes). Next useful captures: band 5 mode toggle, ClearQ bypass, and known-state reconnect/open behavior.


## 2026-12-03 23:30 Africa/Tunis · ClearQ outer-band filter modes

`clearQ_2.pcap` confirms eight mode switches with whole-band companion values unchanged. Band 1 alternates low cut `04` / low shelf `00`; band 5 alternates cut `03` / shelf `01`. High-cut naming interprets the notes’ “LC” in the stated high-frequency cut/shelf layout. The catalog now records these options; Technical section 23 contains the byte-level recipe and evidence. `analysis/fx/analyze_clearq_modes.py` checks every byte of all eight writes against the existing encoder and independent REA extraction. No app source or hardware settings changed. Bypass, allocation, readback and exact filter curves remain unresolved.

Resource check: existing debug binary, hardware-free `--dry-run`, fresh idle Monitor 1 on private 1000×760 Xvfb/Mesa software OpenGL; three-second warmup, five-second sample: **3.60% of one core / 172.25 MiB RSS**. Previous matching sample: 5.80% / 172.24 MiB. Short idle samples do not isolate analysis-file effects; this work adds no runtime behavior. Evidence: `analysis/fx/clearq_2_gui_resources.json`.


## 2026-12-03 23:44 Africa/Tunis · Physical preamp meter mapping

Voice captures independently map preamps 1/2/8 to `73` offsets 116/117/123, mirrored at 192/193/199. The full eight-byte blocks match in all 8,005 status reports; the intervening channel addresses remain inferred. All mixer-input bytes 208…239 stay at floor, distinguishing physical preamp meters from the existing shared mixer-input meters. All three preamp levels reach zero and recover; no correlated separate clip flag is established. The only changing `83` field is byte 21, whose sporadic nonzero values occur outside the zero-level intervals and remain unknown. Voice does not provide absolute calibration or peak/RMS evidence.

Technical section 24 documents the complete mapping, limits and hashes. `analysis/meters/analyze_preamps.py` regenerates the sample ledger and validates all status reports plus 15 full reports against independent REA extraction. No application implementation, hardware access or USB writes were performed.

Resource check: existing debug binary, hardware-free fresh idle Monitor 1, private 1000×760 Xvfb/Mesa software OpenGL; three-second warmup and five-second observation: **4.00% of one core / 173.00 MiB RSS**. Previous matching ClearQ follow-up sample: 3.60% / 172.25 MiB (+0.40 percentage points CPU, +0.75 MiB RSS). These short samples are essentially stable and do not attribute a runtime cost to analysis files. Evidence: `analysis/meters/preamp_gui_resources.json`.


## 2026-12-03 23:52 Africa/Tunis · Reamp output mode and sources

The eight labelled writes establish opcode `21` with mode `00`=Reamp / `01`=Monitor 2 and full routing-table writes to bank `04`, entries 0/1 for left/right. Preamp group `00` uses zero-based indices; both sides can select Preamp 4. Preserve the other side and all opaque bank entries. The existing generic bank-query contract provides table acquisition; no query appears in this capture.

Periodic `73[25]` changes between 0/1 with mode at the captured trim setting; bit 0 is a mode discriminator, while previously established trim bits remain separate. `73[32]` also changes from Monitor 2 attenuation 35 to Reamp value 24; fixed compensation or independent remembered levels are not established. Technical section 25 documents standalone recipes and these limitations. `analysis/reamp/analyze.py` reproduces eight complete reports, validates settled status and compares 12 independent REA packet samples. No app source or hardware changes.

Resource check: existing debug binary, fresh idle hardware-free Monitor 1 preview, private 1000×760 Xvfb/Mesa software OpenGL; three-second warmup, five-second observation: **3.80% of one core / 173.65 MiB RSS**. Previous matching sample: 4.00% / 173.00 MiB (−0.20 percentage points CPU, +0.65 MiB RSS), essentially stable; analysis adds no runtime behavior. Evidence: `analysis/reamp/gui_resources.json`.


## 2026-12-03 23:52 Africa/Tunis · Physical preamp meters implemented

Each always-visible preamp now has a six-pixel-wide, 86-pixel-tall meter beside its gain dial. All eight still fit at 1000 pixels; paired cards, link badges and input selectors retain their geometry. `MeterSnapshot.preamps` decodes status bytes 116…123 independently of logical mixer inputs, and the synthetic transport emits both the primary block and its 192…199 mirror. Only the primary block enters the meter feed, avoiding duplicate counts. This implements Technical section 24; no hardware queries/subscription or writes are added.

Per the requested policy, raw **0 means clipping**. Physical preamps use independent latches/counters at indices 34…41, after the 32 logical inputs and Monitor1 L/R. The title-bar count/reset now covers all 42 logical meter channels; individual meter clicks reset only their latch/counter. Counts accumulate at transport receive time, including synchronization, and survive silence/staleness/disconnect until reset. Physical-meter tooltips show raw values and explicitly mark the scale as approximate, with exact calibration and tap position unconfirmed. LED thresholds reuse the provisional negative-raw level convention; no calibrated dBFS claim or separate hardware clip bit is inferred. Missing/stale readings stay dark.

Validation: **123 workspace tests pass** (13 CLI, 22 engine, 20 capture, 68 GUI), workspace Clippy with warnings denied, formatting, diff whitespace and debug build pass. Capture tests verify every physical channel byte and mirror across all 8,005 status reports, with raw-zero counts 330/50/50 for preamps 1/2/8 and all logical input meters still at floor. A deliberately disagreeing mirror confirms decoding uses only the primary block. Tests cover 125 incoming observations between renders, independent/global resets including preamps, live signal on the Settings tab with silent mixer inputs, stale display expiry retaining the clip latch, simulator roundtrip and eight-preamp fit. Native dry-run preview confirms dark preamp meters fit beside the dials without increasing top-panel height. No real interface was opened or changed.

Resource check: rebuilt debug binary, `--dry-run`, fresh idle Monitor1 at 1000×760 on isolated Xvfb/Mesa egui/wgpu, three-second warmup, pointer away from controls, five-second sample: **1.80% of one CPU core / 294.33 MiB RSS**. Previous comparable rebuilt GUI sample was **2.60% / 295.15 MiB** (CPU −0.80 percentage points, RSS −0.82 MiB), essentially stable over short idle samples. The more recent analysis-only measurement used an existing binary/software OpenGL path (**4.00% / 173.00 MiB**) and is not a like-for-like comparison. These synthetic samples do not measure live USB stream cost. Evidence: `analysis/preamp_meter_ui/gui_resources.json`.


## 2026-12-04 00:27 Africa/Tunis · Stepped preamp loopback calibration

The underscore-named recordings confirm preamp 7 at byte 122/mirror 198, joining independently excited preamps 1/2/8. At settled centre-pan −32/−20/−10 source steps the dominant preamp raw values are 32/20/10, then 0 at the final step. This supports the existing approximate negative-dBFS encoding. The original bar-position notes provide nonlinear visual anchors (−60 bottom, −32 quarter, −20 half, −10 three-quarter, −1 maximum), not an exact transfer curve.

Low-level command/meter discrepancies and extra pan moves in preamp 1 are preserved explicitly. Gain remains +30 dB/Mic in all tested reports; USB does not independently calibrate analog dBu. All `83` reports are constant per recording and `73` bytes 0…115 do not change, so no separate clip flag is established there. Technical section 26 documents standalone addresses, scaling, display anchors and limits. The offline verifier checks 46 full writes, all 17,182 status block mirrors, and 69 independent full packet samples. No app source or hardware commands changed.

Resource check: existing debug binary, fresh idle hardware-free Monitor 1 preview, private 1000×760 Xvfb/Mesa software OpenGL, three-second warmup and five-second observation: **4.00% of one core / 173.03 MiB RSS**. Previous matching sample: 3.80% / 173.65 MiB (+0.20 percentage points CPU, −0.62 MiB RSS), essentially stable. Analysis adds no app runtime work. Evidence: `analysis/meters/calibrated_preamp_gui_resources.json`.


## 2026-12-04 00:32 Africa/Tunis · Preamp meters below 48V

Move each six-pixel physical preamp bar to the right of its gain dial, directly below the 48V row; retain the 86-pixel height and compact eight-channel layout. Physical bars now use 16 thresholds interpolated between the stepped loopback visual anchors (−60 first segment, −32 quarter, −20 half, −10 three-quarter, −1 full). Other meter scales are unchanged. Tooltips show approximate dBFS/raw readings and distinguish the raw-zero latch from a decoded hardware clip flag. The existing read-only meter stream, expiry, per-channel/global reset and gain editing remain in use. No hardware access or new USB operations.

Validation: all 69 GUI tests pass with local Unix sockets enabled, including measured scale anchors, eight right-of-dial positions, compact fit, stale data and independent clip resets. The restricted sandbox initially blocked the existing socket-dependent tests; the permitted host run passed. GUI Clippy with warnings denied, formatting and debug build pass. Native 1000×760 dry-run preview visibly confirms all eight meters below 48V without widening the cards.

Resource check: rebuilt debug binary, hardware-free fresh idle Monitor 1, private 1000×760 Xvfb/Mesa software OpenGL, three-second warmup and five-second observation: **4.00% of one core / 173.64 MiB RSS**. Previous matching preview: 4.00% / 173.03 MiB (CPU unchanged, RSS +0.61 MiB), essentially stable over short samples. Evidence: `analysis/preamp_meter_ui/position_resources.json`.


## 2026-12-04 00:49 Africa/Tunis · ADAT output routing

Add a compact ADAT tab with 16 source selectors in up to four columns, adapting to narrow viewports. Source groups and wheel/category behavior share the existing picker; mixer icon presentation is retained. Bank 06 writes preserve every other entry, including opaque tail entries. ADAT has its own draft/snapshot, independent of the five-bank mixer cache. Pending writes coalesce by bank, without dropping changes to different outputs.

The startup capture confirms selector03/argument06, echoed bank06 and 32 pairs at reply17…80, exactly matching the final assignments. Engine startup/Refresh now requires ten queries, adding bank06 after the existing nine; rendering/navigation sends no settings. The simulator supports bank06 read/write, and CLI JSON status exposes its raw entries. No capture-derived defaults enter live state. External routing edits still require Refresh; no subscription or new background poll is added. Technical section 27 contains capture-free write/read recipes and source codes.

Validation: all **128 workspace tests** pass (13 CLI, 22 engine, 21 capture, 72 GUI), workspace Clippy with warnings denied, formatting and debug build. Golden comparisons cover all 16 complete ADAT writes and startup readback; 18 independent REA samples match every byte. GUI checks cover disabled/missing table state, opaque-tail preservation, two-output edits and coalescing, write-free navigation, and visible aligned selectors at 750/450-pixel content widths. Native 1000×760 dry-run preview confirms four aligned columns of four labeled source controls. No real interface was opened or changed.

Resource check: rebuilt debug binary, hardware-free `--dry-run`, private 1000×760 Xvfb/Mesa software OpenGL, three-second initial warmup and five-second idle observations. Initial Monitor 1: **3.80% of one core / 173.57 MiB RSS**, versus previous matching **4.00% / 173.64 MiB** (−0.20 percentage points, −0.07 MiB), essentially stable. New ADAT view after navigation/one-second settling: **2.60% / 175.05 MiB**, a baseline for this different workload. Raw samples: `analysis/adat/gui_resources.json`.


## 2026-12-04 00:55 Africa/Tunis · Quiet meters, experimental pan and source feedback

Physical preamps now show a one-pixel signal indication at raw 61…95, retaining the calibrated visual anchors above that range and keeping floor96/unknown/stale readings dark. Source icons add a small red square immediately beside the sine for a muted assigned OSC1/OSC2, using their existing independent 0x40/0x80 status bits and protected settings drafts. Unknown/disconnected oscillator state clears the marker. Input-source Mute fades faders and values to 8% opacity, versus 35% for muted/solo-silenced real sources. Actual meter readings and hit targets remain unchanged.

Pan expands across engine/CLI/dial/Matrix to the bit-safe range −32…+31: new L31/L32/R31 are user-requested hardware experiments, not additional captured facts. +32 cannot be represented without colliding with mute bit6 and is rejected. The center remains visually centered with asymmetric endpoint normalization. Technical section 28 documents byte codes, limits, UI policies and the unverified relation to the reported opposite-speaker leakage. No real hardware commands were sent.

Validation: all **132 workspace tests** pass (13 CLI, 23 engine, 21 capture, 75 GUI). New tests cover all 64 pan values combined with mute/solo flags through encode/readback, quiet-pixel visibility through raw95 but not floor/unknown/unavailable values, actual one-pixel rendering, and independent oscillator mute bits/unknown-state reset. Existing bounds and Matrix wheel/geometry regressions use the extended software range; captured golden comparisons remain unchanged. Workspace Clippy with warnings denied, formatting and debug build pass. Native 1000×760 preview confirms the red squares beside OSC1/2 icons and near-transparent no-source faders.

Resource check: rebuilt debug binary, fresh idle hardware-free Monitor 1, private 1000×760 Xvfb/Mesa software OpenGL, three-second warmup, pointer moved away from controls, five-second sample: **3.80% of one core / 173.50 MiB RSS**. Previous matching ADAT-work initial mixer sample: **3.80% / 173.57 MiB** (CPU unchanged, −0.08 MiB RSS), essentially stable. Evidence: `analysis/mixer_feedback/gui_resources.json`.


## 2026-12-04 01:04 Africa/Tunis · Ignore oscillator-input clip counts

The shared MeterFeed now excludes OSC1/OSC2-assigned input slots before accumulating received full-scale observations. Assigning an oscillator immediately clears its existing count/latch, including its contribution to the global title-bar count. Routing to a different source resumes counting new observations; live levels and physical preamp/output counts are unchanged. Local routing drafts update the shared policy, so every view follows the same rule.

During connection/Refresh, input peaks are deferred until routing is acquired: oscillator peaks are discarded, other peaks are retained. Reset clears deferred peaks too. The worker and snapshot application install the source policy before normal live operation. No hardware access or new USB commands.

Validation: all **78 GUI tests pass**, including 125 observations between draws, clearing historical OSC1/OSC2 counts while preserving preamp/output counts, rerouting back to a preamp, deferred startup accounting/reset, and source changes while Settings is displayed without setting writes. GUI Clippy with warnings denied, formatting and rebuilt debug preview pass.

Resource check: rebuilt debug binary, fresh idle hardware-free Monitor 1, private 1000×760 Xvfb/Mesa software OpenGL, three-second warmup, pointer away and five-second observation: **3.80% of one core / 173.43 MiB RSS**, versus previous matching **3.80% / 173.50 MiB** (CPU unchanged, −0.07 MiB RSS), essentially stable. Evidence: `analysis/oscillator_clips/gui_resources.json`.


## 2026-12-04 01:11 Africa/Tunis · Saved preamp meter threshold

Add Settings → App → Preamp meter threshold, with −95/−80/−65/−50 dBFS choices and −65 default. The inclusive cutoff applies to all eight physical preamp bars, including ordinary segments and the quiet pixel; it preserves the existing bar scale and raw hover readings. Mixer/output meters, clipping policy and audio/device state are unchanged. The control works disconnected and in preview without USB writes.

Preferences save immediately to `$XDG_STATE_HOME/d8control/preferences.json` or `$HOME/.local/state/d8control/preferences.json`, using JSON, a temporary file and atomic rename. New sessions load the value; hardware Refresh preserves it. Unknown JSON fields survive edits, missing/invalid values fall back to −65, and read/save errors are visible without overwriting malformed files on load. Tests use temporary files and in-memory defaults, leaving real user preferences untouched.

Validation: all **81 GUI tests** pass, GUI Clippy with warnings denied, formatting and rebuilt debug binary. Tests cover each threshold boundary, gating all physical-meter segments while retaining other meters, four-value persistence across new instances, unrelated-field preservation, malformed/extreme saved values and save failures. Existing Settings-fit and read-only-render checks pass. Native 1000×760 Settings preview loaded −80 from a temporary profile, then selecting −50 wrote the file immediately; persistence tests verify reloading all four values. No real hardware or user preference files were changed during verification.

Resource check: rebuilt debug binary, hardware-free `--dry-run`, private 1000×760 Xvfb/Mesa software OpenGL, three-second initial warmup and five-second idle observations, pointer away. Initial mixer: **4.20% of one core / 172.88 MiB RSS**, versus previous matching **3.80% / 173.43 MiB** (+0.40 percentage points CPU, −0.56 MiB RSS), essentially stable over short samples. Settings after a threshold edit: **2.60% / 175.57 MiB**, a baseline for this workload. Evidence: `analysis/meter_threshold/gui_resources.json`.


## 2026-12-04 01:20 Africa/Tunis · Mixer density profiles and control refinements

Restore pan validation, CLI, dial and Matrix bounds to −30…+30 following the user’s Linux test. Pan readouts now use signed numeric values without L/R prefixes. Matrix minimum −90 values use weak gray text. Clicking either mapped stereo output clip meter clears its L/R pair together, preserving input/preamp latches. No hardware commands were sent during implementation.

Add saved Settings → App → Mixer layout choices: Condensed, Regular (current geometry/default), Comfortable. Main sizing is centralized in `layout.rs`; shared widgets consume profile metrics for strip width/margins/gaps, M/S buttons, pan diameter, source widths, fader/thumb width and meter gap/width. Condensed narrows the channels; Comfortable enlarges controls. Resizing preserves values and approximate channel neighborhood, with navigator mapping based on actual content. Other panels retain their dimensions. Preferences save the stable layout key alongside the preamp display threshold without discarding unrelated JSON fields. Technical section 29 documents dimensions, persistence and the pan rollback.

Validation: all **141 workspace tests pass** (13 CLI, 23 engine, 21 capture, 84 GUI), workspace Clippy with warnings denied, formatting and debug build. Tests verify bounded pan encode/readback/flags and rejection, saved profiles across new instances with threshold/unknown-field preservation, more visible strips in Condensed than Regular/Comfortable without commands or value changes, profile thumb widths, gray −90 cell text and either stereo clip click resetting both counters without affecting other channels. Native 1000×760 hardware-free previews inspect all three profiles and the Settings selector using temporary preferences.

Resource check: rebuilt debug binary, hardware-free fresh idle Monitor 1, private 1000×760 Xvfb/Mesa software OpenGL, three-second warmup, pointer away, five-second samples. Regular: **4.00% of one core / 173.39 MiB RSS**, versus prior matching **4.20% / 172.88 MiB** (−0.20 percentage points, +0.51 MiB), essentially stable. Condensed baseline: **4.00% / 175.53 MiB**; Comfortable baseline: **3.80% / 171.00 MiB**. Visible channel counts differ, so these are distinct workloads. Settings after navigation: **3.40% / 174.84 MiB**. Raw data: `analysis/mixer_layouts/gui_resources.json`.


## 2026-12-04 01:26 Africa/Tunis · Tighter Condensed layout and empty-source colors

Reduce Condensed’s nominal strip pitch 53→43 px (about 19%): content width38, padding2, M/S18×16, pan32, fader24, thumb16×24, meter5/gap1, source selector36. Pan uses unsigned magnitudes/0, volume omits the dB suffix, and source symbols shrink to fit; signed values/accessibility and gestures remain intact. Fader geometry and hit testing share the profile’s thumb dimensions. Regular and Comfortable keep their previous sizing/readouts.

Empty-source strips (shared source Mute) desaturate pan arc/needle and M/S fill/border colors using a luminance-matched gray blend, while remaining interactive. Real inputs retain their colors. No source/state/clip/audio settings or device commands change. Technical section29’s table is updated to current dimensions.

Validation: all **86 GUI tests pass**, GUI Clippy with warnings denied, formatting and rebuilt debug binary. New render tests verify unsigned Condensed pan text without changing signed values and gray M/S colors without changing flags or sending commands. Existing density width/visible-count, hit/drag/wheel, preservation and saved-profile tests pass. Native 1000×760 preview shows about17 channels in Condensed versus14 previously, with legible smaller controls and muted empty-source colors. Temporary profiles avoid changes to user preferences; no hardware was opened.

Resource check: rebuilt debug, hardware-free fresh idle Monitor1, private 1000×760 Xvfb/Mesa software OpenGL, 3-second warmup and 5-second observations, pointer away. Regular **4.00% of one core / 173.82 MiB RSS**, versus previous 4.00% / 173.39 MiB (same CPU, +0.43 MiB), essentially stable. Revised Condensed **4.20% / 177.81 MiB**, versus previous 4.00% / 175.53 MiB (+0.20 percentage points, +2.28 MiB). The revised view paints more visible channels, so this is a changed workload rather than an isolated same-content comparison. Evidence: `analysis/condensed_refinement/gui_resources.json`.


## 2026-12-04 08:10 Africa/Tunis · Condensed typography and quieter navigator

Replace empty-source pan/M/S desaturation with 50% widget opacity, retaining original colors and interaction. Existing empty-source faders keep their separate opacity. Condensed now uses 16×14 M/S buttons with 3px spacing and 10px labels matching PAN, 11px generic strip text, 12px source numbers and 14px headings. Add 3px before PAN in all layouts. Regular/Comfortable geometry is otherwise preserved.

The navigator viewport outline is neutral/thin at rest, with no fill; only hovering the viewport rectangle or dragging colors it, using a less-saturated accent and faint fill. Existing navigation and meter behavior remain intact. Technical section29 reflects the current display policy.

Validation: **87 GUI tests pass**, GUI Clippy with warnings denied, formatting and debug build. Render checks verify half-opacity empty-channel buttons while preserving flags/no setting writes; navigator checks verify accent-independent neutral idle colors and subdued hover colors. Existing density, text, navigation, saved-profile and interaction regressions remain green. Native hardware-free previews confirm readable small labels, button gaps, quieter empty channels and the neutral resting navigator. No hardware access or user preference writes.

Resource check: rebuilt debug, hardware-free idle Monitor1, private 1000×760 Xvfb/Mesa software OpenGL, three-second warmup and five-second observations, pointer away. Regular **3.80% of one core / 173.50 MiB RSS**, versus previous **4.00% / 173.82 MiB** (−0.20 percentage points, −0.32 MiB). Condensed **4.40% / 178.18 MiB**, versus **4.20% / 177.81 MiB** (+0.20 percentage points, +0.37 MiB). Short idle samples remain essentially stable. Evidence: `analysis/condensed_polish/gui_resources.json`.


## 2026-12-04 08:20 Africa/Tunis · Theme ordering, archived fixtures and capture audit

Theme now places its label before the dropdown in Settings → App. Before the requested all-changes commit, all40 `.pcap` originals were archived individually and verified by CRC, exact extracted-byte comparison and SHA-256. Raw total190,750,400bytes becomes5,173,431ZIP bytes. Raw local copies are retained and ignored; the tracked fixtures are ZIPs. Rust capture tests use Python3 ZIP reading and offline Python parsers share `analysis/capture_archive.py`, preferring archives even when a raw copy exists. Runtime control has no new dependency; archived fixture testing requires Python3. FX source paths point to archives with member/digest-scope metadata. Historical evidence retains original logical names/hashes; the manifest maps these to current physical paths.

The capture audit identifies `mixes_meters.pcap` as the one remaining unreviewed recording. Other supplied captures have saved analysis or golden coverage, with partial protocol unknowns retained. Next USB work: map remaining stereo mix meter pairs using that recording, then controlled discrete plateaus if needed; finish FX parameter readback/instance allocation; implement the already-decoded Reamp mode/source path. Updated Todo removes verified completed layout work and ZIP migration while preserving incomplete work.

Validation: all144 workspace tests pass against ZIP-backed fixtures, workspace Clippy with warnings denied, formatting and workspace build. Re-ran ClearQ, outer-mode, voice/stepped-preamp and Reamp offline validators using archived data; all40 manifest hashes also pass via direct ZIP paths. Native Settings preview confirms Theme label ordering without hardware access.

Resource check: rebuilt debug, hardware-free Settings after navigation, private1000×760 Xvfb/Mesa software OpenGL, three-second warmup and five-second sample: **2.40% of one core / 175.61 MiB RSS**, versus previous matching Settings sample **3.40% / 174.84 MiB** (−1.00 percentage point CPU,+0.77MiB RSS), essentially stable in short idle samples. Evidence: `analysis/commit_preparation/gui_resources.json`.


## 2026-12-04 08:32 Africa/Tunis · All four stereo bus meters

The continuous four-mix recording contains enough held intervals to map Monitor1=204/205, Monitor2=206/207, Headphones1=200/201 and Headphones2=202/203 in periodic73 status. CH4 is the controlled strip; the other three pairs stay floored during each mix’s isolated phase. Source raw211 stays7, center buses10/10 and hard sides7/96 or96/7. Monitor1’s leftward move stops at−25, and Headphones2 returns to+1; those actual actions are preserved. Master/Dim did not move, so physical post-master/tap calibration and exact ballistics remain unresolved. No replacement capture is needed for this mapping.

Engine snapshots/simulator now carry all four pairs; the main-output panel and Matrix use the same live readings. All buses have receive-time full-scale counters, individual stereo-pair reset and global reset. Input clip exclusions are unchanged; preamp counter indices move to40…47 after eight bus counters. No new USB queries/writes or hardware access. Todo and the capture audit remove the completed remaining-pair analysis while retaining master/Dim, clipping and ballistics work. Technical section31 contains byte layouts, capture identity, limits and reproduction.

Validation: all **146 workspace tests pass** (13 CLI,23 engine,22 capture,88 GUI), workspace Clippy with warnings denied, formatting and debug build. The offline validator verifies825 complete writes,22 holds /2471 held reports, isolated phases and845 independent packets. The Rust golden test checks all8878 bus snapshots and the capture’s plateau/isolation windows. GUI tests verify distinct pair mapping, unavailable states, eight full-scale bus counters and left/right pair resets preserving other buses/inputs/preamps. Native dry-run preview confirms all four Bus L/R displays and removal of the unavailable placeholders.

Resource check: rebuilt debug, hardware-free fresh idle Monitor1 with Regular layout, private1000×760 Xvfb/Mesa software OpenGL, three-second warmup, pointer away and five-second observation: **4.00% of one core / 173.32 MiB RSS**, versus previous matching **3.80% /173.50MiB** (+0.20 percentage points,−0.18MiB), essentially stable. Evidence: `analysis/meters/four_bus_gui_resources.json`.


## 2026-12-04 08:42 Africa/Tunis · Live Monitor 2/Reamp mode and feeds

Replace preview-only Reamp with a live Monitor2/Reamp dropdown in the main-output panel. Reamp shows L/R source menus; normal mode restores its mix output controls. Typed mode commands use captured opcode21/codes0–1, distinct queue key Device4 and periodic25-bit0 readback with pending/settling protection. No defaults or guessed mode-dependent master compensation are sent. Feed writes use complete bank04 tables, preserving the other side and opaque tail; coalescing retains edits to both feeds. Other source groups reuse the established common routing model, with bank04’s independently captured Preamp scope explicit in Technical section32.

Startup/Refresh adds the required bank04 read to the ten existing queries, for11 total. Device snapshots, simulator and CLI JSON expose Reamp routing separately from the mixer/ADAT banks. CLI supports `monitor2-mode reamp|monitor2` including dry-run. The simulator preserves trim/unknown bits on mode changes and mode bits on trim changes; analog level restoration is not invented. No new capture or real-device communication was used.

Validation: **149 workspace tests pass** (14 CLI,23 engine,23 capture,89 GUI), workspace Clippy with warnings denied, formatting and workspace build. Golden tests reproduce all8 mode/feed writes and observed mode sequence; roundtrips check table acquisition and mode/trim bit preservation. GUI tests verify unknown/disabled gating, pending-mode protection, two-feed/opaque-entry preservation, coalescing and write-free normal/Reamp rendering. Native temporary-profile preview successfully selects Reamp and displays the two independent feed controls. Todo marks implementation complete and retains optional hardware validation of trim/level interactions.

Resource check: rebuilt debug, hardware-free Regular layout, private1000×760 Xvfb/Mesa software OpenGL, three-second warmup and five-second idle observations, pointer away. Normal Monitor2 mode: **4.20% of one core / 173.44 MiB RSS**, versus previous matching **4.00% /173.32MiB** (+0.20 percentage points,+0.12MiB), essentially stable. Reamp after selecting its mode: **4.20% / 172.74 MiB**, a baseline for the feed-selector view. Evidence: `analysis/reamp/live_gui_resources.json`.


## 2026-12-04 09:25 Africa/Tunis · AuraVerb sends and partial capture analysis

Add an AuraVerb tab with32 sends, shared source selectors and the existing density-aware fader/pan widgets, no M/S. Sends use a separate typed engine state, slot queue key and captured e90400 command; all419 captured reports match exactly. Extend the shared fader with a configurable minimum: ordinary mixers remain−90, AuraVerb uses−96 (−∞) through0 with pan±30. CLI supports `aura-send SLOT LEVEL_DB PAN`; JSON status includes send state. Connection/Refresh adds selector18/argument0 to the preceding11 read queries for12 total. Its32 attenuation/pan pairs start at18, matching ordinary mixer reply alignment. This readback assignment remains a documented inference until a known nonfloor startup reference is available; no defaults are written. Explicit Refresh observes external send edits; no subscription/automatic echo is claimed.

Saved notes map the whole da0b0001 block's Color/Predelay/Early/Late/On-Off fields. The427 parameter writes end at56.992674seconds, while the recording continues to93.538496seconds: Richness/Time/Size/Level movements are absent. The returns recording has no nonempty endpoint01 reports. Parameters lack safe whole-block state readback; returns lack commands and readback. These controls are explicitly unavailable. Finishing requires the missing connected parameter/return moves and initialization at recorded unchanged values. No speculative field labels, default block or return commands are sent. See Technical section33 for the complete send recipe and partial/unknown findings.

All4 AuraVerb recordings have saved analysis, source identities and REA Evidence, and were individually ZIP-archived with CRC/exact-byte verification; the manifest/audit now cover44 pcap archives. Originals remain locally untouched. Todo keeps parameter/return and hardware-validation work open. No commit or real-device access.

Validation: **153 workspace tests pass** (15 CLI,24 engine,24 capture,90 GUI), workspace Clippy with warnings denied, formatting and rebuilt debug binaries. Simulated startup/Refresh, independent send roundtrips, invalid-range rejection, full captured report equality, read-only rendering/tab navigation and existing peer/meter/layout regressions pass. Existing local-socket tests require the host socket permission unavailable inside the restricted sandbox; they pass with that permission. Native private dry-run preview confirms all parameter/return placeholders fit below sends at1000×760.

Resource check: rebuilt debug, hardware-free `--dry-run`, Regular layout, private1000×760 Xvfb/Mesa software OpenGL, pointer away, three-second warmup and five-second idle observations. Fresh Monitor1: **4.20% of one core /173.13MiB RSS**, versus previous matching **4.20% /173.44MiB** (same CPU,−0.31MiB), essentially stable. AuraVerb after navigation: **4.80% /174.75MiB**, a baseline for this tab. Evidence: `analysis/auraverb/gui_resources.json`.


## 2026-12-04 09:45 Africa/Tunis · Remove outgoing GUI logging

Delete `crates/d8-gui/src/log.rs` and the Log tab, history store, full-report detail/copy/export UI, per-mix poll history/counters, worker Report/PollReport events, timestamp/target/outcome allocation and startup/write/poll logging callbacks. Successful command receipts, failures and synchronization warnings continue to drive the existing controls. Generic engine observers and CLI dry-run/JSON results remain independent of the removed GUI feature. Startup, Refresh, coalescing,20ms write spacing, live meters and peer synchronization retain their behavior. Debug exposes only Todo/Changelog, and short tab minimum widths are60px so AuraVerb and debug labels remain visible together at1000px. Current diagnostics documentation is updated; historical changelog entries remain historical. Todo was checked; AuraVerb parameter/return work remains open. No commit or hardware access.

Validation: **151 workspace tests pass** (15 CLI,24 engine,24 capture,88 GUI), including the final88-test GUI rerun after tab spacing/test cleanup; the2 tests belonging to the deleted log module were removed. Workspace Clippy with warnings denied, formatting and debug build pass. Search confirms no GUI LogPanel, log module, Log tab or outgoing-report event references remain. Native dry-run inspection with Debug enabled confirms only Todo/Changelog and fully visible remaining tabs.

Resource check: rebuilt debug, hardware-free `--dry-run`, Regular layout, private1000×760 Xvfb/Mesa software OpenGL, pointer away,3-second warmup and5-second idle samples. Monitor1: **3.60% of one core /173.33MiB RSS**, versus previous matching **4.20% /173.13MiB** (−0.60 percentage points,+0.20MiB). AuraVerb after navigation: **5.00% /174.98MiB**, versus **4.80% /174.75MiB** (+0.20 points,+0.23MiB). Idle usage remains essentially stable; logging removal mainly eliminates per-write events/history during interaction, which this idle sample does not measure. Evidence: `analysis/log_removal/gui_resources.json`.


## 2026-12-04 09:59 Africa/Tunis · Capture cleanup and ZIP-only storage

Audit all57 originals, including13 legacy .cpap/.pcapng/.cpapng files. Every file is classic little-endian USBPcap249. In56, the six initial records belong exclusively to bus1/device1 with descriptor80ee:0021, while bus1/device2 independently identifies as23e5:a2b4. Independent TShark checks agree for all57 source inventories; retained REA identity Evidence confirms the descriptor interpretation. The remaining preamp1.pcapng contains no foreign prefix and is unchanged. Only336 proven foreign-device records (19,040bytes) are removed. All other records, including unknown/empty URBs and repeated interface status/meters, preserve exact bytes, order, global header and absolute timestamps.

All57 captures now live in single-member ZIPs; verified raw working copies were deleted after a CRC/exact-byte original backup at `/tmp/d8-original-captures-aeus_p2p/original-captures.zip`. This backup is temporary/outside the repository. Original data total257,494,463bytes, cleaned data257,475,423bytes, cleaned ZIPs6,980,281bytes (6.66MiB). Equivalent Deflate originals would be6,984,968bytes: cleanup itself saves only4,687 compressed bytes. The folder falls from about252MiB to7.3MiB primarily by eliminating raw duplicates. Prior Git history is unchanged and nothing was committed.

The manifest now separates original/cleaned hashes/sizes/frame counts and records foreign identities, retained-record-stream hashes, removed ordinals and time mapping. Original frame = cleaned frame+6 in56 files (0 in the unchanged file). Relative origins shift in the three startup captures, while absolute timestamps remain identical. Shared Python reports keep historical `frame`/`time_us`, expose cleaned `capture_frame` and current hash/size/frame-count metadata, and validate old REA samples against explicit original lineage plus retained payload equality. Fresh raw imports override stale same-named ZIPs rather than being silently hidden or given old provenance. FX catalog/current audit references include cleaned identity/mappings; historical Evidence/ledgers remain original observations. Capture README and Technical section34 explain extraction, migration and verification. All raw capture suffixes are ignored for future imports. Todo was reviewed; no unfinished USB/FX work was marked complete.

Validation: all57 ZIP CRC/member/archive hashes and every retained original packet record verified against the original backup. All57 logical paths and explicit ZIP paths, ordinal/time provenance, raw-import precedence and absence of raw captures pass. **151 workspace tests pass**, including24 capture fixtures re-run after deletion; all12 protocol-validator families (16 calls including per-channel cases) pass from cleaned archives. Workspace Clippy with warnings denied, formatting, Python compilation and debug build pass. No app control behavior, USB commands or hardware settings changed. Evidence/check results are in `analysis/capture_cleanup/`; portable verification is `python3 analysis/verify_capture_archives.py`, with optional `--originals BACKUP.zip` for exact source comparison.

Resource check: rebuilt debug, hardware-free `--dry-run`, fresh idle Monitor1, Regular layout, private1000×760 Xvfb/Mesa software OpenGL, pointer away,3-second warmup and5-second sample. **3.60% of one core /173.20MiB RSS**, versus previous matching **3.60% /173.33MiB** (same CPU,−0.13MiB); essentially unchanged, as expected for capture-only tooling/storage changes. Evidence: `analysis/capture_cleanup/gui_resources.json`.


## 2026-12-04 11:22 Africa/Tunis · Sibling repository research and capture cross-check

Review the public Discrete4 implementation `bayanisms/AntelopeControl` at06ae61c3bb6db0dca9e90f560487cf0a2c00a02d and Orion reference `diafebus/Antelope-Ctl` at4b5a76e627f2240188e4294869cc7af717a971bf. Retrieve40 selected source/schema/reference files with pinned URLs/hashes; no upstream code is executed or imported into the app. Technical section35 contains permanent source links, a comparison table, confidence limits and next measurements. Source metadata is in `analysis/external_repositories/sources.json`. The Discrete4 source is MIT; the Orion engine/docs are GPL-3.0-or-later and its profiles separately MIT.

The strongest local result is generic SET framing: report16 carries a six-bit payload ID and size mode; bodies longer than3 bytes have an explicit byte count at17. An independently expressed offline serializer reconstructs **all2,783 entire320-byte SET reports across57 recordings**, spanning23 size/prefix shapes, with zero extra header selectors and exact zero padding. This resolves the old header-length/16-bit-command-ID hypotheses, without changing our working engine encoders. Readback-family length metadata remains separate: our physical75 replies carry320, while the sibling offline APP decoder expects16.

The Discrete4 schema provides specific candidates for AuraVerb config0a/0, returns17/0, sends18/0, preamp links0b/0 and pan law12/0, already present in our saved startup traffic. Candidate config maps Room Size write19/read17, Richness25/23, Time26/24, Level27/25 and the known local fields; the constant01 at write19 must not be hard-coded as a framing byte. Its predelay/late-delay ranges150 agree with our captures, whereas the Orion reference states100. Candidate return SET is70/length13/payload68 plus index and packed7-bit level/1-bit mute; no D8 return writes are captured. Raw return mapping/scaling, positive link-state reads and the unused config tail remain unverified. D4’s nonlinear Reverb Level display is a lead, not a confirmed D8 scale. Existing disabled parameters/returns remain disabled. Todo retains the pending capture work and adds these readback leads.

FX references explain separate chains, feature masks, resource tables and instance identities. A new passive cross-check in our ClearQ capture shows type01 counts16→15 in selectors15/0 and0c/0 after the first chain assignment. This supports resource counters but does not establish a free-tag allocation algorithm. D8 startup already contains selector07/argument80000007 requests of logical length17 with a one-byte body01/02; full32-bit identity must be preserved for future indexed readers. ClearQ’s own GET remains unobserved locally; sibling references have differing plain/flagged query forms, so no query/type assumption is implemented. D4’s topology-dependent83 AFX meter decoder is a future lead rather than a fixed D8 meter map.

Explicit incompatibilities: original D4 PIDa270, our D8 SCa2b4, D8 Proa2b5 and Oriona221; different pan-law enums; Orion’s five-byte mixer body versus our four; device-specific rack/slot and query bounds; different readback/header/API framing contracts. Source-reported Orion out-of-range query faults justify recording bounds, not probing our hardware. Neither source supersedes the owner’s shared32-source/one-reverb topology. The review changes **documentation and offline analysis only**, with no app control code, capture bytes, runtime queries or device settings changed. Unfinished FX/AuraVerb tasks remain open. No commit.

Validation: compare all2,783 captured settings byte-for-byte and save candidate startup observations with both original and cleaned ordinals; verify40 pinned source hashes/links, capture-count coverage, stable raw status19 observations and Python compilation. Formatting and a rebuilt debug GUI pass. Rust behavior is unchanged, so the existing workspace tests were not repeated for this documentation-only review. Reproduce with `python3 analysis/external_repositories/compare_captures.py --output /tmp/sibling-comparison.json`.

Resource check: rebuilt debug, hardware-free `--dry-run`, fresh idle Monitor1, Regular layout, private1000×760 Xvfb/Mesa software OpenGL, pointer away,3-second warmup and5-second observation. **4.00% of one core /173.41MiB RSS**, versus previous matching **3.60% /173.20MiB** (+0.40 percentage points,+0.21MiB), essentially stable in short idle samples. Evidence: `analysis/external_repositories/gui_resources.json`.


## 2026-12-04 19:20 Africa/Tunis · Offline FX archive and ordered capture plan

Save114 unchanged reference files (2,890,031 source bytes), including80 FX profiles, under `references/antelope-fx/`. Preserve original MIT/GPL licenses/notices, exact commits, source URLs, Git blob SHA-1 and SHA-256. An offline index and verifier expose profile completeness/model scope without loading external data into the app or promoting it to validated D8 mappings. All114 hashes, all80 index entries and licenses pass verification; downloaded code was not executed.

Rewrite Todo's USB work as an ordered VirtualBox procedure: ClearQ known-state restart/differential readback, bypass, allocation/reuse and cross-track identity first; then missing AuraVerb parameters, named returns and known startup; then preamp-link readback/follow, pan-law and Reamp interactions; finally controlled output/FX meters and clip follow-up. Conditional controls are explicitly N/A when absent, and existing decoded sweeps need no repetition. Keep outstanding UX, OSC and Reaper work. The checklist describes future owner recordings and implementation acceptance criteria; no new device commands or app controls are added.

Debug GUI build and formatting pass. A fresh required private dry-run CPU/RAM preview could not run: automatic approval review failed because its usage limit was reached; it explicitly stated this was a review failure, not an unsafe-action determination. The action was not executed and the approval check was not bypassed. After the user continued, approval review responded again and an explicitly approved retry succeeded. Rebuilt debug, hardware-free idle Monitor1, Regular layout, private1000×760 Xvfb/Mesa software OpenGL,3-second warmup and5-second observation: **3.60% of one core /173.63MiB RSS**, versus previous **4.00% /173.41MiB** (−0.40 percentage points,+0.22MiB), essentially unchanged in short samples. Evidence: `analysis/external_repositories/fx_reference_gui_resources.json`.


## 2026-12-04 20:05 Africa/Tunis · Complete integrated AuraVerb

Analyze auraverb_finish.pcap including the operator's delayed Monitor1 unmute. All797 whole-config writes isolate Richness25, Time26, Room19 and Level27 after the earlier four controls; all689 returns establish index0=Monitor1,1=HP1,2=HP2,3=Monitor2, attenuation bits0..6 and mute bit7. Monitor1's unmute is the final return write at original frame57575. Two reopened config replies and one return reply match the final writes exactly. Saved offline analysis additionally compares1,640 independent TShark packets. Record original/cleaned identity and verified original backup; the58th capture is ZIP-only after exact-byte/CRC verification, with only its proven foreign-device prefix removed. Technical section36 records complete write/read recipes and limits. No additional capture is needed for these controls.

Add typed configuration and return states, preserve selector/density/companions, and coalesce complete configs and individual returns. Startup/Refresh now requires14 read-only queries: existing12 plus config0a/0 and returns17/0. Missing state never becomes a writable default. The simulator and CLI JSON carry both fields. CLI `aura-param` and `aura-return` validate before device access, acquire a fresh baseline and edit only the named field/state; dry-run prints baseline queries only rather than inventing companions. GUI now exposes8 parameters/on-off and4 return levels/mutes, with visible slider rails and all rows fitting1000×760 below the32 send strips. A loaded96 attenuation is displayed as−∞ and never clamped/written during rendering; explicit fader edits use captured−90..0, and mute preserves loaded attenuation. Reverb Level raw1..100 uses the sibling-derived logarithmic display convention, not an independently calibrated physical gain curve. External changes require explicit Refresh; unsolicited parameter/return echo is unestablished. No real device was opened.

Todo now defers insert FX to the second development phase and replaces the excessive five-capture ClearQ campaign with existing-evidence-first work and, only if needed, one targeted recording. AuraVerb capture/implementation tasks are checked off, with owner Linux functional validation retained. Other settings/meter/UX/OSC/Reaper work remains unfinished. No commit.

Validation: **154 workspace tests pass** (16 CLI,25 engine,25 capture,88 GUI), workspace Clippy with warnings denied, formatting, Python compilation and debug build. Golden comparisons reproduce every1,486 complete config/return write plus reopened final state; simulated roundtrips preserve density, unrelated states and independent return values. GUI read-only tests include config/returns and96 sentinel; CLI tests confirm invalid edits fail before opening a device and dry-run sends only14 queries. All58 stored archives verify. Native private preview confirms all parameter and return controls fit and have visible tracks.

Resources: rebuilt debug, hardware-free `--dry-run`, Regular layout, private1000×760 Xvfb/Mesa software OpenGL, pointer away,3-second warmup and5-second observations. Fresh idle Monitor1 **3.80% of one core /173.02MiB RSS**, versus preceding **3.60% /173.63MiB** (+0.20 points,−0.61MiB). AuraVerb after navigation **5.00% /175.41MiB**, versus the prior tab baseline **5.00% /174.98MiB** (same CPU,+0.43MiB), essentially stable in short samples. Evidence: `analysis/auraverb/finish_gui_resources.json`.


## 2026-12-04 20:55 Africa/Tunis · AuraVerb controls and shared Matrix navigator

Owner testing corrects the earlier send-pan inference: D8 exposes no AuraVerb send panning, and changing our former pan dial had an unknown effect. Remove it from GUI/CLI and carry the complete companion byte opaquely through engine decoding, writes and simulated readback. Level changes preserve it exactly; CLI now reads a fresh baseline before `aura-send SLOT LEVEL_DB`, with dry-run baseline queries only. All419 golden send writes still reproduce byte-for-byte, without asserting the companion's meaning. Update Technical's reconstruction recipe and distinguish historical capture labels from verified controls.

Fix Reverb Level dB text entry with the inverse amplitude transform, rejecting nonfinite inputs. Use8 large86px parameter knobs in one scrollable row so all four aligned horizontal return faders/red mute buttons remain visible at1000×760. Replace32 send pan/fader pairs with smaller level knobs. A saved Show AuraVerb send option adds shared send knobs above PAN in all four mixes. Add the shared32 sends as the last Matrix row, leaving AuraVerb meters for later. Extract the existing strip navigator into one common widget for mixes/Matrix, remove Matrix's eight-channel jump buttons, and retain wheel/drag/click navigation, input meters and quiet hover coloring. Rendering and navigation emit no settings.

The archived Discrete4 `reverb-catalog.js` already has101 `displays.room` labels.0→4/2/2,1..3→5/3/2,4..5→6/3/2 match the owner;100→46/25/18. Inspection of pinned `reverb-panel.js` confirms the sibling reads this lookup. No user transcription is needed. This is display metadata; Room Size still uses the captured0..100 USB value. No new meter mapping or physical calibration is claimed.

Validation: **158 workspace tests pass** (16 CLI,25 engine,25 capture,92 GUI), workspace Clippy with warnings denied, formatting, debug build and whitespace checks. New tests cover dB text conversion (including0dB→25), unknown companion preservation across allu8 values used by the fixtures, shared send state, optional controls above PAN in all four mixes, saved preferences and Matrix navigation without writes. All58 cleaned capture archives and114 offline reference files verify; AuraVerb analysis reproduces all1,486 config/return writes, reopened state and1,640 independent packets. Native private preview confirms all return rows, saved checkbox behavior and Matrix input32 navigation. Hardware audio behavior remains for the owner to verify.

Resources: rebuilt debug, hardware-free `--dry-run`, Regular layout, private1000×760 Xvfb/Mesa software OpenGL, pointer away,3-second warmup and5-second idle observations. Monitor1 **4.00% of one core /172.89MiB RSS**, versus preceding **3.80% /173.02MiB** (+0.20 percentage points,−0.13MiB). AuraVerb **4.80% /170.35MiB**, versus **5.00% /175.41MiB** (−0.20 points,−5.06MiB). CPU is essentially unchanged in these short samples; fewer send widgets and compact parameter layout are consistent with the lower tab RSS, without implying an exact causal allocation count. Evidence: `analysis/auraverb/polish_gui_resources.json`.


## 2026-12-04 21:04 Africa/Tunis · Matrix AuraVerb return column

Append a33rd Matrix column labelled AuraVerb Return after input32, with one independent level/mute cell for each of the four mixes. The cells share AuraPanel return state with the AuraVerb tab and use the existing verified return commands; no pan/solo control or reverb feedback cell is offered. Click toggles mute, drag/wheel edits level, and rendering the loaded−96 sentinel never writes a clamped−90 value. Missing or disconnected state stays disabled. The shared navigator accepts an extra RV tile only in Matrix, skips its unimplemented meter, and retains32 input tiles in ordinary mixes. No new USB decoding or hardware access.

Validation: **160 workspace tests pass** (16 CLI,25 engine,25 capture,94 GUI), Clippy with warnings denied, formatting and debug build. New interaction tests cover silence preservation on rendering/mute, explicit level edits, disabled controls and the actual Matrix column's Monitor2 edit emitting return index3 while preserving other mixes. Existing mix navigator tests still pass. Todo's outstanding hardware validation and room-dimension display work remain open.

Resources: rebuilt debug, hardware-free `--dry-run`, Regular layout with optional mix-send knobs off, private1000×760 Xvfb/Mesa software OpenGL, pointer away,3-second warmup and5-second idle observations. Fresh Monitor1 **3.80% of one core /172.55MiB RSS**, versus the matching preceding **4.00% /172.89MiB** (−0.20 percentage points,−0.34MiB), essentially stable. Matrix at its final columns including returns **5.20% /174.14MiB** is a baseline for this33-column/five-row workload; older Matrix samples had different rows, visible columns and meter workload, so they do not establish a direct regression comparison. Native screenshot confirms the four return cells follow32, lack pan, and are reachable throughRV. Evidence: `analysis/auraverb/matrix_returns_gui_resources.json`.


## 2026-12-04 21:14 Africa/Tunis · Matrix hover controls and Room Size wireframe

Add12px redM/yellowS switches above hovered Matrix mix cells. Their hover region includes the controls, inactive flags are dim, and each click changes only its flag while preserving volume/pan and the other flag. Directly muted cells keep the strong red tint, soloed cells yellow, and cells excluded by another solo gain a lighter red fill, scoped to their own mix. Existing body click/right-click and level/pan gestures remain. A return's hover controls expose mute only, matching its existing command; sends do not gain unsupported M/S flags. No new USB mapping or hardware access.

Add a small proportional isometric twelve-edge room to the right of Reverb Level in the parameter scroller, with three labels on edges sharing one corner. Compile all101 stock room triples into a small Rust lookup, retaining pinned source provenance and the complete MIT license. Readback and local Room Size changes immediately select its dimensions. Fit the drawing to its112px panel while preserving relative dimensions; use no inferred unit or acoustic scale. Parameter dials adapt72–86px so all eight plus the diagram fit the usual1000×760 window; narrower widths retain horizontal scrolling. The raw Room Size editor remains. All101 triples are verified against the immutable archived JS catalog; the app never executes that JS. Mark the room-display Todo complete while preserving outstanding hardware/USB/FX tasks.

Validation: **165 workspace tests pass** (16 CLI,25 engine,25 capture,99 GUI), Clippy with warnings denied, formatting and debug build. New tests exercise both hover buttons through repeated on/off clicks, flag/level/pan preservation and disabled behavior; distinguish direct mute, solo exclusion and solo fills; verify the complete room lookup and twelve-edge/three-label geometry at minimum/maximum settings; ensure the diagram and Reverb Level fit side by side at the regular window width without writes. Existing rendering tests still produce no USB writes.

Resources: rebuilt debug, hardware-free `--dry-run`, Regular layout with optional mix-send knobs off, private1000×760 Xvfb/Mesa software OpenGL, pointer away,3-second warmup and5-second idle samples. Monitor1 **3.80% of one core /172.41MiB RSS**, versus preceding **3.80% /172.55MiB** (same CPU,−0.14MiB). Matrix at its final columns **5.20% /174.39MiB**, versus matching **5.20% /174.14MiB** (same CPU,+0.25MiB), essentially unchanged. AuraVerb with the visible room drawing **4.80% /169.89MiB** is a baseline for the new diagram/adaptive-dial workload; the earlier tab was4.80%/170.35MiB with larger dials and no drawing, so identical CPU alone does not isolate its cost. Native preview confirms yellow solo/red mute/pale-red peers and reachable dim hover squares; all eight knobs, the labelled room and four returns fit without scrolling at1000×760. Evidence: `analysis/auraverb/matrix_switches_room_gui_resources.json`.


## 2026-12-04 21:20 Africa/Tunis · Horizontal channel-style return faders

Replace AuraVerb's generic return sliders with `HorizontalVolumeFader`, using the same drawing and interaction implementation as vertical mixer faders. A shared coordinate transform rotates the track, ticks, shadow, cap highlights, grooves and center line by90degrees; left is minimum and right is0dB. Both orientations read the selected layout's cap/track dimensions. Dragging retains the cap grab offset, perpendicular motion cannot alter level, and track click/wheel/keyboard behavior remains shared. Tighten AuraVerb vertical spacing and the return grid spacing to accommodate real caps while preserving the aligned labels/readouts/red mute buttons. The−96 readback sentinel is still retained until explicit editing; no USB protocol or command changes.

Validation: **166 workspace tests pass** (16 CLI,25 engine,25 capture,100 GUI), Clippy with warnings denied, formatting and debug build. The new test checks exact rotated cap dimensions, quiet initial rendering, off-center dragging, perpendicular movement, release and disabled behavior for all three layout profiles. Existing vertical fader and AuraVerb write-free rendering tests remain green. Todo was reviewed; pending device/FX work remains unchanged.

Resources: rebuilt debug, hardware-free `--dry-run`, Regular layout with optional mix-send knobs off, private1000×760 Xvfb/Mesa software OpenGL, pointer away,3-second warmup and5-second idle observations. Monitor1 **4.00% of one core /173.02MiB RSS**, versus preceding **3.80% /172.41MiB** (+0.20 percentage points,+0.61MiB). Matrix final columns **5.00% /174.71MiB**, versus **5.20% /174.39MiB** (−0.20 points,+0.32MiB). AuraVerb **5.20% /171.21MiB**, versus **4.80% /169.89MiB** (+0.40 points,+1.32MiB); the additional track/cap drawing is consistent with the modest increase, but short samples do not isolate the exact cost. Native preview confirms all four real caps/tracks, aligned labels/readouts/mute buttons and the parameters/room drawing remain visible at1000×760. Evidence: `analysis/auraverb/horizontal_faders_gui_resources.json`.


## 2026-12-04 21:23 Africa/Tunis · Shared channel/return mute styling

AuraVerb return mutes now call the same `switch_button` renderer as mixer channel mutes, rather than a separate outlined button. This shares inactive tint, active red fill, text, border, selected state and Condensed/Regular/Comfortable sizing. Return toggle behavior and preserved attenuation are unchanged; no protocol changes or hardware access. Remove the leftover generic-slider inactive fill override.

Validation: all100 GUI tests pass, including existing mute/disabled/rendering checks; workspace Clippy with warnings denied, formatting and debug build pass. No new tests were added for this style reuse. Todo was reviewed; unfinished work remains unchanged.

Resources: rebuilt debug, hardware-free `--dry-run`, Regular layout, private1000×760 Xvfb/Mesa software OpenGL, pointer away,3-second warmup and5-second idle observations. Monitor1 **3.80% of one core /173.30MiB RSS**, versus **4.00% /173.02MiB** (−0.20 percentage points,+0.28MiB). Matrix final columns **5.00% /174.89MiB**, versus **5.00% /174.71MiB** (same CPU,+0.18MiB). AuraVerb **5.00% /171.21MiB**, versus **5.20% /171.21MiB** (−0.20 points,same RSS), essentially unchanged in these short samples. Native preview confirms all four buttons now match the inactive channel style and all rows still fit. Evidence: `analysis/auraverb/mute_style_gui_resources.json`.


## 2026-12-04 21:35 Africa/Tunis · Centered AuraVerb toggle/parameters and compact metered sends

Replace the enable checkbox with a44×28 sliding toggle left of Color and center the full toggle/eight-knob/room group. Parameter dials adapt64–86px; narrow windows can scroll the row. Give AuraVerb independent density metrics: Condensed34px strips/28px send knobs, Regular38/32, Comfortable44/38, with small padding/gaps. Compact source selectors cap their width to available space, retaining the original menus and scroll behavior. Ordinary mixer strip dimensions remain unchanged. In the1000×760 Regular preview,17 send strips are visible across the space that previously showed about10.

Add a7px-high horizontal meter below each send, as wide as its knob. Reuse the known shared input tap from the main window's freshness-filtered meter snapshot; never infer post-send level by multiplying gain. Segment scale/colors, clip counts, oscillator exclusions and resets are shared with the existing meters. No new USB queries or meter decode assumptions. Unknown/stale readings show inactive segments; repainting cannot accumulate clip counts or write settings. A click clears only that input's existing latch. Dedicated AuraVerb aggregate IN/OUT meters remain undecoded.

Validation: **169 workspace tests pass** (16 CLI,25 engine,25 capture,103 GUI), Clippy with warnings denied, formatting and debug build. New tests verify whole-config enable edits preserve all other bytes, disabled toggle safety, narrower strip visibility in all profiles, actual input2 segment placement, unknown-meter darkness, centered wide-window geometry and shared latch/reset behavior. Extend the app's live-meter freshness/read-only test to AuraVerb. Existing source-selector, mixer and render-without-write tests remain green. Todo preserves unfinished device/FX tasks.

Resources: rebuilt debug, hardware-free `--dry-run`, Regular layout, private1000×760 Xvfb/Mesa software OpenGL, pointer away,3-second warmup and5-second idle observations. Monitor1 **4.60% of one core /172.28MiB RSS**, versus preceding **3.80% /173.30MiB** (+0.80 percentage points,−1.02MiB). Matrix final columns **5.60% /174.37MiB**, versus **5.00% /174.89MiB** (+0.60 points,−0.52MiB). AuraVerb **6.40% /173.29MiB**, versus **5.00% /171.21MiB** (+1.40 points,+2.08MiB). The updated tab draws more visible send knobs plus segmented meters; increases in the unchanged views also indicate variation in these short software-rendered samples, so the exact feature cost is not isolated. Native preview confirms the compact strips/meters, toggle and complete centered parameter/return layout. Evidence: `analysis/auraverb/compact_sends_gui_resources.json`.


## 2026-12-04 21:36 Africa/Tunis · Shared alternating channel backgrounds

AuraVerb send strips now use the same alternating theme-aware fill as mixer strips. Move the existing colour calculation into `layout::strip_fill` and call it from both views so future stripe tweaks remain consistent. This is a visual change; dimensions, input meters, controls and USB commands are unchanged. The7 existing AuraVerb interaction/rendering tests pass; workspace Clippy with warnings denied, formatting and debug build pass. Todo was reviewed and unfinished work remains unchanged.

Resources: rebuilt debug, hardware-free `--dry-run`, Regular layout, private1000×760 Xvfb/Mesa software OpenGL, pointer away,3-second warmup and5-second idle observations. Monitor1 **4.60% of one core /173.40MiB RSS**, versus preceding **4.60% /172.28MiB** (same CPU,+1.12MiB). Matrix final columns **6.00% /174.79MiB**, versus **5.60% /174.37MiB** (+0.40 percentage points,+0.42MiB). AuraVerb **6.40% /173.36MiB**, versus **6.40% /173.29MiB** (same CPU,+0.07MiB), essentially unchanged in these short samples. Native preview confirms alternating channel backgrounds and the compact layout. Evidence: `analysis/auraverb/striped_sends_gui_resources.json`.


## 2026-12-04 21:44 Africa/Tunis · Border-only Matrix solo exclusion and reusable controls

Correct Matrix cells excluded by another solo to use only the same2px red border as monitor mute buttons. Remove the pale-red cell fill and red/faded volume indicator for excluded peers; real mute/solo flags still produce red/yellow fills. Exclusion stays local to its mix and never changes a peer's mute flag.

Extract standard mute/solo UI into a native reusable egui `ChannelButton` widget in `channel_controls.rs`, with typed `ChannelSwitch` and explicit on/solo-excluded/empty properties. Move Matrix's compact hover variant into the same module and share semantic colours and the `solo_border`/`solo_excluded` policy. Mixer and AuraVerb use the standard widget; Matrix uses the compact widget and shared border helper. No USB changes or hardware access.

For future GUI work, reuse these building blocks instead of copying view-specific appearance/behaviour: `channel_controls` for M/S, `layout::strip_fill` for strip backgrounds, `volume_fader` for either fader orientation, and `meter` for scales/colours/latches. Component presentation may adapt to the available space while semantic state and styling rules stay shared. This is the Rust/egui equivalent of reusing a component with explicit props.

Validation: **169 workspace tests pass** (16 CLI,25 engine,25 capture,103 GUI), Clippy with warnings denied, formatting and debug build. Replace the former pale-red-fill expectation with a regression comparing every painted rectangle's fill/geometry for neutral versus excluded cells: all fills, including level and pan indicators, are identical; only the border differs and equals the shared monitor stroke. Existing monitor offscreen-solo, hover-button, mute/solo preservation and AuraVerb rendering tests remain green. Todo was reviewed; pending USB/FX/hardware tasks remain unchanged.

Resources: rebuilt debug, hardware-free `--dry-run`, Regular layout, private1000×760 Xvfb/Mesa software OpenGL, pointer away,3-second warmup and5-second idle observations. Monitor1 **4.00% of one core /173.99MiB RSS**, versus preceding **4.60% /173.40MiB** (−0.60 percentage points,+0.59MiB). Matrix final columns **5.20% /175.55MiB**, versus **6.00% /174.79MiB** (−0.80 points,+0.76MiB). AuraVerb **5.60% /174.25MiB**, versus **6.40% /173.36MiB** (−0.80 points,+0.89MiB). These short samples remain similar overall; they do not isolate a component-extraction performance effect. Native preview confirms neutral peer fills/red outlines, preserved red/yellow explicit flags and unchanged other mix rows. Evidence: `analysis/matrix/solo_border_gui_resources.json`.


## 2026-12-04 21:55 Africa/Tunis · Fixed room origin/scale and centered return controls

Fix the room renderer's previous per-preset autofit: normalizing each cuboid independently could make a smaller room look larger. Use one projection scale based on the largest archived46/25/18 room and keep vertex3, the common front lower corner, fixed. All rooms retain that same origin and axis directions. Their axis endpoints now grow linearly and independently with their labelled dimensions, including the small4/2/2 room and repeated lookup values. Preserve device/readback Room Size; no initialization write or inferred units. Space labels so the small wireframe remains legible.

Extract `layout::centered_row` for the parameter and return groups. Add8px after the enable-toggle column, include it in parameter sizing, and center return rows with fixed name/readout/button columns plus a flexible fader. Explicitly size the grid columns and left-align names so centering follows actual controls rather than variable text extents or implicit minimum widths. Narrow windows retain horizontal scrolling. No USB or meter changes.

Validation: **171 workspace tests pass** (16 CLI,25 engine,25 capture,105 GUI), Clippy with warnings denied, formatting and debug build. The new geometry regression covers all101 room values with a fixed corner, common unit scale and monotonic edge growth, plus independent changes to each dimension. Layout tests check all four return rows align and center across all three profiles at768/1100px widths, verify the gap, and assert rendering queues no writes. Existing lookup, twelve-edge/three-label, mute/solo and meter tests remain green. Todo was reviewed; unfinished hardware/FX/USB work remains unchanged.

Resources: rebuilt debug, hardware-free `--dry-run`, Regular layout, private1000×760 Xvfb/Mesa software OpenGL, pointer away,3-second warmup and5-second idle observations before changing preview room values. Monitor1 **3.80% of one core /172.88MiB RSS**, versus preceding **4.00% /173.99MiB** (−0.20 percentage points,−1.11MiB). Matrix final columns **5.00% /174.68MiB**, versus **5.20% /175.55MiB** (−0.20 points,−0.87MiB). AuraVerb **5.20% /172.78MiB**, versus **5.60% /174.25MiB** (−0.40 points,−1.47MiB). Essentially similar in short software-rendered samples; no exact optimization claim. Native preview confirms the toggle gap and both centered groups. Evidence: `analysis/auraverb/centered_room_scale_gui_resources.json`.

A separate private preview verifies the actual Room Size knob at0 and100: labels4/2/2 and46/25/18 respectively, with a tiny minimum wireframe expanding from the same front lower corner to the maximum room. The three labels remain legible and both control groups remain centered. These synthetic UI edits were made only after the resource observation and never touched hardware.


## 2026-12-04 22:25 Africa/Tunis · Adaptive one/two-row AuraVerb sends

Use two rows of16 (1–16,17–32) when all32 cannot fit across and the available height can hold both rows, parameters and all four return controls. Keep one row when all32 fit or height is limited. Cache measured strip/control heights for the current layout, viewport width and pixel scale; start conservatively, reserve a safety margin/scrollbar allowance, and request a settling repaint if fresh measurements change the decision. The measurement cache is UI geometry only, not device state or a saved preference.

Extract the send strip into one reusable `SendStrip` egui widget, shared by both row arrangements. Use absolute slot IDs in globally scoped child UIs so controls can move rows without losing keyboard focus or changing command targets. Reuse `AuraMetrics::row_width` and `layout::centered_row` for common sizing/centering; narrow layouts share horizontal scrolling across both rows. Source selection, send companion bytes, live meters and clip identities remain indexed1–32. No engine, USB or default-state changes.

Validation: **173 workspace tests pass** (16 CLI,25 engine,25 capture,107 GUI), Clippy with warnings denied, formatting and debug build. New resize tests cover short/tall/wide windows and all three profiles, exactly16 knobs per row, visible lower controls, unchanged device state and zero writes. A focused channel17 control survives reflow and its next key edit emits only the correct slot17 command with its opaque companion preserved; channel32's measured meter stays under channel32 in row2. Existing source, meter, room and centered-layout checks remain green. Todo was reviewed; pending USB/FX/hardware work remains unchanged.

Resources: rebuilt debug, hardware-free `--dry-run`, Regular layout, private1000×760 Xvfb/Mesa software OpenGL, pointer away,3-second warmup and5-second idle observations. Monitor1 **3.80% of one core /173.11MiB RSS**, versus preceding **3.80% /172.88MiB** (same CPU,+0.23MiB). Matrix final columns **5.00% /174.96MiB**, versus **5.00% /174.68MiB** (same CPU,+0.28MiB). AuraVerb's short-window single row **5.20% /173.61MiB**, versus **5.20% /172.78MiB** (same CPU,+0.83MiB), essentially unchanged in these short samples. Evidence: `analysis/auraverb/adaptive_sends_gui_resources.json`.

A separate private1800×1050 Xvfb/Mesa preview resizes the app to1000×980: native inspection confirms exactly1–16 above17–32, centered with all eight parameters and four returns visible. At1800×980 all32 fit in one centered row. The1000×980 two-row case measures **6.40% of one core /179.13MiB RSS** after3-second warmup and5-second idle observation: a new workload baseline because both the framebuffer and visible send count differ from the short-window case. Evidence: `analysis/auraverb/two_row_sends_gui_resources.json`. No real device was accessed.


## 2026-12-04 23:30 Africa/Tunis · Component presets and shared rotaries

Update the project skill with the component-first design rule: use central Small/Medium/Large presets, compose named widgets in views, and reuse artwork/interaction instead of making local copies. Condensed/Regular/Comfortable select those defaults; prominent preamp/output controls explicitly use Large and compact AuraVerb send/source controls use Small. The skill validates successfully.

`components.rs` owns presets for switches, labels, source glyphs/numbers, faders/meters, room viewports and semantic pink. `rotary.rs` is the single renderer and interaction path for pan, sends, gain/output levels and reverb parameters. Simple mode branches choose labels, units and reset behaviour. Arc origin, size, optional colour override/theme default, known/enabled state and common opacity/saturation are explicit props. No label-formatting framework. Pan and send at the same size share geometry; pan starts at zero and sends at the minimum. Preserve drag/Shift/wheel/keyboard, accessibility, unknown raw values and write-free rendering.

`channel_controls::ChannelButton` now also renders Matrix hover switches at Small16×14; the wrapper no longer paints a separate mini variant. M/S pairs top-align for every layout/pixel scale, and inactive Solo borders use0.20 colour strength. Condensed source glyphs are12px with10px numbers; AuraVerb explicitly uses those Small glyphs in every density. All preamp input glyphs, including the guitar, scale from the same size choice. Comfortable strip width92 accommodates the shared Large86px rotary. With optional REV controls in a short window, its strip area can scroll vertically to retain usable fader travel.

Optional mix sends are labelled REV with a little vertical separation, using bright RGB255/35/176 pink shared with AuraVerb send knobs/labels and Matrix send bars/row labels. The room has no heading, an8px gap after Reverb Level, twice the former fixed projection scale and preset viewports176×148/200×164/224×180. It keeps the same corner and scale for every catalogued room; dimensions grow independently. Parameter captions wrap and center without justified letter spacing.

Validation: **176 workspace tests pass** (16 CLI,25 engine,25 capture,110 GUI); final GUI suite repeated after icon scaling, workspace Clippy with warnings denied, formatting, diff whitespace checks and skill validation pass. New coverage compares Pan/Send body geometry and distinct arcs/labels across all three sizes, theme/colour overrides, opacity/saturation/unknown-value preservation and M/S alignment at multiple pixel scales. Existing coverage checks gestures, Matrix hover edits, resize/focus continuity, adaptive send rows and zero writes from rendering. Native hardware-free previews inspect the narrow, tall two-row and wide one-row AuraVerb arrangements; Room Size0 and100 show4/2/2 and46/25/18 with the same origin and no clipping. No device opened or protocol changed.

Resource measurements: debug `--dry-run`, Regular, private Xvfb/Mesa software OpenGL, pointer away,3-second warmup and5-second idle observations. Like-for-like comparison against the preceding adaptive-send previews:

| View / app size | CPU, one core | Final RSS | Previous CPU / RSS | Change |
| --- | --- | --- | --- | --- |
| Monitor1 /1000×760 | 4.20% | 171.91MiB |3.80% /173.11MiB |+0.40 points,−1.20MiB |
| Matrix final columns /1000×760 | 5.20% | 173.57MiB |5.00% /174.96MiB |+0.20 points,−1.39MiB |
| AuraVerb single row /1000×760 | 5.00% | 171.54MiB |5.20% /173.61MiB |−0.20 points,−2.06MiB |
| AuraVerb two rows /1000×980 | 6.20% | 171.10MiB |6.40% /179.13MiB |−0.20 points,−8.03MiB |

Overall CPU remains similar in short software-rendered samples. Tall-view RSS falls from177.05 to171.10MiB during the observation, so the lower final RSS does not establish a steady-state saving or a specific refactoring optimization. Evidence: `analysis/auraverb/shared_components_gui_resources.json` and `shared_components_tall_gui_resources.json`.


## 2026-12-04 23:54 Africa/Tunis · Compact mix returns and Matrix channels

Append a pink REV return strip after channel32 in every mix, with the same channel fader and Mute component and alignment as input strips. It edits the existing AuraPanel return state used by AuraVerb and Matrix, preserving other mixes and loaded attenuation96 until a deliberate fader change. No pan/solo/source or unverified return meter. Bypassing AuraVerb dims its parameter labels, knobs, editors and room to40% while retaining editability; the toggle, sends and returns remain usable normally.

Reduce mix strip content widths by6px to32/54/86; fit shared Small/Medium M/S pairs with14/25px button widths. Source selector minimum now28px. Matrix boxes use central48×32px geometry (−4px width) and58px column pitch (−6px), with shared alternating channel stripes. Replace tall header meters with the same48×7px MiniLevelMeter used for AuraVerb sends; generalize its descriptive text to the shared pre-fader/send tap. Keep the existing status data, scale, clip identity and reset behavior. Matrix header height90 avoids leaving a tall-meter gap.

The shared navigator disappears and clears old offset when the full row fits, allowing0.5px rounding tolerance. Mixes reserve its height only when needed; the return has an RV tile when navigation is needed. Matrix hover controls remain with the press-origin cell during a held gesture, including presses on its own M/S area; moving across another box no longer exposes its switches. Normal hover resumes after release.

Validation: **180 workspace tests pass** (16 CLI,25 engine,25 capture,114 GUI), Clippy with warnings denied, formatting and whitespace checks. Added regression tests for dimmed yet editable bypassed parameters with zero render writes, per-mix return Mute/sentinel preservation, navigator fit/overflow/offset transitions and drag crossing another Matrix cell. Existing interaction and independent meter/state tests remain green. Native debug hardware-free previews verify aligned final return strips, horizontal Matrix meters/stripes, off-state dimming and full-row navigation hiding at2400×980, with every input and return visible. No hardware or USB protocol change.

Resource check: rebuilt debug `--dry-run`, Regular, private1000×760 Xvfb/Mesa software OpenGL, pointer away,3-second warmup and5-second idle samples; no tests run during the successful measurement.

| View | CPU, one core | RSS | Previous shared-component preview |
| --- | --- | --- | --- |
| Monitor1 |4.20% |173.05MiB |4.20% /171.91MiB (same CPU,+1.14MiB) |
| Matrix final columns |5.20% |174.20MiB |5.20% /173.57MiB (same CPU,+0.62MiB) |
| AuraVerb enabled |4.80% |171.39MiB |5.00% /171.54MiB (−0.20 points,−0.15MiB) |

Use is essentially stable in short software-rendered samples. Matrix/input widths and the visible strip count changed, so those samples compare total view cost rather than isolate a component's rendering cost. Evidence: `analysis/auraverb/compact_return_strips_gui_resources.json`.


## 2026-12-05 00:15 Africa/Tunis · Meter explorer for unknown signal identification

Add the public Meters tab beside AuraVerb, preserving the preamp header and output sidebar. Label the eight physical preamps, their eight observed73[192..199] copies,32 shared logical inputs and four stereo buses. Known tiles reuse LevelMeter, normal scales, freshness, preamp threshold and shared clip reset. Small/Medium/Large tile sizes are centralized; this overview uses Small.

A lower horizontal row exposes452 stable candidate-byte IDs and raw0–255 bars/readouts. IDs1–68 map73[124..191],69–148 map73[240..319],149–452 map83[16..319]. Jump to scrolls directly to an ID; tooltips give family, zero-based offset and decimal/hex raw value. Constant bytes and possible padding/flags stay in the index, so activity does not renumber it. Unknown scales, tap positions, clip flags and FX identities remain unassigned. Raw bars grow with byte magnitude; attenuation-style bytes can move opposite to loudness.

The engine exports RawMeterFrame and the stable address index independently of the GUI. Its parser validates existing320-byte cyclic73/83 headers and preserves all304 payload bytes. MeteredTransport now retains both families on every real read, including query interleaving. MeterFeed keeps only the latest frame per family and independently expires each after500ms; disconnect, refresh and initialization clearing remove both. Known clip accounting is unchanged and runs only once for73; neither raw zeroes nor displayed mirrors count additional clips.83 can request throttled redraws even without a73 update. No USB writes, subscription, new query or preview meter fabrication.

The unknown row lays out/draws only visible tiles, retaining the full scroll extent and stable IDs. A Jump to an offscreen candidate works without building all452 widgets. Preview raw streams remain unavailable; real data waits for a fresh device report.

Validation: **186 workspace tests pass** (16 CLI,27 engine,25 capture,118 GUI), workspace Clippy with warnings denied, formatting and whitespace checks. Tests cover complete address boundaries/uniqueness, exact raw payload retention, malformed headers, independent family expiry/clearing, raw-zero clip exclusion,83 delivery through the live worker, bounded repainting, labelled known values, read-only tab switching and Jump to452 with bounded visible drawing. Native1000×760 inspection confirms the compact known groups, all32 input labels, bottom unknown row, jump editor, inactive bars and unavailable-stream indications. No hardware accessed.

Resources: rebuilt debug `--dry-run`, Regular, private1000×760 Xvfb/Mesa software OpenGL, pointer away,3-second warmup and5-second idle observations. Monitor1 **4.00% of one core /173.27MiB RSS**, versus preceding compact-return preview **4.20% /173.05MiB** (−0.20 percentage points,+0.22MiB), essentially stable. Meters tab **4.60% /175.00MiB** is a new workload baseline; the extra known/unknown bars explain more visible drawing, but this short comparison does not isolate its exact cost. Raw73/83 streams are unavailable in this hardware-free preview, so live changing-candidate cost is not measured. Evidence: `analysis/meters/explorer_gui_resources.json`.


## 2026-12-05 00:21 Africa/Tunis · Unknown meters fill available height

Reflow unknown candidates into as many complete Small86px tile rows as the remaining visible height permits, with4px gaps and a scrollbar allowance. Measure the remaining region from the page viewport, after the known groups and unknown toolbar. Balance candidate columns across those rows in numeric order and scroll all rows together horizontally. Keep byte IDs and per-tile widget IDs independent of position; only visible columns are rendered. Jump to resolves the target's current row and column after each reflow.

Validation: **187 workspace tests pass** (16 CLI,27 engine,25 capture,119 GUI); repeated the three focused explorer tests after compact spacing. Checks cover1/3/6/1-row resize transitions, unique unchanged candidate IDs and Jump to452 with its raw value through short/tall transitions. Clippy, formatting and whitespace checks pass. Native1000×980 preview confirms four complete rows;1000×760 retains one, and1800×980 preserves the four-row layout.

Resource observations: rebuilt debug, hardware-free `--dry-run`, Regular, private Xvfb/Mesa software OpenGL, pointer away,3-second warmup and5-second idle samples. Matching1000×760 Monitor1 **4.00% of one core /173.46MiB RSS**, versus **4.00% /173.27MiB** (same CPU,+0.19MiB). Short Meters view **4.40% /180.84MiB**, versus **4.60% /175.00MiB** (−0.20 points,+5.84MiB). The1000×980 four-row view on a private1800×1050 display measures **6.40% /176.79MiB**: a new workload baseline for the larger framebuffer and more visible bars. Its lower RSS despite more drawing illustrates allocator/renderer variation; these short samples do not isolate an exact feature cost. Raw device streams remain unavailable in preview. Evidence: `analysis/meters/explorer_adaptive_gui_resources.json` and `explorer_tall_gui_resources.json`.


## 2026-12-05 00:49 Africa/Tunis · Windows observation and unknown status variables

Port platform boundaries without replacing the Linux hidraw transport: Linux-only rustix/flock/sysfs stay behind cfg, Windows uses hidapi2.6.7 `windows-native`, and Windows peer notifications are inactive because its hardware path is read-only. Enable wgpu DX12 alongside Vulkan/GL and persist Windows preferences via LOCALAPPDATA. A native PowerShell build script and Windows CI workflow produce GUI/CLI executables. Windows capture fixtures use `python`; Linux continues using `python3`. The workflow has not been pushed/run here.

The dedicated observer worker opens shared HID input and reads cyclic reports without constructing/synchronizing an Engine, startup queries, mix polls or writes. Windows defaults to this mode; Linux selects `--observe`. Expose only Variables/Meters/local Settings, disable hardware edits and prevent the command queue from sending; the worker rejects direct Send requests and the Windows transport independently rejects writes. Preview uses the existing synthetic path and never opens hardware. Observe mode does not fabricate routing or state for query-only controls. Coexistence depends on the vendor console's access/share mode and remains untested against the physical Windows device.

The engine catalogue84 entries covers unknown portions of73[16..115], excluding decoded scalar fields and masking known bits in partial bytes; Technical section39 gives the exact masks. Variables shows#1…#84 with decimal/hex/binary, receive-time transition count, min/max and a one-second change highlight. Alternate i8/u16/u32 views on hover do not cross known fields/bits. Pause freezes local display only, Reset reseeds observations, Changed only filters without renumbering. Counters retain transitions between rendered frames; clear/reset and500ms freshness avoid substituting defaults or old current values. Existing Meter IDs remain unchanged.

Fix a discovered Grid layout inheritance bug: the shared variable card must explicitly use a vertical child UI, otherwise labels and numeric fields inherit horizontal layout and overlap. Shorten labels to#X, show the total84, and centralize card widths132/146/168 and readout fonts14/16/18 in ComponentSize. Native and Windows preview inspection confirms the fields stack and all four Regular cards fit per row.

Validation: **191 Linux workspace tests pass** (16 CLI,28 engine,25 capture,122 GUI), Clippy with warnings denied, formatting and whitespace checks. New tests cover84 stable unknown fields, scalar exclusions, partial-bit masks, neighboring-number guards, masked transition counts and brief excursions, filters/reset, zero write-readiness calls/vendor writes in passive connect/refresh/send/disconnect, and all three readout-card sizes/vertical geometry. Cross-check all Windows targets including tests with official Rust1.99.1 and Windows GNU std passes. Build real x86_64 Windows GUI/CLI binaries with LLVM-MinGW20261202; only OS DLL imports, no hidapi DLL. A private Wine prefix/Xvfb preview runs Windows CLI help (exit0) and the actual GUI, selecting Variables with readable# labels; no device was opened. Wine is a smoke test, not native Windows hardware validation. Portable artifacts live in ignored dist/windows and the ZIP.

Local cross-build tools and downloads are entirely in /tmp; the installed Arch Rust toolchain is unchanged. Official Rust compiler/stdlib are used together because the distro compiler cannot consume the official target's crate metadata even with matching source version. For LLVM-MinGW GNU linking, local libgcc_eh/libgcc aliases resolve to its static libunwind/compiler-rt; the packaged import list contains only Windows system DLLs. Native Windows MSVC builds do not use those local aliases.

Resource check: rebuilt Linux debug `--dry-run`, Regular, private1000×760 Xvfb/Mesa software OpenGL, pointer away,3-second warmup and5-second idle observation. Monitor1 **4.00% of one core /173.28MiB RSS**, versus preceding **4.00% /173.46MiB** (same CPU,−0.18MiB), stable. Corrected Variables tab **4.40% /175.53MiB** is a baseline for its four-column readout workload with unavailable raw device input. Live hardware observer and native Windows CPU/RAM are not measured here. Evidence: `analysis/variables/gui_resources.json`.


## 2026-12-05 08:52 Africa/Tunis · Owner-correlated meters and interface controls

Map original meter69 to AuraVerb mono input at73[240],71/72 to stereo output at73[242/243], keeping70 unknown. Reuse shared fresh meter widgets/latches in AuraVerb, the four mix return strips and Meters. No per-return attenuation is fabricated. Unknown candidates retain stable IDs with449 remaining; default-on checkbox hides their grid and Jump to is removed. Add background window dragging that preserves control gestures and wheel/scrollbar navigation. Inline TB/source follows Meters; Variables is adjacent to Settings, with a scrollable tab row when narrow.

Owner live correlations establish screen choice at73[112] and Talkback active08/sourceF0 at73[67]. Retain73#36 mask07 and73#37 fully unknown; retire#81 without renumbering. Screen SET49 bank0, TB source27 and momentary1F were sibling-derived, not D8-capture-verified. Owner subsequently confirms the TB button works but the source SET does not; this remains open, not silently promoted to a verified implementation. Local hold cleanup covers focus loss, disconnect, worker exit and orderly GUI shutdown, without releasing holds only observed from hardware. Windows Observe remains read-only.

Validation at that stage:196 Linux tests, Clippy, native preview, Windows cross-build/all-target checks and Wine CLI/GUI dry-run. Resource baseline: debug --dry-run, Regular, private1000×760 Xvfb/Mesa OpenGL, pointer away,3s warmup/5s idle samples: Monitor1 **4.20% of one core /170.66MiB RSS**; Variables **4.20% /172.67MiB**. Relative to preceding4.00%/173.28 and4.40%/175.53 respectively, CPU is within0.2 percentage points and memory a few MiB lower; short process/allocator variation is not a measured optimization. Evidence:analysis/variables/owner_mappings_gui_resources.json.

## 2026-12-05 08:52 Africa/Tunis · 0x73 and 0x83 numeric observations

Add engine family-aware UnknownField descriptors and a complete304-byte0x83 catalogue (bytes16–319, IDs83#1–304). Preserve the existing0x73 catalogue83 remaining fields, IDs73#1–84 with#81 retired. All packets therefore shows387 cards; a packet selector provides direct access to either family. The same unassigned83 bytes remain raw candidates in Meters; numeric display does not assign semantics. Full-width adjacent-byte interpretations stay within their family/payload and cannot cross known73 bits. No USB commands were added.

Receive-time statistics are independent for each family in fixed304-slot arrays. Pause snapshots both; Reset reseeds both; separate500ms expiry prevents one packet stream from making the other appear live. Narrow shared card presets from132/146/168px to104/116/132px, allowing six Regular columns instead of four at1000px. Header73#N/83#N identifies the packet; footer0x73[offset] & mask identifies the byte/unknown bits. Theme-accent mask digits mark partial knowledge; FF remains subdued.

Validation: **198 workspace tests pass** (16 CLI,30 engine,25 capture,127 GUI), Clippy with warnings denied, formatting and whitespace checks. Tests cover full83 payload boundaries/IDs and family separation, multi-byte boundary rejection, brief83 excursions, independent expiry/stats, family filtering, pause/reset and partial-mask colours, plus the three shared card sizes. Native preview verifies compact six-column cards and visible coloured masks; no hardware accessed.

Resources: rebuilt debug --dry-run, Regular, private1000×760 Xvfb/Mesa software OpenGL, pointer away,3s warmup and5s idle samples. Monitor1 **3.80% of one core /172.81MiB RSS**, compared with4.20%/170.66 (−0.40 percentage points,+2.15MiB). Variables All packets **4.40% /178.36MiB**, compared with4.20%/172.67 (+0.20 points,+5.69MiB). More cards and cached text increase memory; the short idle CPU samples remain similar. Live device-stream cost and native Windows resources are not measured. Evidence:analysis/variables/dual_family_gui_resources.json.

Windows follow-through: all Windows targets compile, refreshed GUI/CLI executables build, private Wine CLI help exits0 and GUI dry-run displays the new six-column387-field Variables view. Rebuilt portable ZIP passes CRC verification; artifact hashes/counts are in analysis/windows/build_validation.json. Device sharing and hardware input remain untested in this smoke check.


## 2026-12-05 08:56 Africa/Tunis · Highlight unknown-meter numeric changes

Keep one optional last-change timestamp per original candidate ID in the bounded MeterFeed. Compare incoming raw payloads before replacing each family’s latest frame, excluding retired known candidates. First observations establish a baseline; steady packets do not retrigger it. Track brief A→B→A excursions between renders and offscreen activity. The shared MeterTile accents only an available raw numeric readout for three seconds and schedules expiry; its ID, bar and background retain their normal colours. Known meters and missing values never flash. Clear timestamps with the connection’s raw frames; Variables reset remains independent. No USB exchange changes.

Validation: **200 workspace tests pass** (16 CLI,30 engine,25 capture,129 GUI), Clippy with warnings denied. New regressions cover both packet families, first/steady/known exclusions, offscreen-ready and brief transition tracking, reset/reconnect, exact timer expiry and numeric-only colour changes.

Resource check: rebuilt debug --dry-run, Regular, private1000×760 Xvfb/Mesa software OpenGL, pointer away,3s warmup and5s idle samples. Monitor1 **3.80% of one core /173.22MiB RSS**, versus preceding3.80%/172.81 (same CPU,+0.41MiB). Meters **3.60% /179.19MiB**, versus preceding3.80%/174.66 (−0.20 percentage points,+4.53MiB). CPU is similar; RSS fluctuated during this short process/renderer run, so this does not isolate the highlight tracker’s memory cost. No live changing-packet workload was measured. Evidence:analysis/meters/change_highlight_gui_resources.json.

Windows all-target compilation and GUI/CLI builds pass for this change; private Wine CLI help and GUI dry-run launch pass. The portable ZIP was refreshed and CRC-verified, with200-test metadata and new artifact hashes recorded in analysis/windows/build_validation.json.


## 2026-12-05 09:07 Africa/Tunis · Shared dark meter tracks and compact overview groups

Add one shared meter-track painter for vertical, horizontal, stereo and raw bars. Darken inactive segments and clip LEDs through shared colour functions; preserve active LED colours, data/calibration, thresholds and clip resets. Alternate channel backgrounds in known groups and unknown tiles using the mixers’ strip_fill. Extract the Settings legend/outline into a shared component with Small/Medium/Large padding/typography; Settings keeps its existing presentation, while meter blocks fit content and wrap in request order. A group wider than the viewport balances its channels into rows. Positioned tiles live in child UIs so their placement cannot rewind the outer flow cursor or overlap neighboring blocks.

Order: Preamps, Preamp mirrors, Mixer Inputs, Mix buses, Line Outs (soon), ADAT In (soon), ADAT Out, S/PDIF In (soon), S/PDIF Out (soon), AuraVerb. Future groups contain only unavailable meters. ADAT Out mirrors its bank06 source from a fresh preamp reading, or a known logical mixer input assigned to the exact same source; Mute reflects floor only with a fresh snapshot. Unknown sources remain empty. Existing source clip latches are reused and no output tap is claimed. Passive Observe has no routing-table queries and cannot synthesize these mirrors.

Validation: **202 workspace tests pass** (16 CLI,30 engine,25 capture,131 GUI), Clippy with warnings denied, formatting and whitespace checks. New checks cover compact block bounds/nonoverlap and wrapping at440/760/1400px, the specified group order/counts, empty future groups, duplicate ADAT routes, preamp/shared-input source matching, missing routing and unavailable data. Existing gain/mixer/AuraVerb/clip/reset tests cover the shared rendering change. Native dry-run inspection verifies global darker tracks and striped, non-stretched groups; no hardware accessed.

Resources: rebuilt debug --dry-run, Regular, private1000×760 Xvfb/Mesa software OpenGL, pointer away,3s warmup and5s idle samples. Monitor1 **4.00% of one core /174.41MiB RSS**, versus preceding3.80%/173.22 (+0.20 percentage points,+1.19MiB). Meters **3.80% /171.25MiB**, versus preceding3.60%/179.19 (+0.20 points,−7.94MiB). The overview’s visible workload changed from an unknown grid to wrapped known groups, so the memory difference does not isolate the shared-style cost; short CPU samples remain similar. Live input/ADAT behavior is unmeasured here. Evidence:analysis/meters/grouped_overview_gui_resources.json.

Final previews verify all group legends and wrapping at1000×980 and1800×980, including striped unknown rows. Windows all-target compilation and GUI/CLI builds pass; private Wine CLI help exits0 and the Meters GUI runs with the same compact groups and dark tracks in the light theme. Refreshed portable ZIP passes CRC verification;202-test metadata and artifact hashes are recorded in analysis/windows/build_validation.json.


## 2026-12-05 09:12 Africa/Tunis · Denser variable readout cards

Reduce Small/Medium/Large widths from104/116/132px to84/96/112px, padding from6px to4px and grid gaps from6px to4px. Keep readout fonts14/16/18 unchanged; move hex closer by using one separating space instead of three. Merge Changes and Min/Max into `Count N · minimum->maximum`, with —→— until observed. Existing family IDs, partial-mask colours, counters, range semantics, pause/reset and filtering are unchanged; no USB exchange changes.

Validation:202 workspace tests pass, Clippy with warnings denied, formatting and whitespace checks. Update the shared card regression to cover the longest0x83 address, three-digit decimal/hex and a full0→255 range in all three sizes, preserving vertical stacking and bounds. Windows all-target compilation and GUI/CLI builds pass.

Native inspection at1000×760 verifies seven Regular columns instead of six and five complete card rows instead of four, with unchanged readout font sizes. Statistics use ASCII `->` for the requested compact range notation. Resources: rebuilt debug --dry-run, Regular, private1000×760 Xvfb/Mesa software OpenGL, pointer away,3s warmup/5s idle samples. Monitor1 **3.80% of one core /173.76MiB RSS**, versus preceding4.00%/174.41 (−0.20 percentage points,−0.65MiB). Variables **3.60% /171.37MiB**, versus its previous comparable4.40%/178.36 (−0.80 points,−6.99MiB); these short runs do not isolate allocator/renderer variation from card simplification. No live changing-data workload measured. The auxiliary Meters sample has only1s warmup and is not used for this comparison. Evidence:analysis/variables/compact_statistics_gui_resources.json.

Windows follow-through: private Wine CLI help and GUI dry-run pass; the seven-column Variables view and compact ASCII range line are visually checked in the light theme. Refreshed portable ZIP passes CRC verification; artifact hashes and card widths are recorded in analysis/windows/build_validation.json.


## 2026-12-05 09:19 Africa/Tunis · Less-dark shared meter palette

Raise the shared track from RGB6/8/10 to14/17/20 and move inactive known LEDs/clip indicators and raw-bar segments toward a middle shade. All vertical, horizontal, stereo and candidate bars inherit the same track function. Active signal/clip colours, readings and layout stay unchanged. Existing meter regressions pass:29 targeted GUI tests, including clipping/reset, freshness, preamp cutoff and overview behavior. Native and Windows GUI builds pass. No USB exchange changes.

Resources: rebuilt debug --dry-run, Regular, private1000×760 Xvfb/Mesa software OpenGL, pointer away,3s warmup and5s idle samples per view. Monitor1 **4.20% of one core /173.03MiB RSS**, versus preceding3.80%/173.76 (+0.40 percentage points,−0.73MiB), similar within short-run variation. Meters **4.00% /170.68MiB** establishes a3s-warmup baseline; the earlier grouped overview’s3.80%/171.25 had only1s tab warmup and is not strictly comparable. Native inspection confirms lighter shared tracks/inactive segments. Evidence:analysis/meters/lightened_palette_gui_resources.json.


## 2026-12-05 · README preview and condensed change history

Refresh README around the implemented controls, Matrix/AuraVerb, grouped meter/unknown-variable views, Linux CLI/GUI and Windows passive observation. Keep unresolved Talkback source writes, screen-selector verification, routing limitations in passive mode, FX phase two and unknown meter taps explicit. Condense the changelog into date-only daily summaries and update the maintenance skill to retain that format. Remove verified completed TODO entries while preserving the remaining captures and functional checks.

Generate docs/images/matrix-preview.png from an isolated temporary copy of the real egui app, with four animated simulated inputs (1,2,5,8), moderate output readings and illustrative fader values. Force preview mode in that copy; no device is opened, production source remains unchanged and the normal --dry-run behavior still has no fabricated audio signal. The PNG is labelled as simulated in README; dimensions/hash/source provenance are in analysis/documentation/readme_preview.json. Its measured active software-rendering producer cost is separate from normal app resources and must not be treated as an idle/runtime benchmark.

Verification before commit:202 workspace tests, Clippy with warnings denied, formatting/whitespace checks, native GUI/CLI builds and Windows all-target compilation/builds pass. README local links and the preview/source hashes verify; the maintenance skill validator passes. All58 capture archives pass stored member/archive hash, size and CRC checks; no raw captures are present. Archived original provenance is retained, not newly claimed as an independent byte comparison.

To regenerate the documentation picture on a Linux developer machine, run `python3 analysis/documentation/render_matrix_preview.py` (cached Cargo dependencies, Xvfb, ImageMagick import and X11/XTest required). The helper builds a separately named preview executable from a temporary workspace, leaving production sources and the normal executable untouched.

Final normal-app resources: rebuilt debug --dry-run, Regular, private1000×760 Xvfb/Mesa software OpenGL, pointer away,3s warmup and5s idle samples. Monitor1 **4.00% of one core /173.46MiB RSS**, versus preceding4.20%/173.03 (−0.20 percentage points,+0.43MiB), stable. Meters **4.00% /177.04MiB**, versus its previous3s-warmup4.00%/170.68 (same CPU,+6.36MiB); short renderer/allocator residency varies and is not isolated by this run. Evidence:analysis/documentation/final_gui_resources.json.

The separate temporary animated illustration producer used1440×780 software rendering,4s warmup and5s sampling:275.78% of one core /183.53MiB RSS. This is a new producer-workload baseline, including repeated synthetic-scene initialization; it is not normal controller performance or a hardware measurement.


## 2026-12-05 · Investigate Windows VM device discovery

Owner reports no device detection with the vendor console open or closed. Read-only VirtualBox inspection confirms matching USB pass-through, and the VM’s current USBPcap view shows successful 320-byte IN transfers. Saved full configuration/report descriptors confirm HID interface 3 with 320-byte unnumbered input/output payloads. No current Windows PnP/driver inventory or exact d8control error is available yet, so this is not diagnosed as exclusivity, missing HID binding or a transport bug.

Add a standalone read-only PowerShell/batch helper that combines `d8ctl devices --json` with Antelope-specific PnP/driver/CIM metadata and writes d8-usb-diagnostics.json. Package it beside the unchanged executables; no transport/API selection changes, driver replacement or vendor queries are introduced. The helper’s Windows execution remains pending the owner’s run; native PowerShell is unavailable on this Linux host. Review cmdlets/property names against Microsoft documentation and preserve command failures in the JSON. Exact GUI error plus this inventory is the next required evidence.

Hardware-free check of the unchanged GUI: existing debug --dry-run, Regular, private1000×760 Xvfb/Mesa OpenGL,3s warmup/5s idle samples, pointer away. Monitor1 **4.00% of one core /173.63MiB RSS**, versus preceding4.00%/173.46 (same CPU,+0.17MiB); stable. Meters **4.00% /171.25MiB**, versus4.00%/177.04 (same CPU,−5.79MiB process/renderer variation). Evidence:analysis/windows/discovery_diagnostic_gui_resources.json. Diagnostic helper/launcher paths and byte-identical packaged copies verify; ZIP CRC/member checks pass. PowerShell execution and hardware diagnosis await Windows-side evidence.


## 2026-12-05 · Windows HID compatibility build after owner report

Owner report confirms expected interface3/HIDClass/usageFFA0:1, Microsoft HidUsb, no PnP errors and working PnP/CIM queries, while d8ctl returns an empty device list. Preserve a sanitized summary/hash, excluding unique instance/serial identifiers. This resolves the earlier uncertainty about HID registration; exact metadata-open/enumeration failure remains unproven.

Switch the Windows-only dependency from hidapi’s Rust-native feature to its statically linked upstream Windows C backend. Keep Linux transport and Windows observation-only guards unchanged, retain strict VID/PID validation and interface preference, and add expanded Windows discovery JSON with backend/count/candidate metadata. Diagnostic path hints never authorize opening an otherwise unmatched device. Native C ABI/API behavior is a compatibility hypothesis requiring the owner’s hardware check, not a validated fix.

Extend the PowerShell report with a direct HID/Configuration Manager metadata probe: list actual device-interface paths, record native enumeration return codes and test metadata/read/read-write handle permissions plus attributes. Probes use shared handles and never call input/feature/output report APIs. The earlier PnP/CIM helper has now run successfully on the owner’s Windows5.1 installation; the new native-probe extension remains untested there.

Validation so far:202 Linux workspace tests and Linux Clippy with warnings denied pass; Windows all-target compilation and GUI/CLI builds with the C backend pass. An additional Windows Clippy attempt hit the host’s Arch/official-rustc metadata mismatch in a cached build dependency, not a project diagnostic; it is not counted as a successful check. Native Windows hardware discovery remains for the owner’s test.

Private Wine smoke checks pass for the C-backend CLI help/discovery JSON and GUI dry-run. A separate minimal same-environment A/B test enumerates two virtual HID devices with both backends; it does not reproduce the physical VM failure or validate D8 detection. Record this limit rather than claiming a general Rust-native bug (analysis/windows/hid_backend_ab_wine.json). No actual interface was opened by these tests.

Native resource check: rebuilt debug --dry-run, Regular, private1000×760 Xvfb/Mesa software OpenGL, pointer away,3s warmup and5s idle samples. Monitor1 **4.00% of one core /173.45MiB RSS**, versus preceding4.00%/173.63 (same CPU,−0.18MiB). Meters **4.00% /171.05MiB**, versus4.00%/171.25 (same CPU,−0.20MiB); stable as expected for a Windows-only transport change. Evidence:analysis/windows/hid_compat_gui_resources.json. Windows resource use and actual D8 detection remain unmeasured; Wine only validates loading and generic virtual-HID enumeration.


## 2026-12-05 · Restore AuraVerb send pans

Owner confirms the originally implemented PANs were correct, superseding the previous removal request. Restore all32 in the AuraVerb send strips using the shared Small Rotary/Pan mode, pink styling and empty-source fading. The same source serves Linux and Windows; Windows hardware mode remains an observer and does not expose editable mix/AuraVerb tabs. Windows dry-run displays these controls. No Windows write authorization or new readback path is inferred.

PAN−30..30 maps to raw byte21=pan+32; level remains byte20. Add typed pan getter/editing while preserving unrecognized raw bytes, complete pair updates and untouched slots. CLI adds optional --pan, validates before device access and reports pan/raw_pan. Rendering/reconnecting never writes defaults. Tests cover all61 positions, invalid ranges, unknown raw preservation and slot/level isolation; existing layout/focus tests now distinguish both rotaries per strip.

Validation: 204 workspace tests pass with socket access and serial execution (16 CLI,31 engine,25 capture,132 GUI); a parallel run expired the existing500ms meter-freshness test, which passed alone and in the serial suite. Sandbox-only runs cannot create the existing Unix notification sockets. Clippy passes with warnings denied except the newly introduced Rust1.100 `needless_range_loop` lint, suppressed for unchanged tests. Formatting passes. Private native preview visually shows separate SEND and PAN controls, shared small rotaries, source fading and unobstructed parameters/returns.

Resources: debug --dry-run, Regular, private1000×760 Xvfb/Mesa software GL, pointer away,3s warmup/5s idle sample. Monitor1 **4.20% one core /183.81MiB RSS**, compared with previous **4.00% /173.45MiB** (+0.20 percentage points,+10.36MiB). Current host Rust1.100.1 and rebuilt dependencies differ from the previous recorded setup, so the memory increase is not isolated to this UI change. AuraVerb **6.00% /183.43MiB**, a new baseline for its additional32 pan rotaries. No hardware was opened. Evidence:analysis/auraverb/restored_pan_gui_resources.json.

Windows follow-through: official Rust1.99.1 with matching Windows GNU std and LLVM-MinGW20261202 passes all-target checking and builds both executables. Refresh the portable ZIP with the restored pan source; CRC verification passes. The previous USB compatibility/backend changes and diagnostic helper are retained. Windows hardware Observe stays read-only; actual shared-device compatibility remains pending. No new Wine GUI or physical-device claim is made for this build.

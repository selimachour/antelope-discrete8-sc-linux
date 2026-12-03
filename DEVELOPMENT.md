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

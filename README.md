# Antelope Discrete 8 Synergy Core for Linux

An independent control surface for the **Antelope Audio Discrete 8 Synergy Core**, built with Rust, egui and wgpu. A shared engine powers the graphical app (`d8control`) and command-line tool (`d8ctl`). USB audio continues to use Linux’s normal `snd-usb-audio` driver.

![Matrix view with four simulated input signals](docs/images/matrix-preview.png)

*The actual Matrix interface, rendered with four simulated input signals. Demo readings illustrate the display; they are not hardware measurements.*

Early development: tested on Omarchy; other Linux distributions have not been verified. This is a reverse-engineering project, unaffiliated with Antelope Audio.

## What’s available

| Area | Current controls |
| --- | --- |
| **Eight preamps** | Gain, Mic/Line input, 48V, polarity and input/gain pair linking. Instrument input on channels 1–2. |
| **Four mixes** | Monitor 1/2 and Headphones 1/2, each with 32 volume, pan, mute and solo controls. All mixes share the same 32 source assignments. |
| **Matrix** | Four mixes together, direct level/pan editing, hover mute/solo controls, input meters, AuraVerb sends/returns and shared horizontal navigation. |
| **Routing** | Preamp, Emu Mic, Computer Play, ADAT, S/PDIF, oscillator and mute sources; 16 independent ADAT output selectors. Duplicate source assignments are supported. |
| **Main outputs** | Four level controls with Mute/Dim; Monitor 2/Reamp mode and independent Reamp L/R source selection. |
| **AuraVerb** | 32 shared send levels/pans, eight parameters, enable toggle, four return faders/mutes and input/stereo return meters. The room drawing follows Room Size. |
| **Settings** | Sample rate, oscillators, monitor/line trim, brightness, themes, three saved layout sizes, preamp meter cutoff and optional REV send controls in mixes. |
| **Meters** | Grouped preamp, mirror, mixer-input, stereo-bus and AuraVerb readings. ADAT output source mirrors where routing/readings are available; future groups are marked **(soon)**. |
| **Variables** | Unknown cyclic data from `0x73` and `0x83`, with packet-prefixed IDs, decimal/hex/binary, Count/range, partial-bit masks, filtering, pause and reset. |

Controls send edits automatically. Connection and Refresh read existing device state. Live readings expire when data stops; oscillator-assigned mixer inputs are excluded from clip history. The interface uses shared controls in Condensed, Regular and Comfortable layouts, with OS, Midnight, Copper and Paper themes.

### Still being investigated

- General insert FX, including ClearQ, are deferred to phase two. Captures, the FX catalogue and pinned sibling-project references are saved for that work.
- Pair-link readback, pan-law readback, some meter scales/taps and hardware clipping semantics remain unresolved.
- Talkback press/release works, but the inferred **Talkback source selection does not**. The interface-screen meter selector’s write command also needs D8 verification; readback mappings are known.
- Individual Line Out, ADAT In and S/PDIF meter groups are placeholders. An ADAT Out source mirror is not an independently measured output tap.
- Thunderbolt control, additional clock controls, presets, OSC and Reaper integration are outside the current implementation.

See [Todo.md](Todo.md) for the remaining targeted measurements and implementation work.

## Run on Linux

Requires Rust **1.89+**, a C toolchain, `pkg-config`, Wayland/X11 development libraries and a Vulkan or OpenGL driver. The CLI can be built independently of the GUI.

```sh
git clone https://github.com/selimachour/antelope-discrete8-sc-linux.git
cd antelope-discrete8-sc-linux

# Preview without opening hardware
cargo run -p d8-gui -- --dry-run

# Start the controller
cargo run -p d8-gui

# Command-line options
cargo run -p d8-cli -- --help
```

Release the interface from any Windows VM before Linux control. Grant your user access to its HID device, for example with `/etc/udev/rules.d/70-antelope-discrete8.rules`:

```udev
KERNEL=="hidraw*", ATTRS{idVendor}=="23e5", ATTRS{idProduct}=="a2b4", TAG+="uaccess"
```

Reload with `sudo udevadm control --reload-rules`, then reconnect the device. Device paths may change. See [DEVELOPMENT.md](DEVELOPMENT.md) for build dependencies, Linux access and CLI examples.

Control mode edits live hardware immediately. Use preview to explore the interface; keep listening levels low when changing gain/routing and take care with phantom power.

## Windows observer

Windows x64 builds use upstream HIDAPI’s statically linked Windows C backend in **read-only Observe mode**, intended for running beside Antelope’s console. They send no vendor queries or settings and need no replacement USB driver. Shared access depends on the vendor console and driver permitting another reader.

Use a locally built `dist/windows` folder or `dist/d8control-windows-x64.zip` when available. Run `launch-observe.bat` or `d8control.exe`, then open **Variables** or **Meters**. Executables and local ZIPs are build artifacts, not versioned release downloads.

To build on Windows with Rust and the MSVC C++ build tools:

```powershell
.\scripts\build-windows.ps1
.\target\release\d8control.exe --observe
```

A compatibility build replaces the earlier Rust-native HID backend after a VM report showed a healthy HID collection but empty application enumeration. This change still needs confirmation on that device.

If Windows cannot detect/open the interface, run `diagnose-usb.bat` from the packaged folder and provide `d8-usb-diagnostics.json` plus the GUI’s exact error. It compares our HID discovery with Windows PnP/driver entries without changing drivers or sending vendor commands. From a source checkout, use `scripts/diagnose-windows-usb.bat` after building the release CLI.

The [Windows workflow](.github/workflows/windows.yml) tests/builds both executables and uploads artifacts when it runs. Linux can also use `d8control --observe`. `--dry-run` always uses the simulated device.

Variables contains **387 unknown fields**: 83 remaining `0x73` fields/bits and all 304 payload bytes of `0x83`. Choose a packet family, change one vendor-console setting, and report the changing ID (for example `73#36` or `83#30`). Coloured masks indicate partially understood bytes. Some entries may be flags, padding or meters; their numeric display does not establish meaning. The Meters tab separately retains **449 unknown candidates** with stable IDs and three-second numeric change highlights. Passive observation has no routing-table readback, so ADAT source mirrors are unavailable there.

## Documentation and captures

| File | Purpose |
| --- | --- |
| [Technical.md](Technical.md) | Wire recipes, state layouts, evidence, inferences and unknowns. |
| [TLDR.md](TLDR.md) | Short introduction to the USB protocol. |
| [DEVELOPMENT.md](DEVELOPMENT.md) | Architecture, builds, validation, resource measurements and original investigation notes. |
| [fx_catalog.json](fx_catalog.json) | FX inventory and partial parameter/protocol findings. |
| [Todo.md](Todo.md) · [changelog.md](changelog.md) | Remaining work and condensed change history. |
| [Captures/README.md](Captures/README.md) | Verified ZIP fixtures, provenance and historical frame/hash mapping. |

Capture fixtures remain ZIP-only. `cargo test --workspace` uses Python 3 to read them without extraction; verify the archives with `python3 analysis/verify_capture_archives.py`. Only proven foreign-device traffic was removed—interface reports and unknown data are retained.

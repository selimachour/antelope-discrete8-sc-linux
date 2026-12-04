# Antelope Discrete 8 Synergy Core for Linux

A small, independent Linux control application for the **Antelope Audio Discrete 8 Synergy Core** USB interface. It uses a reverse-engineered control protocol observed from the Windows control panel, alongside Linux's normal USB audio driver.

> **Very early development.** This project has only been tested on the latest Omarchy. Other Linux distributions and versions have not been tested. The protocol and the application are incomplete; hardware behavior can differ from what is documented here.

## What works so far

- **Preamps:** read and adjust gain, input type, polarity and 48V phantom power for eight channels; link odd/even input/gain pairs. Instrument mode is limited to channels 1 and 2.
- **Four mixers:** Monitor 1, Monitor 2 and Headphones 1/2 each have 32 strips with volume, pan, mute and solo; input-source assignments are shared across mixes.
- **ADAT outputs:** a dedicated tab with 16 source selectors; load assignments from the interface on connection/Refresh and apply changes immediately.
- **Main outputs:** four large level knobs with Mute/Dim buttons, populated from device readback. Monitor 2 can switch live between its normal mix and Reamp, with independent L/R feed selectors.
- **Two front ends:** a compact graphical controller (`d8control`) and a command-line tool (`d8ctl`) share the same Rust device engine.
- **Mixer layouts:** choose saved Condensed, Regular or Comfortable sizing in Settings → App.
- **Safe preview:** explore the GUI with simulated state, without opening the audio interface.

Some behavior is inferred from captures rather than verified on every channel or with every value. In particular, the FX rack is not yet controlled by the app; clock controls remain work in progress. Live meters show physical preamps, mixer inputs and all four stereo mix buses; the physical post-master/Dim tap is not calibrated. The device's audio streaming is handled separately by the standard `snd-usb-audio` driver.

Sample rate is selectable in Settings (32–192 kHz across the seven captured choices). Pair-link status is session-based until device readback is decoded.

## Get started

You'll need Rust **1.89 or newer**, a C toolchain, `pkg-config`, Wayland/X11 development libraries, and a working Vulkan or OpenGL driver for the GUI. The CLI can be built without the GUI dependencies. See [DEVELOPMENT.md](DEVELOPMENT.md#build-and-run) for more build details.

```sh
git clone https://github.com/selimachour/antelope-discrete8-sc-linux.git
cd antelope-discrete8-sc-linux

# Explore the GUI without connecting to a device
cargo run -p d8-gui -- --dry-run

# Show the command-line options
cargo run -p d8-cli -- --help

# Start the GUI with device access
cargo run -p d8-gui
```

For USB control, release the interface from any Windows virtual machine and grant your user access to its `hidraw` device. A udev rule for this device can be placed in `/etc/udev/rules.d/70-antelope-discrete8.rules`:

```udev
KERNEL=="hidraw*", ATTRS{idVendor}=="23e5", ATTRS{idProduct}=="a2b4", TAG+="uaccess"
```

Reload the rules with `sudo udevadm control --reload-rules`, then replug the device. The `/dev/hidraw*` number can change when you reconnect it. See the [original Linux-access notes](DEVELOPMENT.md#using-it-from-linux) for the original setup and Python-controller examples.

**Controls affect live hardware.** Lower monitor and headphone levels before increasing gain or changing routing, and be careful with 48V phantom power. A successful USB write is not the same thing as confirmed device state.

## Documentation

| Document | What's inside |
| --- | --- |
| [TLDR.md](TLDR.md) | A programmer-friendly introduction to the USB reports and known bytes. |
| [DEVELOPMENT.md](DEVELOPMENT.md) | Architecture, build commands, tests, current implementation limits, and the original README notes. |
| [Technical.md](Technical.md) | Detailed byte layouts, capture evidence, examples and open questions. |
| [fx_catalog.json](fx_catalog.json) | FX names, captured menu observations and partial protocol findings. |
| [Todo.md](Todo.md) · [changelog.md](changelog.md) | Planned work and recent changes. |

This project is an independent investigation, not an official Antelope Audio product. It currently covers USB control only; Thunderbolt control is outside the documented scope.

Capture fixtures are stored as verified ZIPs; `cargo test` uses Python 3 to read them without extraction. See [Captures/README.md](Captures/README.md) for archive details and capture coverage.

Switch Monitor 2 output mode from the CLI with `d8ctl monitor2-mode reamp` or `d8ctl monitor2-mode monitor2`. Connection/Refresh reads the saved L/R Reamp feeds from the interface.

AuraVerb:32 shared send-level knobs (−96..0dB),8 large parameter knobs and4 aligned return faders/mutes, loaded on connection/Refresh. Settings → Show AuraVerb send adds the shared send above PAN in every mix; the Matrix ends with an AuraVerb send row and uses the same navigator as the mixes. Send panning is not exposed; its unexplained companion byte is preserved. CLI example: `d8ctl --dry-run aura-send 32 -20` (baseline queries only); live edits read current state first. See Technical sections34/36/37.

Capture storage is ZIP-only, including legacy capture suffixes. Only336 proven foreign-device startup records were removed; all interface packet records remain intact. See [Captures/README.md](Captures/README.md) for verification, extraction and historical frame/hash mapping.

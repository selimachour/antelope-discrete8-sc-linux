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

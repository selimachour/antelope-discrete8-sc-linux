#!/usr/bin/env python3
"""d8ctl - control an Antelope Audio Discrete 8 Synergy Core from Linux (USB, no vendor app).

Reverse engineered from USBPcap captures of the Windows control panel.
Talks to the device's vendor-defined HID interface through /dev/hidraw*, so the kernel's
audio driver (snd-usb-audio) is never touched and audio keeps working.

USAGE
    d8ctl.py gain  <channel> <dB>
    d8ctl.py input <channel> <mic|line|inst>
    d8ctl.py [-n] [-d DEVICE] ...            (options go before the command)

PARAMETERS
    <channel>   Preamp / input number 1-8, or "all" (sends one message per channel).
    <dB>        Preamp gain, whole dB, from -12 to +65 (the range of the panel's dial).
                Half-dB steps were not investigated, so only integers are accepted.
    <type>      Input type: mic (0), line (1) or inst (2, instrument / Hi-Z).

OPTIONS
    -n, --dry-run   Print the non-zero bytes of each message and send nothing.
    -d, --device    hidraw node to use. Default: found automatically (USB ID 23e5:a2b4).

EXAMPLES
    d8ctl.py gain 1 0           # preamp 1 to 0 dB
    d8ctl.py gain 3 -12         # negative values work as is
    d8ctl.py gain all 20        # all eight preamps to +20 dB
    d8ctl.py input 2 line       # channel 2 to line input
    d8ctl.py -n gain 8 40       # show what would be sent

PROTOCOL (what the captures showed)
    Each setting is one 320-byte HID output report, written as is (the report
    descriptor has no report ID, so byte 0 is data). Every byte is 0 except:

        byte  0   0x70   message type: "set parameter"
        byte  4   0x13   constant in every captured command
        byte 16   parameter id:  0x50 = preamp gain,  0x4f = input type
        byte 17   channel, zero based (channel 1 -> 0 ... channel 8 -> 7)
        byte 18   value:  gain  = signed 8-bit dB  (-12 -> 0xf4, 20 -> 0x14, 65 -> 0x41)
                          input = 0 mic, 1 line, 2 instrument

    Verified in captures: gain on channels 1, 2 and 8; input type on channels 1, 2, 3
    and 8 (instrument only on 1 and 2). The other channels follow the same pattern but
    were not captured. The device also streams 320-byte status reports on interrupt IN
    endpoint 0x82, which could allow reading settings back; that is not decoded here.

PERMISSIONS
    The hidraw node must be writable by your user. A udev rule that does this:
        KERNEL=="hidraw*", ATTRS{idVendor}=="23e5", ATTRS{idProduct}=="a2b4", TAG+="uaccess"
    in /etc/udev/rules.d/70-antelope-discrete8.rules, then replug the device.
    Release the device from any virtual machine first, or no hidraw node exists.

SAFETY
    Gain changes act immediately on the live preamp. Turn monitors and headphones down
    before raising gain, and be careful above about +40 dB.
"""
import argparse
import glob
import os
import sys
import time

VENDOR_ID, PRODUCT_ID = 0x23E5, 0xA2B4
REPORT_LEN = 320
CHANNELS = range(1, 9)
GAIN_MIN, GAIN_MAX = -12, 65
INPUT_TYPES = {"mic": 0, "line": 1, "inst": 2}
INPUT_ALIASES = {"instrument": "inst", "hi-z": "inst", "hiz": "inst", "di": "inst"}

PARAM_GAIN = 0x50
PARAM_INPUT_TYPE = 0x4F

INTER_MESSAGE_DELAY = 0.02  # seconds between messages when sending to "all"


def build_message(param, channel, value):
    """Return the 320-byte report that sets `param` on `channel` (1-8) to `value`."""
    msg = bytearray(REPORT_LEN)
    msg[0] = 0x70
    msg[4] = 0x13
    msg[16] = param
    msg[17] = channel - 1
    msg[18] = value & 0xFF  # signed values wrap to two's complement
    return bytes(msg)


def gain_message(channel, db):
    if not GAIN_MIN <= db <= GAIN_MAX:
        raise ValueError(f"gain must be between {GAIN_MIN} and {GAIN_MAX} dB, got {db}")
    return build_message(PARAM_GAIN, channel, db)


def input_message(channel, kind):
    return build_message(PARAM_INPUT_TYPE, channel, INPUT_TYPES[kind])


def find_device():
    """Find the hidraw node of the Discrete 8 by its USB vendor/product ID."""
    want = f"{VENDOR_ID:08X}:{PRODUCT_ID:08X}"
    for sysdir in sorted(glob.glob("/sys/class/hidraw/hidraw*")):
        try:
            with open(os.path.join(sysdir, "device", "uevent")) as f:
                text = f.read().upper()
        except OSError:
            continue
        if want in text:
            return "/dev/" + os.path.basename(sysdir)
    return None


def parse_channels(text):
    if text.lower() == "all":
        return list(CHANNELS)
    try:
        ch = int(text)
    except ValueError:
        raise ValueError(f'channel must be 1-8 or "all", got {text!r}')
    if ch not in CHANNELS:
        raise ValueError(f"channel must be between 1 and 8, got {ch}")
    return [ch]


def parse_args(argv):
    p = argparse.ArgumentParser(
        prog="d8ctl.py",
        description="Control an Antelope Discrete 8 Synergy Core over USB (see the top of this file).",
    )
    p.add_argument("-n", "--dry-run", action="store_true", help="print the messages, send nothing")
    p.add_argument("-d", "--device", help="hidraw node (default: auto-detect)")
    sub = p.add_subparsers(dest="command", required=True)

    g = sub.add_parser("gain", help="set preamp gain in dB")
    g.add_argument("channel", help='1-8 or "all"')
    g.add_argument("db", type=int, help=f"{GAIN_MIN} to {GAIN_MAX}")

    i = sub.add_parser("input", help="set input type: mic, line or inst")
    i.add_argument("channel", help='1-8 or "all"')
    i.add_argument("kind", help="mic, line or inst")
    return p.parse_args(argv)


def main(argv=None):
    args = parse_args(argv)
    try:
        channels = parse_channels(args.channel)
        if args.command == "gain":
            messages = [(ch, f"gain {args.db:+d} dB", gain_message(ch, args.db)) for ch in channels]
        else:
            kind = INPUT_ALIASES.get(args.kind.lower(), args.kind.lower())
            if kind not in INPUT_TYPES:
                raise ValueError(f"input type must be mic, line or inst, got {args.kind!r}")
            if kind == "inst" and any(ch > 2 for ch in channels):
                print("note: instrument was only verified on channels 1 and 2", file=sys.stderr)
            messages = [(ch, f"input {kind}", input_message(ch, kind)) for ch in channels]
    except ValueError as e:
        sys.exit(f"error: {e}")

    if args.dry_run:
        for ch, what, msg in messages:
            nz = " ".join(f"[{i}]={b:#04x}" for i, b in enumerate(msg) if b)
            print(f"channel {ch}: {what}: {nz}")
        return

    path = args.device or find_device()
    if not path:
        sys.exit("error: Discrete 8 not found. Is it plugged in and released from the VM?")
    try:
        fd = os.open(path, os.O_WRONLY)
    except PermissionError:
        sys.exit(f"error: no permission for {path} (see PERMISSIONS at the top of this file)")
    except OSError as e:
        sys.exit(f"error: cannot open {path}: {e}")

    try:
        for n, (ch, what, msg) in enumerate(messages):
            if n:
                time.sleep(INTER_MESSAGE_DELAY)
            written = os.write(fd, msg)
            if written != REPORT_LEN:
                sys.exit(f"error: short write on channel {ch} ({written} of {REPORT_LEN} bytes)")
            print(f"channel {ch}: {what}")
    except OSError as e:
        sys.exit(f"error: write failed: {e}")
    finally:
        os.close(fd)


if __name__ == "__main__":
    main()
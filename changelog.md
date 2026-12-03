# Changelog

## 2026-12-03 16:18 Africa/Tunis · Matrix meters and direct level dragging

- Place measured input meters above the vertical matrix connections and soften cell fills with slight transparency.
- Add3px level indicators beside every value; drag vertically or use the wheel to change gain without altering pan/mute/solo.
- Keep click-to-mute/right-click-to-solo behavior and protect active matrix drags from incoming readback.
- Verify header metering through input32, drag limits/release behavior and native preview interactions.

## 2026-12-03 16:18 Africa/Tunis · Touching preamp pairs and clearer switches

- Join each odd/even preamp pair with a floating link badge over the shared edge; preserve all eight preamps within1000px.
- Make Dim orange and polarity inversion distinctly purple, with stronger active fills and outlines.
- Soften enabled48V to gray-white with dark red text, preserving readable light/dark styling.

## 2026-12-03 16:00 Africa/Tunis · Connection diagnosis clarification

- Record the user's power-cycle recovery and identical symptom on Windows; withdraw the Linux-specific causal inference.
- Retain defensive synchronization changes and automated checks; leave final locked hardware validation explicitly unverified and end the requested investigation.

## 2026-12-03 15:21 Africa/Tunis · USB connection recovery and mixer-sync hardening

- Observe OS-level query-write timeouts in both pre-polling/current paths and successful reads after reported reconnection; later power-cycle clarification supersedes USB-only recovery attribution.
- Add defensive cross-process transaction serialization with matching-reply/quiet-period guards; concurrent timeout observations do not establish the lockup cause.
- Replace idle mixer polling with device-scoped local edit notices, coalesced reads and one bounded settling read.
- Keep preamp/output/meter connectivity when optional mixer readback fails; improve state-query failure diagnostics.
- Verify idle silence, two-instance change propagation, IPC isolation/cleanup, real file-lock exclusion and nonfatal optional-read errors; record native recovery/reproduction evidence.

## 2026-12-03 14:32 Africa/Tunis · Sample rate, phase and preamp pairs

- Add the seven device sample rates to Settings, with startup/periodic readback and CLI control.
- Add polarity inversion beside48V; preserve independent flags and expose CLI phase on/off.
- Add∞ between odd/even preamps, align input/gain on enable and mirror subsequent GUI edits in either direction; keep unreadable initial link state explicit.
- Verify33 complete captured reports and preview interactions; preserve compact eight-preamp layout and independent setting reconciliation.

## 2026-12-03 14:23 Africa/Tunis · Mixer matrix and preamp controls

- Add a 32-input/four-mix matrix with shared source selectors, connection lines, level boxes, fixed mix labels and stereo meters mirroring the output panel.
- Wheel changes level; click toggles mute; right-click toggles solo. Preserve pan/companion flags and share state, queues and readback with strip views.
- Raise pan text by two pixels, hide instrument buttons on inputs 3–8, and show enabled48V in red on white.
- Verify matrix gestures, input32 navigation, write-free rendering and native strip/matrix consistency; workspace tests and Clippy pass.

## 2026-12-03 14:08 Africa/Tunis · Automatic mixer synchronization

- Follow external fader, pan, mute and solo changes across all four mixes through bounded background reads; keep user writes responsive.
- Protect queued, in-flight and active strip edits from older replies, with bounded readback reconciliation.
- Keep background query logs bounded and preserve normal setting/startup history.
- All 90 tests and Clippy pass, including two independent workers sharing a simulated device; hardware verification remains pending after USB connection timeouts.

## 2026-12-03 11:29 Africa/Tunis · Global settings protocol

- Decode Monitor Out Trim, physical brightness and Line Out level/mute, including periodic state fields.
- Verify all 18 captured writes and 10,678 status reports; save the screenshot interpretation, packet evidence and offline validator.
- Keep talkback/latency/animation commands and unmeasured trim semantics open; app source remains unchanged.

## 2026-12-03 11:26 Africa/Tunis · Live input and Monitor 1 meters

- Display all 32 measured input levels across the four mix tabs and separate Monitor 1 bus L/R beside its master knob.
- Deliver the latest USB reading at a bounded display rate; clear stale/session data and keep floor, reserved codes and undecoded clip indicators explicit.
- Keep remaining output pairs visibly unavailable pending confirmed mappings; initialize synthetic preview meters to silence.
- Verify 11,409 captured reports, stream delivery and read-only rendering; all 86 tests and Clippy pass. Idle preview resource use remains essentially unchanged.

## 2026-12-03 10:46 Africa/Tunis · Shared 32-channel input-meter layout

- Establish channel-indexed input meters at bytes208…239, checking CH2, CH8 and CH32 against the earlier CH1 calibration.
- Confirm duplicate-source channels have independent meter fields; preserve routing-change transients and keep remaining stereo/clip questions open.
- Save full packet evidence and an offline validator, update the standalone protocol reference, and retain meter implementation on the TODO list.

## 2026-12-03 10:32 Africa/Tunis · CH1 and Monitor 1 meter calibration

- Identify Monitor 1 left/right meter bytes and calibrate the OSC1-fed pre-fader level field from the labelled capture.
- Preserve floor codes, coarse level behavior and 40 ms mixed-side transitions; keep source/channel indexing, other stereo pairs and clip semantics unresolved.
- Add complete capture evidence and an offline validator; update the technical/development references and retain the unfinished meter TODOs.

## 2026-12-03 10:15 Africa/Tunis · Oscillators and pan-law protocol decoded

- Decode both oscillators' shared level, independent mute/frequency flags and packed state readback, plus the pan-law selector enum.
- Verify all 29 writes and 15,339 status reports; retain complete packet evidence, meter candidates/transients and a reproducible offline validator.
- Update the standalone technical reference and development notes; keep meter decoding and app controls pending.

## 2026-12-03 09:39 Africa/Tunis · Main outputs, meters and shortcuts

- Add four main-output level knobs with Dim/Mute, startup/periodic readback, independent edit protection and queued scalar writes.
- Verify all 32 captured output writes and 13,524 status reports; model edits in hardware-free preview.
- Add the agreed preview-only Monitor 2 Reamp interlock; live switching remains unavailable.
- Keep new green/yellow/red/clip meter placeholders dark, and center the shortcuts window with a styled table.

## 2026-12-03 09:02 Africa/Tunis · Compact faders and solo feedback

- Add wheel adjustment across the fader track, with whole-dB steps, bounded values and preserved cap-grab offsets.
- Draw beveled, ridged fader caps and shorten/narrow the strips, using subtle alternating backgrounds without borders.
- Mark channels silenced by solo with red Mute outlines and faded faders, without changing their mute flags.

## 2026-12-03 09:02 Africa/Tunis · Four independent mixer tabs

- Add Monitor 2 and Headphones 1/2 alongside Monitor 1, each with 32 independent volume/pan/mute/solo strips and shared input-source assignments.
- Read all four mixes on connection and Refresh, isolate queued writes by mix/channel, and expose every mix through the CLI and status JSON.
- Confirm the three new mix IDs from the labelled capture, document inferred common flag/readback behavior, and add capture and preview regression checks.

## 2026-12-03 08:40 Africa/Tunis · Mixer controls and tabs

- Ctrl-click Mute or Solo to clear that flag throughout the current mix, including offscreen channels, while preserving other settings.
- Use red Mute and yellow Solo backgrounds with desaturated off states.
- Replace pan sliders with rotary dials above the faders; double-click centers pan.
- Set the title to “Discrete 8 Synergy Core”, align connection/debug/help controls right, and join the active tab to its content panel. Log is now the far-right debug tab.

## 2026-12-03 08:32 Africa/Tunis · Main-output protocol decoded

- Decode Monitor 1/2 and Headphones 1/2 level, mute and Dim writes, including their distinct target mappings and periodic state fields.
- Verify all 32 actions against 13,524 status reports; save complete packet evidence, a machine-readable ledger and an offline validator.
- Update the standalone protocol reference and development notes; keep GUI and Reamp work pending.

## 2026-12-03 08:26 Africa/Tunis · Compact mixer sources

- Show mixer sources as colored vector icons and channel numbers, with matching icons in the existing category selector.
- Follow each preamp’s input mode with an XLR or jack source icon; show Mute sources as blank.
- Fade muted faders and their volume readouts while keeping them adjustable; make mixer strips narrower.
- Preserve live OS theme tracking and adapt source colors for light and dark themes.

## 2026-12-03 08:08 Africa/Tunis · App layout and appearance

- Connect and read interface state automatically at startup.
- Keep all eight preamps above the tabs in a row that fits a 1000 px window; use large gain dials and smaller input icons.
- Add a Debug switch beside Connect to reveal Log, Todo and Changelog tabs.
- Embed Todo.md and changelog.md in the app, refreshed on compilation.
- Add Settings with OS, Midnight, Copper and Paper themes; OS follows Omarchy colors live.

## 2026-12-03 08:03 Africa/Tunis

- Reworked the GitHub README and added a plain-language USB protocol guide.

## 2026-12-03 07:59 Africa/Tunis

- Added the project maintenance skill, automatic project instructions, and an idle GUI resource baseline.

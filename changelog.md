# Changelog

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

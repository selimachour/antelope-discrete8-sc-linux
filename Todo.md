# Todo

## UX

- [ ] Verify the Windows C-HIDAPI compatibility build in the VM. Owner report confirms healthy Microsoft HidUsb/interface3 with expected VID/PID and usage, while the previous Rust-native backend lists no device; exact enumeration/open failure stage and shared-stream behavior still need confirmation.

- [ ] Verify screen-meter SET on the D8 and capture Talkback source changes: owner confirms TB press/release works, but the inferred source SET has no effect. Correct source encoding from evidence. Windows Observe stays read-only; 73#37 and Talkback bits0–2 remain unknown.
- [ ] Correlate AuraVerb meter scale and taps against its global level and individual return levels/mutes; the shared stereo pair is displayed without per-return scaling.

- [ ] On Windows with the vendor console open: verify shared HID access and correlate Variables IDs while changing one unknown setting at a time. Windows control writes remain outside this observer implementation.

- [ ] Identify unknown meter candidates by their Meters-tab number; record stimulus, destination and FX chain when relevant. Keep scales/taps provisional until correlated.

 * what is the preview checkbox for ?
 * move master volumes to the left. tabs start after. when a monitor mix is selected make master of same mix stand out,
 * add a preset browser (saves/restores all console parameter), clicking it opens a dropdown with list of saved presets and at the end "create new ..."
 * add a per preamp preset browser that saves preamp state (small icon is enough, clicking it opens context menu, we need the preamp not to occupy too much space)

## VirtualBox USB capture plan

FX/ClearQ are deferred to the second development phase. Polish existing non-FX controls first. The remaining phases cover open USB work; already decoded sweeps do not need repeating.

### Recording procedure — every file

1. Close our Linux controller and other control clients. Give the Windows VM the Antelope USB device; confirm the vendor console controls it.
2. Save a vendor preset before changing the test setup. Use an unused AFX track for FX experiments and note the track/source/routing. Keep listening levels low.
3. Start USBPcap on the controller containing the Antelope **before** the actions below. Record one named file per experiment, with a unique new filename.
4. Short pauses around1–2 seconds between controls are sufficient; longer pauses are fine. Use exact values where possible; otherwise write the actual displayed value. A ramp is useful only for a deliberately requested sweep.
5. Write the complete initial state, ordered actions and final state in `Captures/files.txt`, then **save it**. Screenshots are optional unless a displayed label is the specific question being tested. Note any inaudible/no-op control, disconnect or reset.
6. When startup is requested, close/reopen the Windows console **with USB and device power left connected**, while USBPcap continues recording. Use Exit/quit from the tray if necessary so the console actually restarts, rather than only hiding its window. Open the relevant FX/reverb panel after startup. Unplugging can change the state we are trying to read.
7. Stop capture only after the final pause. Supply the original raw recording for import; we will verify, clean only proven foreign-device packets, archive it and remove the raw copy. Do not manually filter out IN traffic, repeated status, empty USB records or failed transactions.

### ClearQ — deferred second phase

- [ ] Use existing D8 captures and the pinned Discrete4 parameter maps for functions, ranges and scaling; no repeated parameter sweeps or five-file capture campaign is required.
- [ ] Resolve readback/instance allocation from saved evidence first. If still necessary, request one short targeted load/open/edit/bypass recording, with no screenshots or full-band value inventory.
- [ ] Implement engine/CLI/GUI with complete-band preservation and verified identities; optional FX meter/response-curve work follows later.

### AuraVerb validation

- [ ] Owner functional check on Linux: compare loaded values with Windows, move each control and confirm the expected sound/return behavior. No further capture requested unless a specific discrepancy appears.

### Phase 3 — state/settings gaps

- [ ] **9. `preamp_link_readback.pcap`.** Unlink all pairs; link1–2 and7–8 only; note all gains/input modes; restart console while recording. Then unlink1–2, restart again, retaining7–8. Open preamp panel after each restart. This distinguishes four pair flags in query0b/index0.
- [ ] **10. `preamp_link_follow.pcap`.** Link a noted spare pair. Change gain in the Windows console on each member in turn. Then change gain using the physical interface, pausing and noting both displayed gains. Toggle phantom/phase only on an appropriate unused pair and record both members; do not assume linking should mirror those controls. Finish unlinked and note the final state. This separates firmware behavior from host-side mirroring.
- [ ] **11. `pan_law_readback.pcap`.** Set−6dB, restart console; set−4.5, restart; set−3, restart; set0, restart. Note the selected value after each restart. This tests selector12/index0; D8’s enum differs from Orion’s.
- [ ] **12. `reamp_mode_feeds_verify.pcap`.** Note Monitor2 level/mute/Dim and trim. Select Reamp; choose left Preamp3/right Preamp4, then change left only and right only. Return to Monitor2, then Reamp, then restart console in Reamp. Record mode, both feeds, output readouts and trim at each step. Separately repeat mode switching at a second known trim value. This checks persistence and mode/trim/level interactions; avoid guessing automatic compensation.

### Phase 4 — controlled meter captures

- [ ] **13. `mix_meter_tap.pcap`.** Use one fixed-level oscillator or calibrated playback signal; note its level, routing and pan law. For each mix separately, keep one strip at a known level: center→full left→full right→center; then change only that output’s master level0→−20→−40, Dim on/off and Mute on/off. Pause and note the visible L/R meter readings. Other mix sends stay at minimum. This locates pre/post-master, Dim and mute taps; the four bus-pair addresses are already implemented.
- [ ] **14. `clearq_meters.pcap` (deferred with insert FX; only if FX meters are visible).** One known loaded ClearQ only. Feed a calibrated line/playback signal at−60/−30/−12/−6dBFS, then silence. Note actual source level and FX IN/OUT readouts at every hold. Repeat with a known EQ gain change and BP on/off. Then add a second EQ and repeat on one instance only. Keep chain order and all band values recorded. This tests whether83 is packed by loaded FX; do not infer clipping merely from raw0.
- [ ] **15. Meter clip/overrange follow-up.** Only if the source and displayed readouts can be controlled: capture just-below-full-scale, full-scale and a brief clip indication, including recovery and peak reset. Record which meter clipped. Existing preamp calibration need not be repeated; distinct hardware clip flags, overrange semantics and ballistics remain open.

### Optional implementation validation — not a decoding prerequisite

- [ ] Verify volume/pan/mute/solo on channel1 in Monitor2, Headphones1 and Headphones2, with other strip values held and noted. Four-mix commands are already implemented.
- [ ] After implementation, test two Linux app instances: one edits, the other follows without replaying settings. This is a Linux functional test, not a Windows USBPcap requirement.

## Remaining application work

- [ ] Defer ClearQ/other inserts to phase2; reuse existing parameter evidence and request only a genuinely missing targeted observation.
- [ ] Add confirmed link/pan-law readback and address any actual Reamp/meter findings from Phases3–4.
- [ ] Preserve the UX/preset, OSC and Reaper requests below; these are implementation projects, not additional capture prerequisites.

## OSC proxy
 * /plan i'd like to be able to control the interface via OSC. can you create a server that reads OSC and pass it to the interface ? also can a change in the interface be sent via the proxy back as OSC to the OSC controler ? is there a better method ?

## Reaper Integration
 * /plan i want to be able in a reaper session to add a plugin that saves and recals the interface state (preamps and routing) so that opening the session and pressing load on the plugin restores last state.

## New readouts for FX
* bypassing instance x => send byte002C = x (instance number  from 0-7) and byte002E = 1 for on and 0 for bypass
* send parameter to instance x => set byte002E = x,

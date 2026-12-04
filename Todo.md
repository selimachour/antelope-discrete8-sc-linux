# Todo

## Doc

## UX
 * what is the preview checkbox for ?
 * move master volumes to the left. tabs start after. when a monitor mix is selected make master of same mix stand out,
 * add a preset browser (saves/restores all console parameter), clicking it opens a dropdown with list of saved presets and at the end "create new ..."
 * add a per preamp preset browser that saves preamp state (small icon is enough, clicking it opens context menu, we need the preamp not to occupy too much space)

## VirtualBox USB capture plan

Do these in order. Phase 1 is the priority for a complete first ClearQ implementation. The remaining phases cover open USB work; already decoded sweeps do not need repeating.

### Recording procedure — every file

1. Close our Linux controller and other control clients. Give the Windows VM the Antelope USB device; confirm the vendor console controls it.
2. Save a vendor preset before changing the test setup. Use an unused AFX track for FX experiments and note the track/source/routing. Keep listening levels low.
3. Start USBPcap on the controller containing the Antelope **before** the actions below. Record one named file per experiment, with a unique new filename.
4. Pause 3–5 seconds after each discrete change. Use exact values where possible; otherwise write the actual displayed value. A ramp is useful only for a deliberately requested sweep.
5. Write the complete initial state, ordered actions and final state in `Captures/files.txt`, then **save it**. Include screenshots of known-state panels. Note any inaudible/no-op control, disconnect or reset.
6. When startup is requested, close/reopen the Windows console **with USB and device power left connected**, while USBPcap continues recording. Use Exit/quit from the tray if necessary so the console actually restarts, rather than only hiding its window. Open the relevant FX/reverb panel after startup. Unplugging can change the state we are trying to read.
7. Stop capture only after the final pause. Supply the original raw recording for import; we will verify, clean only proven foreign-device packets, archive it and remove the raw copy. Do not manually filter out IN traffic, repeated status, empty USB records or failed transactions.

### Phase 1 — ClearQ essentials

- [ ] **1. `clearq_known_startup_A.pcap` + screenshot.** On one noted spare AFX track, load two ClearQs. Give every band a known state and record all displayed frequency/Q/gain/shape values for both instances. Suggested first EQ: bands at100/200/1000/5000/15000Hz, middle Q1, gains0, low/high shelves. Second EQ: change band1 to300Hz, band3 gain to−6dB and Q2; leave other settings explicitly noted. Use actual accepted values, and mark unavailable controls N/A. After setting them, close/reopen console without unplugging; open **both** EQ panels. Note whether values survived.
- [ ] **2. `clearq_known_startup_B.pcap`.** Starting from A, change only first EQ band3 gain0→+3dB, pause, close/reopen console and open both EQ panels. Note any reset. This isolates one parameter in readback and distinguishes the two runtime instances. Do not repeat full frequency sweeps.
- [ ] **3. `clearq_bypass.pcap`.** With both EQs loaded: first slot BP on/off/on/off, then second slot BP on/off; pause each time. Record what “BP on” means visually. If ClearQ has a separate internal power/band-enable/output-gain control, capture it separately and name it; otherwise mark those controls N/A rather than searching for a nonexistent switch.
- [ ] **4. `clearq_allocate_reuse.pcap`.** Starting from the noted two-EQ chain: remove first EQ; add ClearQ; remove the other original EQ; add ClearQ; remove both; add two again. Pause and screenshot the chain at every step. This checks occupied tags, release/reuse and count-table changes; insertion slot is not the runtime instance tag.
- [ ] **5. `clearq_two_tracks.pcap`.** Keep one EQ on the original track, add one on another unused track, change only its band3 gain, then change only the original EQ’s band3 gain. Note both complete starting states, track numbers and final values. Remove only these test inserts after recording. This isolates track addressing from global instance allocation.

Implementation after review: typed whole-band commands; capture-confirmed parameter reader; fresh complete chain/resource acquisition; safe insert/remove and tag reuse; bypass; GUI and CLI; preservation of all companion band values; reconnect without replaying defaults; golden/read-only tests and a hardware roundtrip. A response graph must be labelled approximate unless filter mathematics are independently validated. Reference schemas alone do not complete these items.

### Phase 2 — integrated AuraVerb

- [ ] **6. `auraverb_missing_params_v2.pcap`.** Confirm reverb is enabled and audibly responding. For each of Richness, Reverb Time and Room Size, set0→50→100, pausing each step. Set Reverb Level to displayed−28→0→+12dB. Record actual display values and any fields altered automatically. Include a known working preamp-gain change at the beginning and end to bracket USB writes; restore that gain afterward.
- [ ] **7. `auraverb_returns_v2.pcap`.** On each return in order Monitor1, Headphones1, Headphones2, Monitor2: minimum→−30→0dB, then Mute on/off. Note the actual minimum display and the complete initial return state. These establish selector order, packed mute and the floor.
- [ ] **8. `auraverb_known_startup_v2.pcap` + screenshot.** Set and note all8 parameter values and enabled state. Set sends1/2/32 to−20/−30/−40dB and pans−12/0/+15. Give the four returns distinct levels−10/−20/−30/−40dB; mute only Headphones1. Close/reopen console without unplugging, then open AuraVerb. Record every value that survives or resets. This validates config0a, returns17 and sends18 against named known values.

Implementation after review: validated whole-config read-modify-write, nonlinear level display, four returns/mutes and startup/Refresh; preserve opaque fields and the single shared reverb topology. Existing32 sends remain implemented.

### Phase 3 — state/settings gaps

- [ ] **9. `preamp_link_readback.pcap`.** Unlink all pairs; link1–2 and7–8 only; note all gains/input modes; restart console while recording. Then unlink1–2, restart again, retaining7–8. Open preamp panel after each restart. This distinguishes four pair flags in query0b/index0.
- [ ] **10. `preamp_link_follow.pcap`.** Link a noted spare pair. Change gain in the Windows console on each member in turn. Then change gain using the physical interface, pausing and noting both displayed gains. Toggle phantom/phase only on an appropriate unused pair and record both members; do not assume linking should mirror those controls. Finish unlinked and note the final state. This separates firmware behavior from host-side mirroring.
- [ ] **11. `pan_law_readback.pcap`.** Set−6dB, restart console; set−4.5, restart; set−3, restart; set0, restart. Note the selected value after each restart. This tests selector12/index0; D8’s enum differs from Orion’s.
- [ ] **12. `reamp_mode_feeds_verify.pcap`.** Note Monitor2 level/mute/Dim and trim. Select Reamp; choose left Preamp3/right Preamp4, then change left only and right only. Return to Monitor2, then Reamp, then restart console in Reamp. Record mode, both feeds, output readouts and trim at each step. Separately repeat mode switching at a second known trim value. This checks persistence and mode/trim/level interactions; avoid guessing automatic compensation.

### Phase 4 — controlled meter captures

- [ ] **13. `mix_meter_tap.pcap`.** Use one fixed-level oscillator or calibrated playback signal; note its level, routing and pan law. For each mix separately, keep one strip at a known level: center→full left→full right→center; then change only that output’s master level0→−20→−40, Dim on/off and Mute on/off. Pause and note the visible L/R meter readings. Other mix sends stay at minimum. This locates pre/post-master, Dim and mute taps; the four bus-pair addresses are already implemented.
- [ ] **14. `clearq_meters.pcap` (if FX meters are visible).** One known loaded ClearQ only. Feed a calibrated line/playback signal at−60/−30/−12/−6dBFS, then silence. Note actual source level and FX IN/OUT readouts at every hold. Repeat with a known EQ gain change and BP on/off. Then add a second EQ and repeat on one instance only. Keep chain order and all band values recorded. This tests whether83 is packed by loaded FX; do not infer clipping merely from raw0.
- [ ] **15. Meter clip/overrange follow-up.** Only if the source and displayed readouts can be controlled: capture just-below-full-scale, full-scale and a brief clip indication, including recovery and peak reset. Record which meter clipped. Existing preamp calibration need not be repeated; distinct hardware clip flags, overrange semantics and ballistics remain open.

### Optional implementation validation — not a decoding prerequisite

- [ ] Verify volume/pan/mute/solo on channel1 in Monitor2, Headphones1 and Headphones2, with other strip values held and noted. Four-mix commands are already implemented.
- [ ] After implementation, test two Linux app instances: one edits, the other follows without replaying settings. This is a Linux functional test, not a Windows USBPcap requirement.

## Remaining application work

- [ ] Finish ClearQ using Phase1 evidence before expanding to other FX; keep already verified parameter ranges/modes.
- [ ] Finish AuraVerb configuration/returns using Phase2 evidence.
- [ ] Add confirmed link/pan-law readback and address any actual Reamp/meter findings from Phases3–4.
- [ ] Preserve the UX/preset, OSC and Reaper requests below; these are implementation projects, not additional capture prerequisites.

## OCS proxy
 * /plan i'd like to be able to control the interface via OSC. can you create a server that reads OSC and pass it to the interface ? also can a change in the interface be sent via the proxy back as OSC to the OSC controler ? is there a better method ?

## Reaper Integration
 * /plan i want to be able in a reaper session to add a plugin that saves and recals the interface state (preamps and routing) so that opening the session and pressing load on the plugin restores last state.

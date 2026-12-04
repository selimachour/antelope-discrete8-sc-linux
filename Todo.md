# Todo

## Doc

## UX
 * what is the preview checkbox for ?
 * move master volumes to the left. tabs start after. when a monitor mix is selected make master of same mix stand out,
 * add a preset browser (saves/restores all console parameter), clicking it opens a dropdown with list of saved presets and at the end "create new ..."
 * add a per preamp preset browser that saves preamp state (small icon is enough, clicking it opens context menu, we need the preamp not to occupy too much space)

## USB Protocol Analysis
 * finish AuraVerb parameters/returns: recapture missing Richness/Time/Size/Level and all return writes; establish known-state readback before whole-block writes (32 sends implemented)
 * hardware-validate inferred AuraVerb selector18 send readback with known nonfloor levels/pans
 * optional locked two-instance hardware validation (file-lock/peer tests pass; final hardware scenario not rerun; user reports the cross-platform device issue clears after a power cycle)
 * optional hardware validation of inferred pan/mute/solo and named readback in monitor 2, headphones 1/2 (four-mix implementation complete)
 * hardware-validate Reamp mode/feed switching, mode+trim combinations and mode-specific output-level restoration (capture-tested implementation complete)
 * verify preamp-link hardware follow and discover pair-link state readback (GUI linking and sample-rate controls implemented)
 * validate master/Dim meter tap; decode clip/overrange and ballistics (32 inputs, eight preamps and all four stereo buses implemented)
 * figure out surgical eq params and meters

## OCS proxy
 * /plan i'd like to be able to control the interface via OSC. can you create a server that reads OSC and pass it to the interface ? also can a change in the interface be sent via the proxy back as OSC to the OSC controler ? is there a better method ?

## Reaper Integration
 * /plan i want to be able in a reaper session to add a plugin that saves and recals the interface state (preamps and routing) so that opening the session and pressing load on the plugin restores last state.

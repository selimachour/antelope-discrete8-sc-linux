# Todo

## Doc

## UX
 * what is the preview checkbox for ?
 * move master volumes to the left. tabs start after. when a monitor mix is selected make master of same mix stand out,
 * add a preset browser (saves/restores all console parameter), clicking it opens a dropdown with list of saved presets and at the end "create new ..."
 * add a per preamp preset browser that saves preamp state (small icon is enough, clicking it opens context menu, we need the preamp not to occupy too much space)

## USB Protocol Analysis
 * analyze mixes_meters.pcap for remaining stereo output meter pairs and pan/fader response
 * optional locked two-instance hardware validation (file-lock/peer tests pass; final hardware scenario not rerun; user reports the cross-platform device issue clears after a power cycle)
 * optional hardware validation of inferred pan/mute/solo and named readback in monitor 2, headphones 1/2 (four-mix implementation complete)
 * implement live Monitor 2/Reamp switching and mode readback (protocol decoded in Technical section25; app remains preview-only)
 * verify preamp-link hardware follow and discover pair-link state readback (GUI linking and sample-rate controls implemented)
 * confirm the remaining stereo meter pairs and master/Dim tap; decode clip/overrange and ballistics (32 input meters and Monitor 1 L/R implemented)
 * figure out surgical eq params and meters

## OCS proxy
 * /plan i'd like to be able to control the interface via OSC. can you create a server that reads OSC and pass it to the interface ? also can a change in the interface be sent via the proxy back as OSC to the OSC controler ? is there a better method ?

## Reaper Integration
 * /plan i want to be able in a reaper session to add a plugin that saves and recals the interface state (preamps and routing) so that opening the session and pressing load on the plugin restores last state.

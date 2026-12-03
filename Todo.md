# Todo

## Doc
  * add to the skill the fact that all .pcap need to be zipped before comminting

## UX
 * what is the preview checkbox for ?
 * center preamp selectors
 * dim un unsaturate disabled 48V and flip phase.
 * in mixes, remove the 8 block selectors on top of faders
 * below faders, we'll add a nagivator that shwos 32 boxes stripped with small meter and ch number and a big global overlay box depicting the current viewport. moving it scrolls the faders. the navigator is 100% width of channel mixer. and remove scrollbar.
 * in preamp 48v far right and phase flip to it's left
 * move master volumes to the left. tabs start after. when a monitor mix is selected make master of same mix stand out,
 * in settings tab, add the fieldsets with these legends: app (theme selector), oscillators ( osc1 and osc2 configuration + global osc level), outputs (line level trim (it's a global trim on db25 output), monitor trim), hardware (brightness). they should look like html fieldsets with their legend. the fieldsets in a grid. "follows omarchy colors live ...." becomes a title that appear on hover for long time. we should be able to see all settings at once
 * when a fader meter clips, keep clip indicator red until clicked, and if any clip is on add a red "clipping [nb of clips detected even at 30fps] button in title bar. clicking it resets all clicks
 * mouse scroll on channels input selector should select next/previous jumping to prev/next category if needed. (move mute to last choice)
 * shift + mute creates a fade out from current volume to -90 in 3 seconds, then mutes the track, then sets the fader back to original position
 * add a preset browser (saves/restores all console parameter), clicking it opens a dropdown with list of saved presets and at the end "create new ..."
 * add a per preamp preset browser that saves preamp state (small icon is enough, clicking it opens context menu, we need the preamp not to occupy too much space)

## USB Protocol Analysis
 * zip all captures .pcap (much better for git)
 * optional locked two-instance hardware validation (file-lock/peer tests pass; final hardware scenario not rerun; user reports the cross-platform device issue clears after a power cycle)
 * optional hardware validation of inferred pan/mute/solo and named readback in monitor 2, headphones 1/2 (four-mix implementation complete)
 * decode live Monitor 2/Reamp switching and mode readback (preview-only interlock is implemented)
 * verify preamp-link hardware follow and discover pair-link state readback (GUI linking and sample-rate controls implemented)
 * confirm the remaining stereo meter pairs and master/Dim tap; decode clip/overrange and ballistics (32 input meters and Monitor 1 L/R implemented)
 * figure out surgical eq params and meters

## OCS proxy
 * /plan i'd like to be able to control the interface via OSC. can you create a server that reads OSC and pass it to the interface ? also can a change in the interface be sent via the proxy back as OSC to the OSC controler ? is there a better method ? 

## Reaper Integration
 * /plan i want to be able in a reaper session to add a plugin that saves and recals the interface state (preamps and routing) so that opening the session and pressing load on the plugin restores last state.  
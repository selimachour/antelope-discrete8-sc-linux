# Todo

## Doc

## UX
 * what is the preview checkbox for ?
 * Pan value inside of know up 1 or 2 pixels
 * shift + mute creates a fade out from current volume to -90 in 3 seconds, then mutes the track, then sets the fader back to original position
 * when 48V on, the writing should turn red on white
 * when launching 2 instances, changing preamp settings and main mix volumes reflects on 2nd instance instantly. the mix channels don't, no fader move, no pan , no mute or solo. only if i click refresh, do i get right positions
 * double-click on pan should toggle -30,0,30,-30,0,30 ... if anyother value center then cycle
 * hide guitars input selector on 3-8
 * add a preset browser (saves/restores all console parameter), clicking it opens a dropdown with list of saved presets and at the end "create new ..."
 * add a per preamp preset browser that saves preamp state (small icon is enough, clicking it opens context menu, we need the preamp not to occupy too much space)
 * add a matrix tab that shows all inputs with selectors at top, 4 mixes on right, and lines between all of them with value at every intersection that we can change with mouse wheel or click and drag

## USB Protocol Analysis
 * optional hardware validation of inferred pan/mute/solo and named readback in monitor 2, headphones 1/2 (four-mix implementation complete)
 * decode live Monitor 2/Reamp switching and mode readback (preview-only interlock is implemented)
 * sample rate toggle ?
 * confirm the remaining stereo meter pairs and master/Dim tap; decode clip/overrange and ballistics (32 input meters and Monitor 1 L/R implemented)
 * figure out surgical eq params and meters

## OCS proxy
 * /plan i'd like to be able to control the interface via OSC. can you create a server that reads OSC and pass it to the interface ? also can a change in the interface be sent via the proxy back as OSC to the OSC controler ? is there a better method ? 

## Reaper Integration
 * /plan i want to be able in a reaper session to add a plugin that saves and recals the interface state (preamps and routing) so that opening the session and pressing load on the plugin restores last state.  
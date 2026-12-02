# Todo

## Doc
 * the app is on github so README.md should change to match what people except to see on the project page. don't loose any info from README. move to DEVELOPMENT ot Technical. Make it attractive, explain it's still at very early stage and only tested on latest Omarchy
 * create a TLDR.md that explains in simple terms (still for a programmer) how usb messages are sent and how different parameters are sent/read, which byte and value for what. all around explenation without complicated terms
 * generate a skill in this project that reminds yoy :
   * keep a changelog.md updated after every thing we accomplish (timestamped in reverse, neweer at top) not too extensive, just as a reminder of what we accomplished
   * if something from the Todo.md was done and working and to be commited, remove it from todo first
   * reminds you that everything new you learn about the usb excange procol should be updated in Technical.md and Development.md which should always be up to date
   * reminds you to check how much cpu/ram does the app consume after every change and run and report it at the end and compare it with previous numbers and see if it makes sense
   * reminds you that the gui is a tool that should only take as much space as it requires. it should be compact but still easily readable. 


## UX
 * what is the preview checkbox for ?
 * make keyboard shortcuts window appear in the center, and make it a table and more beautiful
 * title "Discrete 8 Synergy Core"
 * connect and help on the right
 * tabs should look like tabs
 * log tab should be all the way to the right
 * app should connect to interface at start up
 * i like the way the color theme changes with the os theme, keep it that way
 * preamps always visible at top, tabs underneath for mixes and other settings, gain should be big rotary dial, and input selector icons should be a little smaller. The 8 preamps should fit in 1000px.
 * input is too wide, replace "preamp" with XLR icon (circle and 3 dots), emu mic with vintage mic icon, computer play with computer screen icon, adat with sauare wave icon, spdif with a cinch icon, mute with blank, oscillator winth sine wave icon. i should only see an icon and a number. if muted, the fader should be opacity less. keep the same selector on click but add the icons infront of the categories. every icon should be a different color with the number using same color. for the preamp input draw a xlr icon or a jack icon depending on input
 * put pan on top of faders
 * double clicking pan sets it to zero
 * mouse wheel over fader track should move the fader
 * shift + mute creates a fade out from current volume to -90 in 3 seconds, then mutes the track, then sets the fader back to original position
 * ctrl+solo on any track remove ALL solos in current mix
 * ctrl+mute on any track remove ALL mutes in current mix 
 * make solo bg yellow and mute bg red, almost unsaturated when off 
 * add 4 big knows for main monitor volumes with a reamp toggle attached to monitor 2. if in reamp mode, disable knob. put dim and mute just underneath when applicable
 * if one channel is soled or unsoled channel mutes should have a red border to show they are undirectly muted
 * PAN should be a rotary dial
 * make channels narrower and shorter, do we need a border around them ? maybe striped background, very lightly
 * fader cap could resemble more a real fader cap
 * add a fake meter (green,yellow,red, and clip) but off because no data yet (off = dark)
 * add a settings tab right of log containning for now a theme selector : 3 made by yourself themes and OS theme
 * add a preset browser (saves/restores all console parameter), clicking it opens a dropdown with list of saved presets and at the end "create new ..."
 * add a per preamp preset browser that saves preamp state (small icon is enough, clicking it opens context menu, we need the preamp not to occupy too much space)
 * add a matrix tab that shows all inputs with selectors at top, 4 mixes on right, and lines between all of them with value at every intersection that we can change with mouse wheel or click and drag
 * add a debug checkbox at top next to connect which shows "debug" tabs (logs, todo, changelog)
 * add this todo.md file as a "debug" tab

## USB Protocol Analysis
 * do monitor 2, headphone 1, headphone 2
 * main volume monitor 1,2,headphone 1,2. Dim and mute
 * monitor2/reamp toggle
 * sample rate toggle ?
 * figure out how meters update works
 * figure out surgical eq params and meters

## OCS proxy
 * /plan i'd like to be able to control the interface via OSC. can you create a server that reads OSC and pass it to the interface ? also can a change in the interface be sent via the proxy back as OSC to the OSC controler ? is there a better method ? 

## Reaper Integration
 * /plan i want to be able in a reaper session to add a plugin that saves and recals the interface state (preamps and routing) so that opening the session and pressing load on the plugin restores last state.  
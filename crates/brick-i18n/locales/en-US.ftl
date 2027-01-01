# English text for Brick (L1-L6).
#
# This is the reference translation: it holds every key the program uses.
# A new language is a copy of this file named by its language tag (for
# example `de-DE.ftl`) with the text after each `=` translated, listed in
# LANGUAGES in `src/lib.rs`. Keys a translation leaves out are shown in
# English.
#
# Values the program places into text are written `{ $name }`. Plurals use
# Fluent selectors, for example:
#
#     count-frames = { $count ->
#         [one] { $count } frame
#        *[other] { $count } frames
#     }
#
# See https://projectfluent.org/fluent/guide/ for the syntax.

## Program

app-name = Brick
untitled-project = Untitled
window-title-project = { $name } — Brick
dismiss = Dismiss
cancel = Cancel
close = Close
fps = { $fps } fps

## Shared labels and actions

name = Name
project-location = Location
frame-rate = Frame rate
frames = Frames
no-frames = No frames
takes = Takes
disk = Disk
percent = { $percent }%
open-folder = Open Folder
error-open-folder = Could not open { $path }: { $error }
error-not-folder = { $path } is not a folder.
io-error = { $path }: { $error }
undo = Undo
redo = Redo
copy = Copy
cut = Cut
zoom = Zoom
zoom-fit = Fit
difference = Difference
camera = Camera
live-view = Live view
no-camera-connected = No camera connected
capturing = Capturing…
focus-near = Near
focus-far = Far
color-temperature = Color temperature
home-assistant = Home Assistant
dmx = DMX

## Playback and timeline controls

play = Play
volume = Volume
mute = Mute
solo = Solo
frame-number = Frame { $frame }
frame-position = Frame { $frame } of { $frames }
show-frame = Show Frame { $frame }
first-frame = First frame
last-frame = Last frame
previous-frame = Previous frame
next-frame = Next frame
return-to-live-view = Return to live view
first-frame-hint = Go to the first frame
step-back-hint = Step back a frame
step-forward-hint = Step forward a frame
loop-hint = Loop playback
mute-shot-hint = Mute shot audio
unmute-shot-hint = Unmute shot audio
add-key = Add Key
remove-key = Remove Key
remove-key-hint = Remove the selected key
key-section = Key
slow-out = Slow out
slow-in = Slow in

## Tabs (W2)

tab-direct = Direct
tab-audio = Audio
tab-lighting = Lighting
tab-cinematography = Cinematography
tab-moco = MOCO
tab-animation = Animation
tab-export = Export

## Status bar (U3)

status-camera-none = None connected
status-camera-connecting = { $name } (connecting…)
status-camera-connected = { $name } (connected)
status-camera-lost = { $name } (disconnected)
status-active = Active
status-active-take = { $scene }  /  { $shot }  /  Take { $take }
status-no-take = No active take
no-take-open-direct = Go to the Direct Tab
status-disk-frames = { $frames ->
    [one] { $frames } frame left
   *[other] { $frames } frames left
}
status-disk-free = { $size } free
status-disk-hint = { $free } free. At { $frame } per frame, there's room for about { $frames } more.
status-disk-hint-no-capture = { $free } free. Capture a frame in the active take to see how many more will fit.
status-pad-battery = Pad battery
status-pad-battery-hint = The control pad's battery is low. Plug the pad in to charge it.
status-film-complete = Film complete
status-film-percent-unknown = —
status-film-complete-hint = Percentage of the film recorded so far. Brick uses the actual length of finished scenes and script estimates for the rest.
status-film-recorded = Shot
status-film-recorded-hint = Total length of the chosen takes in scenes marked as done.

## Opening, creating, and copying projects (F3-F9)

open-project-title = Open Project
project-copy-name = { $name } copy
copying-project = Copying project…

## Errors shown in the main window (U5)

error-read-script = Could not import { $file }: { $error }
error-import-script = Could not finish importing the script: { $error }
error-read-settings = Could not read the application settings: { $error }
error-save-theme = Could not save the theme: { $error }
warning-stabilizer-on = Image stabilization was on for the last shot. It can shift the image between frames on a tripod. Turn it off on the lens.
error-keep-awake = Could not keep the computer awake: { $error }
keep-awake-reason = Animating a project
error-save-ui-scale = Could not save the UI scale: { $error }
error-save-viewer-monitor = Could not save the monitor picked for the viewer: { $error }
error-save-tab = Could not save the active tab: { $error }
error-save-settings = Could not save the settings: { $error }
error-save-animation = Could not save the Animation tab layout: { $error }
error-save-cinematography = Could not save the Cinematography preferences: { $error }
error-save-audio-layout = Could not save the Audio tab layout: { $error }
error-save-lighting-layout = Could not save the Lighting tab layout: { $error }
error-save-moco-layout = Could not save the MOCO tab layout: { $error }
error-save-guides = Could not save the project's composition guides: { $error }
error-create-menu-bar = Could not create the menu bar: { $error }
error-background-failed = A background task failed: { $error }
error-open-stopped = Could not finish opening the project.
error-open-project = Could not open the project: { $error }
error-last-project-missing = The last project, { $path }, no longer exists.
error-open-last-project = Could not open the last project, { $path }: { $error }
error-save-recent = Could not save the recent projects list: { $error }
error-disk-almost-full = { $frames ->
    [one] Disk almost full. There's room for about one more frame ({ $free } free). Free up space before you continue.
   *[other] Disk almost full. There's room for about { $frames } more frames ({ $free } free). Free up space before you continue.
}
error-disk-almost-full-no-capture = Disk almost full ({ $free } free). Free up space before you continue.
error-save-frame-rate = Could not save the frame rate: { $error }
error-rename-project = Could not rename the project: { $error }
error-empty-trash = Could not empty the trash: { $error }
error-restore = Could not restore the item: { $error }
error-clear-cache = Could not clear the cache: { $error }
error-open-bug-report = Could not open the bug report page: { $error }
error-open-feature-request = Could not open the feature request page: { $error }
error-not-a-project = { $path } has no project.conf file. Choose a Brick project folder.
error-capture-unfinished = The project closed before the camera finished capturing.
error-create-project = Could not create the project: { $error }
error-copy-stopped = The copy stopped unexpectedly.
error-open-copied-project = Could not open the copied project: { $error }
error-save-copy = Could not save a copy of the project: { $error }
error-save-last-camera = Could not save the last used camera: { $error }
error-unexpected-capture = The camera sent an unexpected capture.
error-test-shot-orphaned = The test shot was not saved because its shot no longer exists.
error-save-test-shot = Could not save the test shot: { $error }
error-frame-orphaned = The frame was not saved because its take no longer exists.
error-save-frame = Could not save the frame: { $error }
error-use-test-settings = Could not use the test shot's settings: { $error }
error-save-camera-settings = Could not save the camera settings: { $error }
error-save-orientation = Could not save the camera orientation: { $error }
error-add-audio = Could not add { $file }: { $error }
error-add-reference = Could not use { $file } as the reference video: { $error }
error-save-audio = Could not save the shot's audio: { $error }
error-replace-frame = Could not replace the frame. Brick added the new frame beside it: { $error }
error-save-dmx-devices = Could not save the DMX devices: { $error }
error-dmx-no-device = Choose a DMX device for { $light } and any other DMX light without one. Use Edit Light on the Lighting tab.
error-dmx-device = { $device }: { $error }
error-dmx-socket = Could not open a network socket for DMX: { $error }
error-dmx-send = Could not send DMX: { $error }
error-dmx-universe = Could not send DMX universe { $universe }: Art-Net's last is { $last }.
error-dmx-address = Could not find the DMX address { $address }.
error-dmx-no-port = Choose a serial port for the USB interface in DMX Devices on the Lighting tab.
error-dmx-unplugged = The DMX USB interface with serial number { $serial } is not connected.
error-dmx-open-port = Could not open the DMX interface on { $port }: { $error }
error-dmx-write-port = Could not send DMX to the interface on { $port }: { $error }
error-ha-not-set-up = Set up a server in Settings > Lighting to control { $light } and other Home Assistant lights.
error-ha-settings = Home Assistant lights are not set: { $error }
error-ha-no-server = No Home Assistant server is set up.
error-ha-https = This processor doesn't support HTTPS connections to Home Assistant. Use the server's local HTTP address, such as http://homeassistant.local:8123.
error-ha-address = Invalid Home Assistant server address: { $address }
error-ha-unreachable = Could not reach Home Assistant at { $address }: { $error }
error-ha-token = Home Assistant refused the access token. Check it in Settings.
error-ha-light = Home Assistant could not set { $entity } (status { $status }).
error-ha-status = Home Assistant returned status { $status }.
error-ha-answer = Could not read the Home Assistant response: { $error }

## Project picker (P2)

picker-recent = Recent projects
picker-no-recent = No recent projects
picker-no-recent-hint = Projects you create or open are listed here.
picker-missing = Missing
picker-open = Open
picker-remove = Remove from Recent Projects
picker-remove-hint = Remove this project from the list. Its files stay on disk.
picker-no-frames = No frames yet
# What a recent project holds: its frames, then how much of the film is
# recorded, such as "312 frames · 0:26 of about 1:40" (P2).
picker-held = { $frames } · { $length }
picker-length = { $recorded } of about { $total }
picker-opened-now = Just now
picker-opened-minutes = { $count ->
    [one] { $count } minute ago
   *[other] { $count } minutes ago
}
picker-opened-hours = { $count ->
    [one] { $count } hour ago
   *[other] { $count } hours ago
}
picker-opened-yesterday = Yesterday
picker-opened-days = { $count } days ago
picker-opened-date = { $date }

## New Project and Save Project As dialog (P3, F3, F6)

dialog-new-title = New Project
dialog-new-confirm = Create
dialog-save-as-title = Save Project As
dialog-save-as-confirm = Save Copy
dialog-save-as-explanation = Brick opens the copy and leaves the original unchanged.
dialog-name-hint = Name your project
dialog-browse = Browse…
dialog-choose-location = Choose a location
project-settings-title = Project Settings
project-settings-storage = Storage
project-settings-frame-rate-faster = Existing frames will play faster at { $fps } fps instead of { $was }.
project-settings-frame-rate-slower = Existing frames will play slower at { $fps } fps instead of { $was }.
project-settings-trash = Trash
project-settings-cache = Cache
project-settings-usage = { $files ->
    [one] 1 file
   *[other] { $files } files
} · { $size }
project-settings-usage-empty = Empty
project-settings-usage-unknown = Could not calculate the size: { $error }
project-settings-removed = Removed
project-settings-removed-note = You can restore scenes, shots, and takes removed on the Direct tab until you empty the trash.
project-settings-removed-scene = { $frames } · Scene · { $when }
project-settings-removed-shot = { $frames } · Shot in { $scene } · { $when }
project-settings-removed-take = { $frames } · { $scene } / { $shot } · { $when }
project-settings-restore = Restore
project-settings-restore-hint = Restore to the original location
project-settings-empty-trash = Empty Trash…
project-settings-empty-trash-confirm = { $files ->
    [one] Permanently delete 1 file?
   *[other] Permanently delete { $files } files?
}
project-settings-empty-trash-warning = This cannot be undone.
project-settings-delete = Delete Permanently
project-settings-clear-cache = Clear Cache
project-settings-save = Save
size-bytes = { $size } B
size-kb = { $size } KB
size-mb = { $size } MB
size-gb = { $size } GB
dialog-project-folder = Saved as { $path }
dialog-error-no-name = Enter a name for the project.
dialog-error-no-location = Choose a location for the project.
dialog-error-relative-location = The location must be a full path.
dialog-error-exists = { $path } already exists.

## Settings dialog (F21)

app-settings-title = Settings
app-settings-projects = Projects
app-settings-project-location-detail = Choose where to save new projects. Leave blank to use the default folder.
app-settings-backup = Backup folder
app-settings-backup-detail = Keep a second copy of the open project here, updated as you capture. Choose a folder on another drive.
app-settings-backup-none = No backup
app-settings-backup-off = Turn Off
app-settings-backup-off-hint = Stop backing up. Existing backups are kept.
app-settings-capture = Capture
app-settings-countdown = Countdown
app-settings-low-disk = Low disk space warning
app-settings-low-disk-detail = Show the remaining frame count in red when disk space falls below this many minutes of footage. Set to 0 to warn only when the disk is almost full.
app-settings-low-disk-tooltip = Up to 60 minutes at the project's frame rate.
app-settings-black-while-capturing = Black while capturing
app-settings-black-while-capturing-detail = Black out live view during capture so the screen doesn't light the set.
app-settings-webcams = Webcams
app-settings-anti-flicker = Anti-flicker
app-settings-anti-flicker-detail = Match the local power frequency to reduce flicker under artificial light. Default keeps the webcam's original setting.
app-settings-anti-flicker-default = Default
app-settings-anti-flicker-50 = 50 Hz
app-settings-anti-flicker-60 = 60 Hz
app-settings-activity-led-detail = On supported webcams, Off keeps the light dark even while streaming. Auto lights it while the camera is in use.
app-settings-activity-led-blink = Blink
app-settings-activity-led-auto = Auto
app-settings-frame-averaging-detail = Average webcam frames to reduce noise. Anything that moves will blur. This sets the default for new shots. Adjust individual shots on the Cinematography tab.
app-settings-dslrs = DSLRs
app-settings-camera-screen = Live view on the camera
app-settings-camera-screen-detail = Turn this off to keep the camera screen dark during live view. This saves battery power and keeps light off the set. Brick restores the screen setting afterward.
app-settings-turn-off-stabilizer = Turn off the stabilizer
app-settings-turn-off-stabilizer-detail = On a tripod, stabilization can shift the image between frames. Brick disables it while the camera is connected and restores it afterward. Some newer Canon cameras with RF lenses support this.
app-settings-stabilizer-warning = Warn when the stabilizer is on
app-settings-stabilizer-warning-detail = Warn after a capture if you need to turn off stabilization on the lens.
app-settings-capture-delay = Delay
app-settings-capture-delay-tooltip = Delay capture by up to 60 seconds. Set to 0 for immediate capture.
app-settings-capture-delay-detail = Give yourself time to clear the set before a frame or test shot. Press Capture again to cancel the countdown.
capture-countdown = Cancel ({ $seconds })
app-settings-remember-window = Remember window position
app-settings-remember-window-detail = Reopen Brick on the same monitor at the same position and size.
app-settings-power = Power
app-settings-keep-awake = Keep awake
app-settings-on = On
app-settings-off = Off
app-settings-scrub-audio = Hear frames while scrubbing
app-settings-scrub-audio-detail = Hear each frame as you drag or step through the Audio timeline.
app-settings-keep-awake-detail = Keep the screen and computer awake while a project is open so the camera stays connected. Closing a laptop lid can still put it to sleep.
app-settings-reopen-last-project = Reopen last project
app-settings-reopen-last-project-detail = Open the last project when Brick starts. Turn this off to start at the project picker.
app-settings-frame-rate-detail = Set the frame rate for new projects. You can change it later in Project Settings.
app-settings-sounds = Sounds
app-settings-playback = Playback
app-settings-playback-volume = Playback volume
app-settings-play-side = Playback resolution
app-settings-play-side-detail = Larger frames are sharper but slower to play.
app-settings-playback-volume-detail = Set playback volume for project audio and reference video on the Animation, Audio, and Export tabs. At 100%, you hear the original mix. Sound effects have a separate volume control.
app-settings-sound-effects = Sound effects
app-settings-sounds-enabled = Play sound effects
app-settings-sounds-enabled-detail = Play sounds when capture starts, when it finishes, and when you remove a frame.
app-settings-sounds-volume-detail = Set the volume for all sound effects. The default is 30%. At 100%, sounds play at their recorded volume.
app-settings-sound-preview-tooltip = Preview this sound
app-settings-sound-choose = Choose a sound for { $effect }
app-settings-sound-choose-tooltip = Choose a custom sound
app-settings-sound-reset-tooltip = Restore the default sound
sound-capture-start = Capture start
sound-capture-start-detail = Plays when Brick requests a frame or test shot, after any countdown.
sound-capture-done = Capture complete
sound-capture-done-detail = Plays when the camera finishes capturing a frame or test shot.
sound-frame-removed = Frame removed
sound-frame-removed-detail = Plays when you remove a frame from the timeline.
sound-unreadable = Could not load { $effect } from { $path } ({ $error }). Playing the default sound instead.
sound-builtin-unreadable = Could not read the default sound for { $effect }: { $error }
sound-unplayable = A sound effect cannot be played: { $error }
app-settings-reset = Default
app-settings-reset-tooltip = Use the default location: { $path }
app-settings-estimates = Script estimates
app-settings-seconds-per-page = Time per page
app-settings-seconds-suffix = { " " }s
app-settings-minutes-suffix = { " " }min
app-settings-seconds-per-page-detail = A script page usually runs about a minute. Fast action may take less time and silent scenes may take longer.
app-settings-lines-per-page = Lines per page
app-settings-lines-per-page-detail = A standard screenplay page has about 55 lines. Brick estimates scene lengths in eighths of a page.
app-settings-estimates-reset-tooltip = Reset to 60 seconds and 55 lines per page
app-settings-xsheet-column = { $column } column
app-settings-xsheet-reset-tooltip = Use default column titles
app-settings-xsheet-explanation = Set default X-sheet column titles. Leave a field blank to use Brick's title. To rename a column for one shot, click its title on the Animation tab.
app-settings-shortcuts-explanation = Assign up to three shortcuts per command. Each can use up to three keys together, plus Ctrl, Cmd, Alt, or Shift. Click a shortcut to remove it.
app-settings-general = General
app-settings-shortcut-add-tooltip = Click, then press and release the keys to add a shortcut
app-settings-shortcut-press = Press keys…
app-settings-shortcut-pressing = { $shortcut }…
app-settings-shortcut-press-tooltip = Press and release the keys or click to cancel
app-settings-shortcut-remove-tooltip = Remove this shortcut
app-settings-shortcut-reset-tooltip = Restore default shortcuts for this command
app-settings-shortcuts-reset-all = Reset All
app-settings-shortcuts-search = Search commands or keys
app-settings-shortcuts-no-match = No matching commands.
app-settings-shortcut-add = + Add
app-settings-shortcuts-reset-all-tooltip = Restore default shortcuts for all commands
app-settings-ha-address = Server
app-settings-ha-token = Access token
app-settings-ha-token-hint = Long-lived access token
app-settings-ha-test = Test
app-settings-ha-test-tooltip = Check the server address and token by requesting the list of lights
app-settings-ha-testing = Connecting…
app-settings-ha-answered = { $count ->
    [one] Connected. Found 1 light.
   *[other] Connected. Found { $count } lights.
}
app-settings-ha-explanation = Enter the Home Assistant URL, including http:// or https:// (for example, http://homeassistant.local:8123). For HTTPS, this computer must trust the server certificate. Create a long-lived access token at the bottom of your Home Assistant profile and paste it here. Brick saves the token on this computer only.

## File and Help menus

menu-file = File
menu-new-project = New Project…
menu-open-project = Open Project…
menu-open-recent = Open Recent
menu-save-project-as = Save Project As…
menu-project-settings = Project Settings…
menu-settings = Settings…
menu-close-project = Close Project
menu-quit = Quit
menu-quit-brick = Quit Brick
menu-no-recent = No Recent Projects
menu-clear-recent = Clear Menu
menu-recent-project = { $name }  —  { $path }
menu-view = View
menu-theme = Theme
menu-ui-scale = UI Scale
menu-full-screen-viewer = Full Screen Viewer
menu-viewer-off = Off
menu-viewer-monitor = { $name }  —  { $width } × { $height }
menu-viewer-disconnected = { $name }  —  Not Connected
menu-viewer-no-monitor = No Other Monitor
viewer-monitor-number = Monitor { $number }
viewer-window-title = Viewer
menu-capture-frames = { $count ->
    [one] { $count } Frame
   *[other] { $count } Frames
}
menu-capture-custom = Custom…
menu-window = Window
menu-help = Help
menu-documentation = Documentation
menu-keyboard-shortcuts = Keyboard Shortcuts
menu-report-bug = Report a Bug…
menu-request-feature = Request a Feature…
menu-open-log-folder = Open Log Folder
menu-about = About Brick

## Themes (U8, U9)

theme-black = Black
theme-dark-gray = Dark Gray
theme-light = Light
theme-high-contrast = High Contrast
theme-system = Match System

## Keyboard Shortcuts dialog (F13)

shortcuts-file-scope = Every tab
shortcuts-window-scope = Every tab, with a project open
shortcuts-rig = MOCO Rig
shortcuts-rig-scope = Everywhere, even in dialogs
shortcuts-audio-scope = Audio tab
shortcuts-lighting-scope = Lighting tab
shortcuts-cinematography-scope = Cinematography tab
shortcuts-moco-scope = MOCO tab
shortcuts-animation-scope = Animation tab
shortcuts-export-scope = Export tab
shortcut-new-project = New project
shortcut-open-project = Open project
shortcut-save-project-as = Save project as
shortcut-close-project = Close project
shortcut-switch-tab = Go to the { $tab } tab
shortcut-next-tab = Next tab
shortcut-previous-tab = Previous tab
shortcuts-none = No shortcut
shortcuts-or = or
shortcuts-hint = Press any shortcut to find what it does
shortcuts-holding = then press a key
shortcuts-found-none = Unassigned
shortcuts-found-many = { $count } commands, each on its own tab
shortcuts-searching = Type to search. Press Esc to try a shortcut.
shortcuts-search = Search, or press { $shortcut }
shortcuts-search-clear = Clear the search
shortcuts-no-match = Nothing matches “{ $search }”
shortcuts-no-match-detail = Try a key like Space or a word like frame.
shortcuts-this-tab = This tab
shortcuts-this-tab-tooltip = Current tab
shortcuts-change = Change Shortcuts…
shortcuts-change-tooltip = Open Keyboard Shortcuts in Settings
# A tooltip followed by the shortcuts that do the same, for example
# "Play or stop  (Space, K)".
shortcut-hint = { $action }  ({ $shortcut })
keymap-error-taken = { $shortcut } is already used for "{ $command }" ({ $group }). Remove it there first.
keymap-error-typing = { $shortcut } would interfere with typing. Shortcuts that work on every tab need Ctrl, Cmd, Alt, or a function key.
keymap-error-reserved = { $shortcut } is reserved for controllers.
keymap-error-full = { $count ->
    [one] A command can have only one shortcut.
   *[other] A command can have at most { $count } shortcuts.
}
shortcut-capture = Capture frame
shortcut-capture-frames = Capture { $count } frames
shortcut-capture-custom = Capture a number of frames
shortcut-capture-test-shot = Capture test shot
shortcut-play-stop = Play / stop
shortcut-remove-frame = Remove selected frame
shortcut-remove-previous-frame = Remove previous frame (press twice)
shortcut-replace-frame = Start or cancel frame replacement
shortcut-longer-hold = Hold the selected or last captured frame one frame longer
shortcut-shorter-hold = Hold the selected or last captured frame one frame shorter
shortcut-wider-frames = Make the timeline's frames wider
shortcut-narrower-frames = Make the timeline's frames narrower
shortcut-overlay = Toggle onion skinning or the difference view
shortcut-stronger-onion = Make onion skinning stronger
shortcut-fainter-onion = Make onion skinning fainter
shortcut-reset-onion = Reset onion skinning's opacity
shortcut-guides = Toggle the composition guides
shortcut-loop = Toggle loop
shortcut-last-frames = Toggle playing only the last frames
shortcut-more-last-frames = Play one more of the last frames
shortcut-fewer-last-frames = Play one fewer of the last frames
shortcut-high-res = Toggle high-resolution playback
shortcut-timeline = Collapse or expand the timeline
shortcut-xsheet = Show or hide the X-sheet
shortcut-reference = Show or hide the reference video
shortcut-drawing = Show or hide the drawing panel
shortcut-drawings = Show or hide all drawings
shortcut-notes = Show or hide the notes
shortcut-mute = Mute or unmute playback
shortcut-play-audio = Play / stop the shot's audio
shortcut-audio-last = End of the audio
shortcut-audio-remove = Remove the selected sound
shortcut-audio-earlier = Move the selected sound a frame earlier
shortcut-audio-later = Move the selected sound a frame later
shortcut-audio-lane-above = Select the sound above
shortcut-audio-lane-below = Select the sound below
shortcut-audio-deselect = Cancel a drag, or deselect the sound
shortcut-audio-previous-character = Pick the character above
shortcut-audio-next-character = Pick the character below
shortcut-audio-mouth = Mark or unmark mouth: { $mouth }
shortcut-play-lighting = Play / stop the lighting
shortcut-lighting-last = End of the shot
shortcut-lighting-add-key = Add a key for the selected light at the playhead
shortcut-lighting-remove = Remove the selected keys
shortcut-lighting-earlier = Move the selected keys a frame earlier
shortcut-lighting-later = Move the selected keys a frame later
shortcut-lighting-lane-above = Select the light above
shortcut-lighting-lane-below = Select the light below
shortcut-lighting-deselect = Cancel a drag, or deselect the keys or light
shortcut-lighting-select-all = Select all keys
shortcut-lighting-previous-key = Go to the previous key
shortcut-lighting-next-key = Go to the next key
shortcut-play-moco = Play / stop the timeline
shortcut-moco-increase = Increase the timeline position by one step
shortcut-moco-decrease = Decrease the timeline position by one step
shortcut-moco-earlier = Move the selected keys a frame earlier
shortcut-moco-later = Move the selected keys a frame later
shortcut-moco-lane-above = Select the axis above
shortcut-moco-lane-below = Select the axis below
shortcut-moco-add-key = Add a key for the selected axis at the playhead
shortcut-moco-move-rig = Move the rig to the playhead's frame
shortcut-moco-deselect = Cancel a drag, or deselect the keys

## The title card of About Brick and the project picker (F16, P2)

title-card-byline = An opinionated stop motion program
title-card-buddy = Make Buddy hop

## About Brick (F16)

about-version = Version
about-license = License
about-source = Source code
about-third-party = Third-party components ({ $count })
about-edsdk = Canon DSLR support uses the Canon EDSDK. This software is based in part on the work of the Independent JPEG Group.
error-open-in-browser = Could not open { $url } in the browser: { $error }

## Report a Bug and Open Log Folder (F14, F15)

error-no-log-dir = This system has no log directory.
error-open-log-folder = Could not open the log folder { $path }: { $error }
error-crashed-last-time = Brick closed unexpectedly. To report the crash, choose Help > Open Log Folder and attach { $file } to your report.

## Counts and names shared by several tabs

take-name = Take { $number }
count-scenes = { $count ->
    [one] { $count } scene
   *[other] { $count } scenes
}
count-shots = { $count ->
    [one] { $count } shot
   *[other] { $count } shots
}
count-takes = { $count ->
    [one] { $count } take
   *[other] { $count } takes
}
count-frames = { $count ->
    [one] { $count } frame
   *[other] { $count } frames
}
# A take's running time under a minute; longer takes are shown as 1:23.4.
duration-seconds = { $seconds } s

## Direct tab (W3)

default-scene-name = Scene { $number }
default-shot-name = Shot { $number }
direct-scenes = Scenes
direct-shots = Shots
direct-add-scene = Add Scene
direct-add-shot = Add Shot
direct-add-shot-disabled = Select a scene to add a shot.
direct-new-take = New Take
direct-no-scenes = Every film starts with a scene.
direct-no-scenes-detail = Add the first one, or import a script to list them all.
direct-no-shots = This scene is ready for its first shot.
direct-no-shots-detail = Each setup of the camera is a shot.
direct-no-takes = This shot is ready for its first take.
direct-no-takes-detail = Captured frames go in a take. Start another to try the shot again.
direct-select-shot = Select a shot to see its takes.
direct-badge-active = ACTIVE
direct-badge-chosen = CHOSEN
direct-make-active = Make Active
direct-make-active-hint = Capture and play back frames in this take.
direct-active-take = Active take
direct-active-take-note = Capture and playback use this take.
direct-mark-chosen = Mark as Chosen Take
direct-clear-chosen = Clear Chosen Take
direct-chosen-hint = Export uses the chosen take of each shot.
direct-chosen-take = Chosen take
direct-none = None
direct-project = Project
direct-select-something = Select a scene, shot, or take to edit it.
direct-shot-number = Shot { $scene }.{ $shot }
direct-duration = Duration
direct-notes = Notes
direct-notes-hint-scene = Click here and type scene notes about the set, props, or lighting.
direct-notes-hint-shot = Click here and type shot notes about framing or movement.
direct-notes-hint-take = Click here and type take notes about what worked and what to change.
direct-notes-tutorial =
    Notes are Markdown, styled as you type:
    ## Hashes start a heading
    - A dash starts a list item
    Wrap words for **bold**, *italics*, ~~strikethrough~~, or `code`
    > A greater-than sign starts a quote
direct-move-up = Move Up
direct-move-down = Move Down
direct-remove-scene = Remove Scene…
direct-remove-shot = Remove Shot…
direct-remove-take = Remove Take…
direct-import-script = Import Script…
direct-import-script-hint = Create or update the scene list from a Fountain, Final Draft, Fade In, Highland, Celtx, PDF, Word, OpenDocument, RTF, or plain text script.
direct-script-scene = Script scene
direct-shot-scene = Scene
direct-shot-scene-hint = Move the shot, its takes, and its test shots to another scene. You can also drag the shot in the scene list.
direct-badge-done = DONE
direct-script = Script
direct-estimate = Estimate
direct-estimate-hint = Based on the scene's length in the script. Adjust estimates in Settings.
direct-script-not-in-draft = This scene isn't in the latest script.
direct-script-no-copy = Import the script again to read this scene. The project has no saved copy.
direct-script-failed = Could not read the saved script: { $error }
direct-chosen-takes = Chosen takes
direct-chosen-of = { $chosen } of { $shots ->
    [one] { $shots } shot
   *[other] { $shots } shots
}
direct-recorded = Recorded
direct-done-note = The film length includes this scene's recorded duration.
direct-mark-done = Mark Scene as Done
direct-mark-done-hint = Use the scene's recorded duration in the film length.
direct-mark-done-disabled = Choose a take for each shot before marking this scene as done.
direct-mark-not-done = Mark Scene as Not Done
direct-mark-not-done-hint = Use the script estimate for this scene again.
film-length = Film length
film-length-total = About { $length }
film-length-total-hint = Brick uses the recorded length of finished scenes and script estimates for the rest.
film-length-recorded = { $length } recorded · { $done } of { $scenes ->
    [one] { $scenes } scene
   *[other] { $scenes } scenes
} done
film-length-empty = Import a script to estimate the film length or mark scenes as done to count recorded footage.
film-length-unknown = { $count ->
    [one] { $count } scene has no estimate
   *[other] { $count } scenes have no estimate
}
film-length-unknown-hint = The film length excludes unfinished scenes with no script estimate.
film-scene = Scene { $number } · { $name }
film-scene-recorded = Recorded: { $length }

script-import-title = Import Script
script-filter = Film scripts
script-reading = Reading script…
script-found = { $count ->
    [one] The script has { $count } scene.
   *[other] The script has { $count } scenes.
}
script-up-to-date = The scene list already matches the script.
script-summary = { $new ->
    [one] { $new } new scene
   *[other] { $new } new scenes
}, { $renamed } renamed, { $kept } not in the script.
script-import-note = Brick saves a copy of the script and sorts scenes in script order. Unlisted scenes keep their shots and takes and stay after the scene they followed.
script-new-draft = The scene list matches. Import to save the revised script in the project.
script-estimate = { $eighths ->
    [8] 1 page
   *[other] { $pages } pages
} · about { $length }
script-import-confirm = Import
script-change-new = NEW
script-change-renamed = RENAMED
script-change-not-in-script = NOT IN SCRIPT
script-renamed-from = Was “{ $name }”
script-read-stopped = Reading the script stopped unexpectedly.
script-unsupported = .{ $extension } files cannot be imported. Supported script formats: { $supported }
script-unreadable = The file could not be read as a script: { $error }
script-no-content = the file contains no script text
script-too-large = the file is larger than a script can be
script-no-scenes = No scene headings found. Check for headings like INT. or EXT.
error-save-changes = Could not save changes: { $error }

## Export tab (W6)

export-film = Whole film
export-no-chosen = NO CHOSEN TAKE
export-title = Exporting
export-chosen-explanation = Export the chosen take of each shot.
export-take-explanation = Export only this take, even if another take is chosen.
export-skipped = { $count ->
    [one] This shot has no chosen take. Export will skip it.
   *[other] These { $count } shots have no chosen take. Export will skip them.
}
export-takes-hint = Select a take for each shot. It becomes the chosen take for that shot. Click a shot to open it on the Direct tab.
export-no-chosen-option = No chosen take
export-no-takes = No takes yet
export-skipped-link-hint = Show this shot on the Direct tab
export-format = Format
export-format-original = Original
export-format-jpeg = JPEG
export-format-png = PNG
export-original-hint = Copy the original RAW or JPEG files without changes.
export-resolution = Resolution
export-full-resolution = Full resolution
export-height = { $height } pixels high
export-resolution-hint = Scale down taller frames to this height. Keep the aspect ratio and leave smaller frames unchanged.
export-destination = Destination
export-destination-hint = Export folder
export-destination-rule = Choose an empty folder outside the project. Brick creates the folder if needed.
export-choose-destination = Choose a folder to export to
export-start = Export
export-running = Exporting frames…
export-canceling = Canceling and removing the exported frames…
export-progress = { $done } of { $total } frames
export-done = { $count ->
    [one] Exported { $count } frame to { $path }.
   *[other] Exported { $count } frames to { $path }.
}
export-canceled = Export canceled. Brick removed the exported frames.
export-error-nothing = There are no frames to export.
export-error-no-destination = Choose a folder to export to.
export-error-relative-destination = The destination must be a full path.
export-error-parent-destination = The destination can't have “..” in it.
export-error-inside-project = { $path } is inside the project. Export to a folder outside it.
export-error-not-empty = { $path } isn't empty. Choose an empty folder.
export-error-read = Could not read { $path }: { $error }
export-error-write = Could not write { $path }: { $error }
export-error-stopped = The export stopped unexpectedly.
export-error-failed = Could not export: { $error }
export-error-sound = Could not read the sound { $path }: { $error }
# How much room an export takes (EX13).
export-size = Size
export-size-about = About { $size }
export-size-working = Calculating size…
export-size-unknown = Unknown
export-free-space = { $size } free on this disk
# A number of bytes, for example "1.4 GB". The units are B, KB, MB, GB, and
# TB.
export-bytes = { $number } { $unit }
export-error-no-room = Not enough disk space. Export requires { $needed }. Only { $free } is available.
# Shown before an export of frames whose original files are gone.
export-warning-previews = { $count ->
    [one] The original of one frame is missing. Its preview, about 2K, will be exported instead.
   *[other] The originals of { $count } frames are missing. Their previews, about 2K, will be exported instead.
}
export-warning-no-room = Export may exceed the available space. Estimated size is { $needed }, with { $free } free.

## The Export tab's preview (EX11, EX12)

export-preview-empty = Nothing to play
export-preview-empty-detail = Capture frames for these shots to see them here.
export-preview-empty-skipped = Click a shot in the filmstrip to choose a take on the Direct tab.
export-preview-unreadable = This frame could not be read
export-play-hint = Play the frames to export with audio. At the end, click to replay.
export-last-hint = Go to the last frame
export-reading-sound = Reading the shots' audio…
# A shot left out of the export, in the filmstrip, for example
# "1.3  Opening / Wide shot".
export-missing-hint = { $shot } has no chosen take and won't export. Click to choose a take on the Direct tab.

## Removing a scene, shot, or take (DT7, P8)

remove-scene-title = Remove scene “{ $name }”?
remove-scene-body = The scene, its { $shots ->
    [one] { $shots } shot
   *[other] { $shots } shots
}, and all of their takes move to the project trash.
remove-shot-title = Remove shot “{ $name }”?
remove-shot-body = The shot and its { $takes ->
    [one] { $takes } take
   *[other] { $takes } takes
} move to the project trash.
remove-take-title = Remove take { $number }?
remove-take-body = The take and its { $frames ->
    [one] { $frames } frame
   *[other] { $frames } frames
} move to the project trash.
remove-trash-note = You can restore items in Project Settings until you empty the trash.
remove-confirm = Move to Trash
loading = Loading…

## Camera settings (CT1, C10)

setting-resolution = Resolution
setting-shutter-speed = Shutter speed
setting-aperture = Aperture
setting-iso = ISO
setting-gain = Gain
setting-hdr = HDR
setting-white-balance = White balance
setting-tint = Tint
setting-picture-style = Picture style
setting-drive-mode = Drive mode
setting-focus = Focus
setting-zoom = Zoom
setting-field-of-view = Field of view
setting-show-mode = Show Mode
setting-activity-led = Activity LED
setting-activity-led-in-sentence = activity LED
setting-brightness = Brightness
setting-contrast = Contrast
setting-saturation = Saturation
setting-vibrance = Vibrance
setting-sharpness = Sharpness
setting-frame-averaging = Frames averaged
# The setting's name in the middle of a sentence, such as "Drag to change
# shutter speed."
setting-resolution-in-sentence = resolution
setting-shutter-speed-in-sentence = shutter speed
setting-aperture-in-sentence = aperture
setting-iso-in-sentence = ISO
setting-gain-in-sentence = gain
setting-hdr-in-sentence = HDR
setting-white-balance-in-sentence = white balance
setting-tint-in-sentence = tint
setting-picture-style-in-sentence = picture style
setting-drive-mode-in-sentence = drive mode
setting-focus-in-sentence = focus
setting-zoom-in-sentence = zoom
setting-field-of-view-in-sentence = field of view
setting-show-mode-in-sentence = Show Mode
setting-brightness-in-sentence = brightness
setting-contrast-in-sentence = contrast
setting-saturation-in-sentence = saturation
setting-vibrance-in-sentence = vibrance
setting-sharpness-in-sentence = sharpness
setting-frame-averaging-in-sentence = frames averaged

## Cinematography tab (W4)

cine-compare = Compare
cine-compare-hint = Compare the selected test shot with live view or another test.
cine-source-test = Test { $number }
cine-source = { $letter } · { $source }
cine-source-pick = Choose picture { $letter }
cine-source-show = Show picture { $letter }
cine-side = Side by side
cine-wipe = Wipe
cine-wipe-hint = Drag across the picture to move the divider.
cine-flip = Flip
cine-flip-hint = Click picture A or B to switch between them
cine-difference-hint = Matching pixels appear black. Brighter areas show larger changes.
cine-monitor = Monitor
cine-monitor-toggle = Show or hide the selected monitoring aids
cine-monitor-hint = Adjust focus peaking and zebras
cine-peaking-hint = Highlight sharp edges in the selected color
cine-zebras-hint = Stripe areas where any color channel reaches the threshold
cine-peak-color = Highlight edges in { $hex }
cine-custom-color = Pick a custom highlight color
cine-monitor-reset = Double-click to reset to { $value }
cine-peaking = Focus peaking
cine-sensitivity = Sensitivity
cine-zebras = Zebras
cine-threshold = Threshold
cine-flicker-menu = Flicker test options
cine-flicker-title = Flicker test
cine-flicker = Run Test
cine-flicker-disabled = Select a take and connect a camera. Wait for any countdown or capture to finish.
cine-flicker-hint = Keep the set still. Brick takes a series of pictures without saving them to the project.
cine-pictures = pictures
cine-flicker-count = Number of pictures (2–50)
cine-flicker-progress = { $done } / { $total }
cine-flicker-failed = Flicker test stopped. Could not read matching previews.
cine-flicker-range = Range
cine-flicker-luma = Luma
cine-flicker-mean = Mean luma
cine-flicker-samples = { $count } pictures
cine-flicker-range-hint = Difference between the highest and lowest mean luma values (0–255).
cine-flicker-point = Picture { $number } · Mean luma { $luma } / 255
cine-flicker-local = Local RGB range · { $value } / 255
cine-flicker-heat = Variation
cine-flicker-play = Play at { $fps } fps
cine-flicker-stop = Stop Playback
cine-flicker-map-hint = Warmer colors show more variation. Each area shows the largest change in any RGB channel (0–255).
cine-flicker-clear = Clear results
cine-compare-disabled = Select a test shot to compare it with live view or another test.
cine-zoom-level = { $level }×
cine-depth-of-field = Depth of field
cine-depth-of-field-hint = Preview focus at the capture aperture. The usual wide-open view is brighter but shows less depth of field.
guides = Guides
guides-pick = Choose the aspect ratio and guides
guides-aspect = Aspect ratio
guide-thirds = Thirds
guide-center = Center
guide-none = No guide
cine-guides-hint = Show composition guides. Brick saves them with the project and shares them with the Animation tab.
guide-aspect-hint = Shade the area outside this aspect ratio. Brick saves the setting for both Cinematography and Animation.
guide-shade = Bars
guide-shade-hint = Adjust the shading outside the frame. At full opacity, the cropped image fills the viewer. Double-click to reset.
guide-safe = Broadcast safe
guide-safe-hint = Action safe (solid, 93%) and title safe (dashed, 90%) areas
cine-test-unreadable = Could not show test shot { $number }
cine-test-shots = Test shots
cine-test-shots-none = Take a test shot to check lighting and exposure. Test shots stay separate from takes.
cine-unreadable = Unreadable
cine-camera-settings = Camera settings
cine-scopes = Scopes
cine-scopes-none = No picture
cine-scopes-hide = Collapse scopes
cine-scopes-hide-hint = Hide scopes and pause measurement
cine-scopes-show = Expand scopes
cine-scopes-show-hint = Show scopes and resume measurement
cine-scopes-resize-hint = Drag to resize the scopes. Double-click to reset their height.
cine-scopes-failed = Could not read the picture: { $reason }
cine-scope-histogram = Histogram
cine-scope-histogram-hint = Pixel counts by brightness, from black on the left to white on the right. Gray shows overall brightness. The lines show red, green, and blue.
cine-scope-waveform = Waveform
cine-scope-waveform-hint = Brightness across the image from left to right. Black is at the bottom and white is at the top.
cine-scope-parade = Parade
cine-scope-parade-hint = Red, green, and blue waveforms side by side. Uneven levels in a neutral area indicate a color cast.
cine-scopes-crushed = Crushed { $percent }
cine-scopes-crushed-hint = Percentage of pure black pixels with no shadow detail.
cine-scopes-blown = Blown { $percent }
cine-scopes-blown-hint = Percentage of pixels with at least one color channel at full brightness.
cine-settings-no-camera = Connect a camera to change its settings.
cine-image = Image
cine-lens = Lens
cine-orientation = Orientation
cine-upside-down = Upside down
cine-upside-down-hint = Rotate live view and captured frames 180° for an upside-down camera. Original files stay unchanged.
cine-mirrored = Mirrored
cine-mirrored-hint = Flip live view and captured frames horizontally when shooting through a mirror. Original files stay unchanged.
cine-lens-focus = Lens focus
cine-lens-focus-disabled = Use live view to adjust lens focus.
cine-focus-small = a small step
cine-focus-medium = a medium step
cine-focus-large = a large step
cine-focus-nearer = Focus nearer by { $step }
cine-focus-farther = Focus farther by { $step }
cine-autofocus = AF
cine-autofocus-hint = Focus once at the center of the image or zoomed area. Capture never triggers autofocus.
cine-slider-default = Double-click to reset to { $value }.
cine-frame-averaging-hint = Average webcam frames to reduce noise. Anything that moves during capture will blur.
cine-no-take = Activate a take on the Direct tab to adjust camera settings and take test shots.
cine-test-shot = Test shot
cine-capture-test-shot = Capture Test Shot
cine-capture-test-shot-disabled = Connect a camera and activate a take.
cine-iso-value = ISO { $value }
cine-ev = { $stops } EV
cine-ev-unknown = — EV
cine-ev-hint = Exposure relative to the shot. Click to reset to 0 EV.
cine-ruler-locked = { $setting } is locked.
cine-ruler-drag = Drag to change { $setting }.
cine-ruler-trade = Drag to balance { $first } and { $second } without changing exposure.
cine-ruler-link = Drag to adjust { $first } and { $second } together. Click to link them by locking { $other }.
cine-ruler-unlink = Drag to adjust { $first } and { $second } together. Click to unlink them.
cine-ruler-step-left = Move { $first } and { $second } one step left at the same exposure.
cine-ruler-step-right = Move { $first } and { $second } one step right at the same exposure.
cine-ruler-auto = Auto
cine-lock = Lock { $setting } to adjust the other two settings at a constant exposure
cine-unlock = Unlock { $setting }
cine-no-camera = No camera
cine-no-cameras = No cameras detected
cine-choose-camera = Choose a camera
cine-connecting = Connecting…
cine-disconnected = Disconnected: { $reason }
cine-test-shot-number = Test shot { $number }
cine-test-no-settings = No camera settings were recorded with this test shot.
cine-test-shot-uses = The shot uses { $value }.
cine-test-shot-uses-camera = The shot uses the camera's value.
cine-use-settings = Use These Settings
cine-use-settings-hint = Apply these settings to the shot and camera.
cine-use-settings-disabled = The shot already uses these settings.
cine-setting-value = { $setting }: { $value }
cine-pane-test = TEST { $number }
cine-live-no-camera-detail = Choose a camera from the list on the right.
cine-live-lost = { $name } is disconnected
cine-live-lost-detail = { $reason } Brick reconnects when the camera is available.

## Camera errors (C6, C7, U5)

camera-error = { $error }.
camera-error-context = { $context }: { $error }
camera-set-failed = Could not set { $setting } to { $value }: { $error }
camera-capture-failed = The capture failed: { $error }
camera-reply-timeout = The camera did not respond in time.
camera-backend-stopped = The camera backend stopped.
camera-not-connected = The camera is not connected.
camera-disconnected = The camera was disconnected.
camera-unsupported-setting = This camera does not offer { $setting } { $value }.
camera-focus-unsupported = Brick can't control focus on this camera.
camera-focus-failed = Could not adjust focus: { $error }
camera-depth-of-field-unsupported = This camera cannot preview the depth of field.
camera-depth-of-field-failed = Could not preview the depth of field: { $error }
camera-live-view-failed = Could not start live view: { $error }
camera-live-view-off = Live view is off.
camera-no-live-view-frame = No live view frame
camera-unreadable-live-view = Unreadable live view frame: { $error }
camera-no-final-quality = Choose a RAW or JPEG resolution on the Cinematography tab.
camera-no-image = The camera sent no RAW file or JPEG.
camera-file-cut-off = The camera's file didn't arrive whole. Capture the frame again.
camera-raw-cut-off = The camera's RAW file didn't arrive whole. Capture the frame again.
camera-raw-without-jpeg = The RAW file has no embedded JPEG preview.
camera-incomplete-jpeg = The camera sent an incomplete JPEG.
camera-unreadable-capture = The captured image could not be read: { $error }
camera-turn-failed = Could not orient the image to match the camera.
camera-webcam-not-connected = The webcam is not connected.
camera-webcam-disconnected = The webcam was disconnected.
camera-webcam-not-allowed-windows = Brick is not allowed to use the camera. Allow desktop apps to use it in Settings > Privacy & security > Camera.
camera-webcam-in-use = Another program is using the webcam. Close it and try again.
camera-webcam-open-failed = Could not open the webcam
camera-webcam-start-failed = Could not start the webcam
camera-webcam-stop-failed = Could not stop the webcam
camera-webcam-stopped = The webcam stopped
camera-webcam-not-streaming = The webcam is not streaming.
camera-webcam-no-picture = The webcam sent no picture
camera-webcam-unreadable-frame = The webcam sent an unreadable frame.
camera-webcam-unreadable-frame-error = The webcam sent an unreadable frame: { $error }
camera-webcam-averaging-size-changed = The webcam changed resolution during frame averaging.
camera-webcam-unsupported-resolution = This webcam does not support the resolution { $value }.
camera-webcam-refused-resolution = The webcam refused the resolution
camera-webcam-chose-resolution = The webcam chose { $chosen } instead of { $value }.
camera-webcam-unsupported-setting = This webcam does not support { $setting } { $value }.
camera-webcam-refused-setting = The webcam refused the setting
camera-webcam-no-format = the webcam has no supported image format
camera-webcam-refused-format = the webcam would not send { $format }
camera-webcam-short-answer = the webcam sent an incomplete response
camera-webcam-no-control = the webcam does not have this control
camera-webcam-no-restart = the webcam didn't resume streaming after the change
camera-simulated-name = Simulated camera
camera-simulated-neon-city-name = Simulated camera (neon city)
camera-simulated-moon-base-name = Simulated camera (moon base)
camera-simulated-missing = No simulated camera called { $id }.
camera-simulated-unsupported = The simulated camera does not support { $setting } { $value }.
camera-simulated-wrong-size = The simulated image has the wrong size.

## Canon DSLRs (C3)

canon-not-installed = This build of Brick has no Canon DSLR support.
canon-stopped = The Canon SDK stopped: { $reason }.
canon-busy = The camera is busy.
canon-in-use = The camera is in use by another program, such as EOS Utility or Image Capture.
canon-focus-failed = The camera could not focus.
canon-mirror-locked = The camera's mirror is locked up.
canon-cleaning-sensor = The camera is cleaning its sensor.
canon-no-card = The camera needs a memory card to take pictures.
canon-card-problem = The camera's memory card has a problem.
canon-card-locked = The camera's memory card is write protected.
canon-no-lens = No lens is attached to the camera.
canon-lens-manual-focus = Set the lens switch to AF so Brick can control focus.
canon-sdk-error = Canon SDK error { $code }.

## Animation tab (W5)

anim-no-take = Activate a take on the Direct tab to animate it.
anim-no-camera = Connect a camera on the Cinematography tab to capture frames.
anim-play-hint = Play or stop
anim-live = Live
anim-loop = Loop
# A toggle that plays only the most recent frames, such as "Last 12". How
# many is set in the menu beside it.
anim-last = Last { $count }
anim-last-hint = { $count ->
    [one] Play only the most recent frame
   *[other] Play only the most recent { $count } frames
}
anim-last-pick = Set how many recent frames to play
anim-last-frames-hint = Number of recent frames to play
anim-last-black = End on black
anim-last-black-hint = End playback on a black frame and keep it on screen
anim-high-res = High resolution
anim-high-res-hint = Play the captured images instead of the live view frames
anim-onion = Onion skin
anim-onion-hint = Show earlier frames over live view
anim-onion-frames-hint = How many earlier frames to show
anim-opacity-hint = Adjust the opacity of earlier frames over live view. Double-click to reset
anim-difference-hint = Show only what changed since the previous frame
anim-overlay-pick = Choose the overlay and set up onion skinning
anim-onion-opacity = Opacity
anim-onion-frames = Earlier frames
anim-guides-hint = Show composition guides. Brick saves them with the project and shares them with the Cinematography tab.
# The position readout under the viewer. The timecode is hours, minutes,
# seconds, and frames, each given as two digits.
anim-timecode = { $hours }:{ $minutes }:{ $seconds }:{ $frames }
# Labels on the ruler above the timeline: the live view card, and the start
# of each second at the project frame rate.
anim-ruler-live = LIVE
anim-ruler-seconds = { $seconds }s
anim-capture = Capture
anim-capture-replace = Replace { $frame }
anim-capture-waiting-rig = Waiting for rig { $seconds } s
anim-rig-moving = MOCO rig moving · { $seconds } s
anim-rig-holding = Capture waits for the rig · { $seconds } s
anim-capture-hint = Capture a frame at the capture point
anim-capture-disabled = Connect a camera to capture a frame.
anim-capture-series = Stop ({ $taken }/{ $total })
anim-frames-title = Capture frames
anim-frames-unit = { $count ->
    [one] frame
   *[other] frames
}
anim-frames-hint = Number of frames
anim-frames-seconds-unit = { $count ->
    [0] seconds
    [one] = 1 frame
   *[other] = { $count } frames
}
anim-frames-seconds-tip = Type s or + for seconds. 2s is { $count } frames at { $fps } fps.
anim-frames-presets = Common counts
anim-frames-note = { $count ->
    [one] One frame at the capture point, { $seconds } s at { $fps } fps.
   *[other] { $count } frames in a row at the capture point, { $seconds } s at { $fps } fps.
}
anim-frames-range = Enter 1 to { $max } frames or a duration like 2s.
anim-frames-capture = { $count ->
    [one] Capture 1 Frame
   *[other] Capture { $count } Frames
}
anim-missing-frame = Missing frame
anim-missing-frame-detail = This frame's image could not be read.
anim-frame-unreadable = Could not show frame { $frame }
anim-preparing = Preparing playback  { $done } / { $total }
anim-no-live-view = No live view
anim-no-live-view-detail = Choose a camera on the Cinematography tab.
anim-tag-hold = HOLD
# Over a frame's holds in the timeline: how many frames it and its holds make.
anim-hold-length = Hold ×{ $count }
anim-tag-capturing = CAPTURING
anim-tag-inserts-at = INSERTS AT { $frame }
anim-tag-replaces = REPLACES { $frame }
anim-tag-difference = DIFFERENCE FROM FRAME { $frame }
anim-tag-difference-none = DIFFERENCE  ·  NO EARLIER FRAME
anim-hide-timeline = Collapse timeline
anim-hide-timeline-hint = Collapse the timeline to give the viewer more room
anim-show-timeline = Expand timeline
anim-show-timeline-hint = Show timeline frames
anim-show-xsheet-hint = Plan the shot frame by frame beside the viewer
anim-hide-xsheet-hint = Hide the X-sheet to give the viewer more room
xsheet-show = Show X-sheet
xsheet-show-hint = Plan the shot frame by frame beside the details
xsheet-hide = Hide X-sheet
xsheet-hide-hint = Hide the X-sheet to give the timeline more room
notes-show = Show notes
notes-show-hint = Edit notes for the active scene, shot, and take
notes-hide = Hide notes
notes-hide-hint = Hide notes to make more room
notes-placeholder-scene = Add scene notes…
notes-placeholder-shot = Add shot notes…
notes-placeholder-take = Add take notes…
error-save-notes-layout = Could not save the notes layout: { $error }
anim-show-drawing = Show drawing panel
anim-show-drawing-hint = Draw lines, curves, and spacing charts over the viewer as references
anim-hide-drawing = Hide drawing panel
anim-hide-drawing-hint = Hide the panel and keep drawings visible
anim-show-reference = Show reference video
anim-show-reference-hint = Show the reference video at the current frame
anim-hide-reference = Hide reference video
anim-hide-reference-hint = Hide the reference video
anim-reference-pick = Choose where the reference video is shown
anim-reference-beside = Beside the viewer
anim-reference-beside-hint = Show the reference video in place of the X-sheet
anim-reference-window = In its own window
anim-reference-window-hint = Open the reference video in a separate window you can move to another screen
anim-unmute = Unmute
anim-hide-waveform = Hide waveform
anim-hide-waveform-hint = Hide the waveform to give the viewer more room
anim-show-waveform = Show waveform
anim-show-waveform-hint = Show the audio waveform below the frames
anim-waveform-resize-hint = Drag to resize the waveform. Double-click to reset its height
anim-hold = Hold
anim-hold-hint = Hold this image for one more frame without copying it
anim-move-left = Move Left
anim-move-left-hint = Move this frame and its holds one place earlier
anim-move-right = Move Right
anim-move-right-hint = Move this frame and its holds one place later
anim-remove = Remove
anim-replace = Replace
anim-replace-hint = Recapture this frame and keep its holds. Live view first shows the set with the lights and rig set for this frame.
anim-replace-cancel-hint = Cancel replacement and restore the capture point
anim-replacing = Replacing frame { $frame }
anim-remove-hint = Move this frame to the project trash
anim-frame-width = Frame width
anim-frame-width-hint = Narrow the frames to fit more on the timeline. Double-click for full width
anim-capture-at-end = Capture at End
anim-capture-at-end-hint = New frames go after the last frame
anim-capturing-before = Capturing before frame { $frame }
anim-hold-frame = Hold Frame
anim-capture-after = Capture After This Frame
anim-replace-frame = Replace This Frame
anim-remove-frame = Remove Frame
anim-no-frames = No frames yet. Press Enter to capture the first one.
anim-live-card-hint = Drag live view to change where the next frame goes.
anim-missing = Missing
anim-frame-card-hint = Frame { $frame }, image { $image }. Drag to move the frame and its holds. Drag the right edge of the last hold to adjust duration. Right-click for more.
error-change-frames = Could not change the frames: { $error }
error-undo = Could not undo: { $error }
error-redo = Could not redo: { $error }
error-history-out-of-date = the take changed outside the undo history.
error-audio-history-out-of-date = the shot's audio changed outside the undo history.
error-drop-not-audio = { $file } isn't an audio or video file.
error-drop-videos = Drop one video at a time. Each shot can have one reference video.

## Audio tab (W8)

audio-no-take = Activate a take on the Direct tab to add audio to the shot.
audio-empty = This shot has no sound yet.
audio-empty-detail = Add dialogue or music to animate to. You can also drop audio or a reference video here.
audio-drop = Drop audio to start at frame { $frame } or drop a reference video
audio-add = Add Audio…
audio-add-hint = Add audio at the playhead
audio-add-title = Add Audio
audio-files = Audio files
audio-set-reference = Set Reference Video…
audio-replace-reference = Replace Reference Video…
audio-reference-hint = Choose a reference video. Brick moves the previous video to the project trash.
audio-videos = Videos
audio-importing = { $count ->
    [one] Adding 1 file…
   *[other] Adding { $count } files…
}
audio-stop = Stop
audio-play-hint = Play audio from the playhead. At the end, click to replay.
audio-stop-hint = Stop without moving the playhead
audio-previous-hint = Step back a frame and hear it
audio-next-hint = Step forward a frame and hear it
audio-last-hint = Go to the last frame of the audio
audio-fit-hint = Zoom to show the whole shot
audio-zoom-hint = Pinch or hold Ctrl (Cmd on macOS) and scroll to zoom at the pointer. Double-click to reset.
audio-ruler-hint = Click to move the playhead or drag to hear each frame
audio-lane-hint = Drag to change the start frame
audio-starts-on = Starts on frame { $frame }
audio-mix = Mix
audio-mix-hint = The combined audio for this shot. Click to move the playhead.
audio-mouths = Mouths
audio-mouths-empty = Pick a mouth from the chart to mark it at the playhead
audio-character = Character { $number }
audio-character-hint = Click to mark mouths for this character. Drag up or down to reorder
audio-character-name-hint = The character's name
audio-add-character = Add Character
audio-add-character-hint = Add another character who speaks in this shot
audio-remove-character = Remove Character
audio-remove-character-hint = Remove this character and their mouths. Undo restores them.
audio-mouth-title = Mouth
audio-mouth-mark-hint = Click to mark it at the playhead
audio-mouth-unmark-hint = Click to remove this mark
audio-mouth-drag-hint = Drag to move this mark to another frame
# The mouths of the chart, by the sounds made with each, and the few letters
# each is labeled with.
mouth-on-frame = { $mouth } on frame { $frame }
mouth-ai = A, I
mouth-ai-letters = AI
mouth-e = E
mouth-e-letters = E
mouth-o = O
mouth-o-letters = O
mouth-u = U
mouth-u-letters = U
mouth-consonant = C, D, G, K, N, R, S, Th, Y, Z
mouth-consonant-letters = CDG
mouth-fv = F, V
mouth-fv-letters = FV
mouth-l = L
mouth-l-letters = L
mouth-mbp = M, B, P
mouth-mbp-letters = MBP
mouth-wq = W, Q
mouth-wq-letters = WQ
mouth-rest = Rest
mouth-rest-letters = Rest
audio-take-end = Take: { $count ->
    [one] 1 frame
   *[other] { $count } frames
}
audio-planned-end = Planned: { $count ->
    [one] 1 frame
   *[other] { $count } frames
}
audio-select-hint = Select audio or a reference video on the timeline to edit it.
audio-length = { $length } ({ $frames ->
    [one] 1 frame
   *[other] { $frames } frames
})
audio-reading = Reading…
audio-placement = Placement
audio-level = Level
audio-overview-hint = Click or drag to hear the audio at the playhead
audio-starts = Starts on frame
audio-starts-hint = Set the start frame. Values below 1 start playback partway through the clip.
audio-ends = Ends on frame
audio-ends-hint = The last audible frame. Change the start frame to shift the end.
audio-volume-hint = 100% is the recorded volume. Double-click to reset
audio-header-volume-hint = 100% is the recorded volume. Drag or click to enter a value
audio-volume-left-out-hint = Include this clip in the mix to adjust its volume
audio-its-audio = Video sound
audio-its-audio-hint = Include the video's audio in the shot
audio-heard = In the mix
audio-heard-hint = Include this audio in the mix on every tab
audio-mute-hint = Mute this clip on every tab
audio-unmute-hint = Click to unmute
audio-solo-hint = Play only soloed clips on the Audio tab
audio-header-hint = Click to select. Drag up or down to reorder. Drag the bottom edge to resize all lanes. Double-click the edge to reset.
audio-reference-silent = Could not play this audio: { $error }
audio-reference-no-sound = The video has no sound.
audio-remove = Remove from shot
audio-remove-reference = Remove reference video
audio-remove-hint = Remove from the shot and move the file to the project trash
audio-no-track = The file has no audio.
audio-silent = The file's audio is empty.
audio-unsupported = The file's format or codec is not supported.
audio-unreadable = The file cannot be read: { $error }
audio-output-none = No audio output available.
audio-output-unavailable = The shot's audio cannot be played: { $error }

## Lighting tab (W9)

lighting-no-take = Activate a take on the Direct tab to light the shot.
lighting-empty = There are no lights on the set yet.
lighting-empty-detail = Connect a DMX fixture or Home Assistant light to change it from frame to frame.
lighting-add-light = Add Light…
lighting-add-light-hint = Add a light you can key in any shot
lighting-add-key-hint = Key the selected light's current settings at the playhead
lighting-add-key-disabled = Select a light on the timeline first
lighting-add-key-keyed = The light already has a key on this frame
lighting-add-hint = Add lights and set keys to change them throughout the shot. Check the result in live view.
lighting-select-hint = Select a light on the timeline to change it and its keys.
lighting-lights = Lights
lighting-ruler-hint = Click or drag to move the playhead
lighting-lane-hint = Click to select a light and move the playhead. Double-click to add a key. Drag to select keys. Hold Shift or Ctrl to add to the selection. Right-click for more.
lighting-lane-rest = No keys. Using the default look.
lighting-lane-left = No keys. Light unchanged.
lighting-lock = Lock
lighting-unmute-hint = Unmute this light in the preview
lighting-unlock-hint = Unlock this light and its keys for editing
lighting-solo-hint = Solo — preview only soloed lights while Lights follow is on
lighting-mute-hint = Mute — turn this light off in the preview, even when soloed
lighting-lock-hint = Lock — protect this light and its keys from edits in this shot
lighting-locked = This light is locked. Click the padlock in its header to unlock it.
lighting-uncontrolled = Add a key or set a default look to preview this light
lighting-preview-off = Off in preview
lighting-header-hint = Click to select the light. Double-click to select all its keys. Drag up or down to reorder
lighting-key-tooltip = Frame { $frame }: { $look } · { $fade }
    Click to select. Hold Shift or Ctrl to add to the selection. Drag horizontally to move keys or vertically to change intensity. Hold Shift to lock one direction. Right-click for fade options and more.
lighting-drag-tooltip = Frame { $frame } at { $intensity }
# $by is the change with its sign, such as +12, and $frames how many that is.
lighting-drag-many-tooltip = { $frames ->
    [one] { $count } keys: { $by } frame, { $intensity }%
   *[other] { $count } keys: { $by } frames, { $intensity }%
}
lighting-play-hint = Play lighting from the playhead. At the end, click to replay.
lighting-previous-key-hint = Go to the previous key for the selected light, or any light if none is selected
lighting-next-key-hint = Go to the next key for the selected light, or any light if none is selected
lighting-last-hint = Go to the end of the shot
lighting-follow = Lights follow
lighting-follow-on-hint = Lights follow playback, scrubbing, and key edits. Click to edit without changing the lights.
lighting-follow-off-hint = Lights stay unchanged as you edit. Click to make them follow the playhead.
lighting-camera-starting = Starting live view…
lighting-edit-light = Edit Light…
lighting-edit-light-hint = Edit the light's name, connection, and default look
lighting-presets-hide = Hide Stops, Whites, and Gels
lighting-presets-hide-hint = Show only sliders for this key
lighting-presets-show = Show Stops, Whites, and Gels
lighting-presets-show-hint = Show stops, whites, and gels for this key
lighting-remove-light = Remove Light
lighting-remove-light-hint = Remove this light and its keys from all shots
lighting-remove-title = Remove { $name }?
remove-keys-detail = This also removes its keys from every shot. You can't undo this.
lighting-dmx-summary = DMX on { $device }: universe { $universe }, addresses { $first }–{ $last }
lighting-dmx-short = U{ $universe } · { $first }–{ $last }
lighting-ha-summary = Home Assistant { $entity }
lighting-dmx-place = { $device } · U{ $universe } · { $first }–{ $last }
lighting-no-device = No DMX device
lighting-ha-badge = HA
lighting-dims = Dims
lighting-on-off = On and off
lighting-color = Color
lighting-white = White
lighting-kelvin-range = { $warm }–{ $cool } K
lighting-look-kelvin = { $intensity } · { $kelvin } K
lighting-look-color = { $intensity } · { $color }
lighting-playhead-section = At the playhead
lighting-frame = Frame
lighting-frame-hint = Set the key's frame. Each light can have one key per frame.
lighting-intensity = Intensity
lighting-intensity-hint = Double-click for full intensity
lighting-intensity-field-hint = Type an intensity, or drag to change it
lighting-stops = Stops
lighting-stops-now = Now
lighting-stops-now-hint = Current intensity
lighting-stops-full = At full
lighting-stops-off = Off
lighting-stops-below-full = { $stops } below full
lighting-stops-below-full-hint = Stops below full intensity, rounded to the nearest third
lighting-stop-up-hint = Open up { $stops } stop to { $intensity }, doubling the intensity for each stop
lighting-stop-down-hint = Stop down { $stops } stop to { $intensity }, halving the intensity for each stop
lighting-stop-limit-hint = { $stops } would exceed full intensity
lighting-stop-off-hint = Turn the light on before increasing exposure
lighting-temperature = Temperature
lighting-temperature-hint = White color temperature. Drag left for warmer light
lighting-temperature-field-hint = Type a color temperature in kelvin, or drag to change it
lighting-mireds = { $mireds } mired
lighting-white-hint = { $name }, { $kelvin } K
lighting-white-candle = Candle
lighting-white-household = Household
lighting-white-tungsten = Tungsten
lighting-white-fluorescent = Cool white
lighting-white-daylight = Daylight
lighting-white-overcast = Overcast
lighting-white-shade = Shade
lighting-white-sky = Blue sky
lighting-whites = Whites
lighting-gel = Gels
lighting-gel-direction = Warmer · Cooler
lighting-gel-limit-hint = { $gel } is outside this light's color temperature range
lighting-gel-hint = { $gel }: shift { $mireds } mired, to { $kelvin } K
lighting-hue = Hue
lighting-hue-hint = The color's hue, around the color wheel
lighting-saturation = Saturation
lighting-saturation-hint = Adjust saturation from white to pure color
lighting-hex-hint = The color as #RRGGBB hex
lighting-rgb-hint = Red, green, and blue, from 0 to 255
lighting-color-gel-hint = { $gel }, Lee { $number }, { $hex }
lighting-fade = Fade
lighting-fade-span = Frames { $from }–{ $to }
lighting-fade-each = From each key to the next
lighting-fade-in = In
lighting-fade-in-hint = Fade from the previous key
lighting-fade-in-none = No key before this one to fade from
lighting-fade-out = Out
lighting-fade-out-hint = Fade to the next key
lighting-fade-out-none = No key after this one to fade to
lighting-fade-smooth = Smooth
lighting-fade-smooth-hint = Ease out of the first key and into the second
lighting-fade-linear = Linear
lighting-fade-linear-hint = Change at a constant rate between keys
lighting-fade-hold = Hold
lighting-fade-hold-hint = Hold the first value until the next key
lighting-fade-slow-out-hint = Start slowly and speed up
lighting-fade-slow-in-hint = Start quickly and slow down
lighting-fade-curve = Custom curve
lighting-fade-curve-hint = Draw your own transition between keys
lighting-fade-graph-hint = Drag the curve up or down to adjust timing. Drag either handle for finer control. Hold Shift to lock one direction. Double-click for Smooth.
curve-editor = Curves
curve-collapse = Minimize
curve-expand = Show Curves
curve-select = Select a key or click between two keys on the timeline.
curve-add-keys = Add two keys on the same lane to edit a curve.
curve-mixed = Mixed
curve-mixed-hint = The graph shows the active key's curve. Edits apply to all selected keys.
curve-graph = Timing curve
curve-time = Time
curve-progress = Progress
curve-start = Start
curve-end = End
curve-coordinate-hint = { $handle } handle · { $axis }. Drag to adjust or click to enter a number.
curve-drag-hint = Drag the curve or its round handles.
curve-range = { $from }   to   { $to }
curve-readout = Frame { $frame } · { $value }
curve-value-hint = Fit the graph to the two key values, following the direction of the move
curve-progress-hint = Show how far the move has progressed, from 0% to 100%
curve-flat-hint = These keys have the same value. Use Progress to edit the timing.
curve-hold-hint = Hold keeps the first value until the next key. Choose another curve to edit the timing.
curve-ruler-hint = Drag to preview a frame between these keys
curve-lane-hint = Drag a handle or pull the curve up or down. Open Curves for fine adjustments.
lighting-fade-reverse = Reverse
lighting-fade-reverse-hint = Reverse the timing of the fade
lighting-fade-menu-hint = Set the highlighted fade or the fade from each selected key to the next
lighting-fade-menu-disabled = Select a key, or put the playhead between two keys of the selected light
lighting-keys-selected = { $count } keys selected
lighting-keys-section = { $count } keys · { $lights ->
    [one] 1 light
   *[other] { $lights } lights
}
lighting-keys-hint = Each edit applies to all selected keys that support that setting. Other settings stay unchanged.
lighting-remove-keys = Remove Keys
lighting-paste-keys = Paste Here
lighting-paste-keys-hint = Paste copied keys at this frame. Ctrl+V pastes from the clipboard at the playhead.
lighting-add-key-here = Add Key on Frame { $frame }
lighting-select-light-keys = Select All Keys of This Light
lighting-remove-key-hint = Remove this key from the light
lighting-preset-custom = Custom
lighting-preset-dimmer = Dimmer
lighting-preset-dimmer-16 = Dimmer, 16 bit
lighting-preset-rgb = RGB
lighting-preset-rgbw = RGBW
lighting-preset-dimmer-rgb = Dimmer and RGB
lighting-preset-dimmer-rgbw = Dimmer and RGBW
lighting-preset-dimmer-temperature = Dimmer and color temperature
lighting-channel-intensity-fine = Intensity, fine
lighting-channel-red = Red
lighting-channel-green = Green
lighting-channel-blue = Blue
lighting-channel-white = White
lighting-channel-fixed = Fixed value
lighting-dialog-add-title = Add Light
lighting-dialog-edit-title = Edit Light
lighting-dialog-add = Add
lighting-dialog-light = Light
lighting-dialog-fixture = Fixture
lighting-dialog-name-hint = Key light
lighting-dialog-device = Device
lighting-dialog-pick-device = Choose a DMX device
lighting-dialog-add-device = Add Device…
lighting-dialog-devices = Devices…
lighting-dialog-universe = Universe
lighting-dialog-universe-hint = DMX universe, starting at 1
lighting-dialog-address = Address
lighting-dialog-address-hint = Match the fixture's start address (1–512)
lighting-dialog-addresses = Takes { $first }–{ $last }
lighting-dialog-preset = Channels
lighting-dialog-channel = Channel { $address }
lighting-dialog-fixed-hint = Send a constant value from 0 to 255 on this channel
lighting-dialog-remove-channel = Remove
lighting-dialog-add-channel = + Add Channel
lighting-dialog-temperature-range = White range
lighting-dialog-dmx-explanation = List channels in the order shown for the fixture's DMX mode, starting at its first address. Use a fixed value for channels that stay constant, such as mode or strobe. Set the white range to the color temperatures at channel values 0 and 255.
lighting-dialog-pick = Lights on the server
lighting-dialog-reading = Loading lights…
lighting-dialog-none-found = The server has no lights.
lighting-dialog-no-server = Set up the Home Assistant server in Settings to pick from its lights.
lighting-dialog-read-failed = The server's lights could not be read.
lighting-dialog-search-hint = Search lights
lighting-dialog-no-match = No matching lights.
lighting-dialog-type-instead = Not in the list? Type its entity ID
lighting-dialog-pick-instead = Pick from the server's lights
lighting-dialog-entity = Entity ID
lighting-dialog-entity-hint = The light's entity ID in Home Assistant, such as light.key_light
lighting-dialog-refresh = Refresh
lighting-dialog-refresh-hint = Refresh the list of lights
lighting-dialog-abilities = Features
lighting-dialog-can-dim = Dim
lighting-dialog-can-color = Color
lighting-dialog-can-white = Color Temp
lighting-dialog-ha-explanation = Brick reads the light's features from Home Assistant when you select it. Correct them here if needed.
lighting-dialog-without-keys = In a shot without keys
lighting-dialog-rest-set = Set a look
lighting-dialog-rest-leave = Leave as it is
lighting-dialog-rest-set-explanation = Use this look in shots with no keys for this light.
lighting-dialog-rest-leave-explanation = Leave the light unchanged in shots with no keys for it.
lighting-dialog-error-name = The light needs a name.
lighting-dialog-error-device = Choose the DMX device the fixture is on.
lighting-dialog-error-channels = The fixture needs a channel.
lighting-dialog-error-past-end = The fixture ends at address { $last }, past the limit of 512.
lighting-dialog-error-entity = Enter a light entity ID starting with “light.”
lighting-devices-button = DMX Devices…
lighting-devices-hint = Set up the Art-Net nodes, sACN receivers, and USB interfaces your DMX fixtures are on
lighting-devices-title = DMX Devices
lighting-devices-detail = Add each Art-Net node, sACN receiver, and ENTTEC DMX USB Pro or compatible interface on the set, then choose one for each DMX fixture. Brick numbers universes from 1, so Art-Net universe 0 is universe 1. Each USB interface sends one universe.
lighting-devices-none = This project has no DMX devices yet.
lighting-devices-add = + Add Device
lighting-devices-remove = Remove Device
lighting-devices-remove-hint = Its lights need another device before they can be controlled again
lighting-devices-lights = { $count ->
    [one] 1 light
   *[other] { $count } lights
}
lighting-devices-error-name = Every device needs a name.
lighting-devices-error-same = { $first } and { $second } reach the same place. Use one device for all the universes there, or give each its own address.
lighting-device-name = DMX { $number }
lighting-device-protocol = Protocol
lighting-device-send-to = Send to
lighting-device-broadcast = Broadcast to the whole network
lighting-device-multicast = Multicast
lighting-device-art-net-tooltip = Enter the Art-Net node address or leave blank to broadcast to all nodes
lighting-device-sacn-tooltip = Enter the sACN receiver address or leave blank to multicast each universe to its group
lighting-device-port = Port
lighting-device-pick-port = Choose a serial port
lighting-device-unplugged = { $port } (not connected)
lighting-device-no-ports = No serial ports found. Plug the interface in and refresh.
lighting-device-refresh-tooltip = Refresh serial ports
dmx-art-net = Art-Net
dmx-sacn = sACN
dmx-usb-pro = USB Pro
error-save-light = Could not save the light: { $error }
error-remove-light = Could not remove the light: { $error }
error-save-lighting = Could not save the shot's lighting: { $error }
error-lighting-history-out-of-date = the shot's lighting changed outside the undo history.

## MOCO tab (W11)
moco-no-take = Activate a take on the Direct tab to key camera moves.
moco-empty = What do you want to animate?
moco-add-focus = Add Focus
moco-add-motor = Add Motor
moco-seek = Jump to a frame without moving the rig or changing any keys
moco-first-key = Set First Key
moco-start-guide = Adjust the starting position in the panel on the right.
moco-second-key = Add Key at Frame { $frame }
moco-second-hint = Copy the first position to this frame, then adjust it in the panel on the right.
moco-end-guide = Choose a different frame on the timeline or in the frame field.
moco-endpoint = { $frame } · { $value }
moco-endpoint-hint = Select this key to edit its position
moco-hold-guide = Same position at both ends. Select a key to change it.
moco-record-move = Record Current Move
moco-record-stale = Record Out-of-Date Frames
moco-record-whole = Record Whole Move
moco-record-range = Record Frames { $first }–{ $last }
moco-draft = Draft
moco-draft-label-hint = Record only some of the frames to see the timing of a move sooner
moco-draft-off = Off
moco-draft-off-hint = Record every frame
moco-draft-nth = { $nth ->
    [2] 2nd
    [3] 3rd
   *[other] { $nth }th
}
moco-draft-on-hint = Record every { $nth ->
    [2] 2nd
    [3] 3rd
   *[other] { $nth }th
} frame for a quick draft of the move. Turn Draft off and record the out-of-date frames to fill in the rest.
moco-draft-current = The draft is up to date. Turn Draft off to record the frames it skipped.
moco-draft-stale-hint = { $count ->
    [one] Move the rig to one frame for a draft of what is missing or out of date. The rest are kept.
   *[other] Move the rig to { $count } frames for a draft of what is missing or out of date. The rest are kept.
}
moco-draft-hint = Move the rig to { $count } of frames { $start }–{ $end } on all keyed axes, record live view once it settles at each, then play the move with each held until the next. Turn Draft off and record the out-of-date frames to fill in the rest.
moco-record-hint = Move the rig through frames { $start }–{ $end } on all keyed axes, record live view once it settles at each, then play them at the project frame rate.
moco-record-stale-hint = { $count ->
    [one] Move the rig to the frame whose preview is missing or out of date and record it.
   *[other] Move the rig to the { $count } frames whose preview is missing or out of date and record them. The rest are kept.
}
moco-record-pick = Choose which frames to record
moco-record-mode-move = Current move
moco-record-mode-move-hint = Record from one key of the selected axis to the next, around the playhead.
moco-record-mode-stale = Out-of-date frames
moco-record-mode-stale-hint = Record only the frames whose preview is missing or no longer matches the keys. The rest are kept.
moco-record-mode-whole = Whole move
moco-record-mode-whole-hint = Record every frame of the shot from scratch, even those that are up to date.
moco-record-mode-range = Custom range
moco-record-mode-range-hint = Record from one frame to another.
moco-record-count = { $count ->
    [one] 1 frame
   *[other] { $count } frames
}
moco-record-none = None
moco-record-no-move = { $name } needs two keys before it has a move to record.
moco-record-current = Every frame's preview is up to date
moco-record-range-first = First frame to record
moco-record-range-last = Last frame to record
moco-preview-camera = Connect a camera for live view to record a preview.
moco-record-motor = { $name } is keyed but its motor isn't ready. Connect its controller, or disable the axis, to record.
moco-record-past = { $name } goes past its limits on { $count ->
    [one] frame { $frames }
   *[other] frames { $frames }
}. Change its keys or its limits to record.
moco-record-time-seconds = About { $seconds } s
moco-record-time-minutes = About { $minutes } min
moco-record-time-both = About { $minutes } min { $seconds } s
moco-record-time-hours = About { $hours } h { $minutes } min
moco-record-time-left = { $time } left
moco-record-time-hint = About how long recording takes, from each motor's speed and acceleration and the axes' settle times
moco-recording = Stop the preview to change keys
moco-already-keyed = This frame already has a key. Adjust its position in the panel on the right.
moco-empty-detail = Plan a focus pull offline or choose a motor from a connected controller.
moco-add-axis = Add Axis
moco-add-axis-hint = Add a rig axis with its own timeline lane in every shot
moco-axis-focus = Focus
moco-axis-focus-hint = Key focus from near to far on cameras with digital focus control
moco-axis-added = The rig already has this axis
moco-axis-motor = Motor
moco-axis-motor-hint = A stepper motor of a Brick MOCO controller, such as a slider's or a pan head's, keyed by position
moco-motor-no-controller = No controller is connected. Plug one in, and find it in Controllers.
moco-motor-unnamed = Name this controller in Controllers first, as its motors are known by its name
moco-motor-item = Motor { $number }
moco-motor-item-named = Motor { $number } · { $name }
moco-motor-not-ready = The controller has no driver on this motor
# In these, $at is the position with its sign, and $steps how many steps that
# is.
moco-steps = { $steps ->
    [one] { $at } step
   *[other] { $at } steps
}
moco-add-key-hint = Keep the timeline position at this frame. For the first key, use the rig position if available.
moco-remove-key-disabled = Select a key on the timeline first
moco-play-hint = Play from the playhead using preview frames where available
moco-previous-key-hint = Go to the previous key and select it
moco-next-key-hint = Go to the next key and select it
moco-move-rig = Move Rig Here
moco-move-rig-hint = Move the rig to the position at the playhead. Check the details panel to see when it's in position.
moco-follow = Rig follows
moco-follow-on-hint = The rig moves into position as you change keys, and moving an axis from its lane changes its key at the playhead. Scrubbing and playback never move it. Click to edit without moving the rig.
moco-follow-off-hint = The rig stays put as you change keys. Click to make it move into position as you edit.
moco-loop-preview = Loop Preview
moco-loop-preview-hint = Play the recorded frames over and over at the project frame rate without moving the rig
moco-loop-stop = Stop Loop
moco-loop-stop-hint = Stop looping the recorded frames
moco-recorded-range = Frames { $first }–{ $last } recorded
moco-draft-range = Draft of frames { $first }–{ $last }
moco-preview-stop = Stop Preview
moco-preview-stop-hint = Stop the preview and keep the frames recorded so far
moco-coverage = Preview
moco-coverage-count = { $current } of { $of }
moco-coverage-current = Frame { $frame }: preview up to date
moco-coverage-held = Frame { $frame }: skipped by the draft, which shows frame { $from } here
moco-coverage-stale = Frame { $frame }: preview out of date. The move changed here since it was recorded.
moco-coverage-past = Frame { $frame }: past the limits of { $names }. The rig can't get there.
moco-coverage-missing = Frame { $frame }: no preview recorded
moco-rig-disabled = Set a key on an axis with a connected motor or a camera with digital focus control.
moco-controllers-none = Set Up Controllers
moco-controllers-count = { $count ->
    [one] 1 Controller
   *[other] { $count } Controllers
}
moco-open-controllers = Open Controllers
moco-controllers-hint = The Brick MOCO controllers the rig's motors are on: those found, their names, and their settings
moco-controllers-title = Controllers
moco-controllers-detail = Give each controller a unique name so Brick can find its motors.
moco-controllers-empty = No controller was found. Plug in a board running Brick MOCO, then Look Again.
moco-controllers-close = Done
moco-controller-unnamed = Unnamed
moco-controller-unnamed-on = Unnamed on { $port }
moco-controller-connected-detail = { $board }   ·   Brick MOCO { $firmware }   ·   { $axes } motors   ·   { $port }
moco-controller-finding-detail = Looking for a controller at { $port }…
moco-controller-twice-detail = { $detail }. Another controller has this name, so neither can be driven until one is renamed.
moco-controller-look-again = Look Again
moco-controller-look-again-hint = Scan USB serial ports again, including ports that didn't answer. Brick skips the ports of DMX devices.
# The virtual rig is only in development builds (MC13).
moco-virtual-rig-add = Add Virtual Rig
moco-virtual-rig-remove = Remove Virtual Rig
moco-virtual-rig-hint = Development builds only: a controller running the firmware's simulator, named virtual, with nothing plugged in
moco-controller-name = Name
moco-controller-name-placeholder = slider
moco-controller-name-hint = What the project calls this controller. Up to 15 letters, digits, dots, dashes, or underscores
moco-controller-rename = Name It
moco-controller-rename-hint = Give the controller this name and save it on the board. Motors of the project on it follow it to the new name
moco-controller-name-invalid = A name is up to 15 letters, digits, dots, dashes, or underscores
moco-controller-name-taken = Another controller is named { $name } already.
moco-controller-renamed = The controller is named { $name } now.
moco-settings-motion = Motion
moco-settings-display = Display
moco-settings-calibration = Calibration
moco-calibrate-button = Calibrate
moco-calibrate-hint = Move the motor and measure how far it went to set its steps per unit
moco-calibrate = Calibrate Motor
moco-calibrate-help = Measure from the starting point.
moco-count-reset = Reset Count
moco-count-manual = Enter Manually
moco-calibrate-back = Back
moco-calibrate-unit = Set Unit under Display to calculate the scale.
moco-calibrate-steps = Steps moved
moco-calibrate-travel = Measured travel
moco-calibrate-result = { $value } steps/{ $unit }
moco-calibrate-invalid = Enter positive whole steps and positive travel for a scale from 0.0001 to 1,000,000.
moco-calibrate-use = Use Calibration
moco-calibrate-use-hint = Set the motor's unit and steps per unit, and save the controller's settings on the board
moco-ends = Calibrate Begin and End
moco-ends-hint = Move the motor to each end of its travel to set its soft limits
moco-ends-disabled = The motor has no driver running, or its limits are being put back
moco-ends-help = Move the motor to each end of its travel and set it there.
moco-ends-row = Begin and end
moco-ends-range = { $min } to { $max } { $unit }
moco-ends-begin = Begin
moco-ends-end = End
moco-ends-unset = Not set
moco-ends-set-begin = Set Begin
moco-ends-set-begin-hint = The travel begins where the motor is now
moco-ends-set-end = Set End
moco-ends-set-end-hint = The travel ends where the motor is now
moco-ends-limits = The motor now stops at { $min } and { $max }.
moco-ends-lift = Lift Limits
moco-ends-lift-hint = Let the motor move past its limits until you save or cancel. Nothing then keeps it from running into the end of the rig.
moco-ends-same = Begin and End are the same place. Move the motor between them.
moco-ends-save = Save Ends
moco-ends-save-hint = Stop the motor at these ends from now on, fit its lane in this project to them, and save the controller's settings on the board
moco-ends-save-disabled = Set both ends first, with the motor stopped
moco-ends-cancel-hint = Keep the limits the motor had
moco-settings-wiring = Wiring
moco-settings-other = Other
moco-setting-speed-unit = steps/s
moco-setting-accel-unit = steps/s²
moco-setting-steps = steps
moco-setting-ms = ms
moco-settings-controller = Controller
moco-settings-import = Import…
moco-settings-import-hint = Load settings from a file into the fields, to send with Apply or Save to Board
moco-settings-import-title = Import Controller Settings
moco-settings-export = Export…
moco-settings-export-hint = Keep the settings in the fields in a file, to load onto this or another controller later
moco-settings-export-title = Export Controller Settings
moco-settings-filter = Controller settings
moco-settings-apply = Apply
moco-settings-apply-hint = Send the settings changed to the controller. They last until it is unplugged
moco-settings-unchanged = No setting was changed
moco-settings-save = Save to Board
moco-settings-save-hint = Apply changes and save all settings, including Home and Zero, on this controller
moco-settings-revert = Revert
moco-settings-revert-hint = Put back the settings the controller has
moco-settings-sending = Sending the settings…
moco-settings-changed = Settings changed. Apply or Save to Board to send them.
moco-settings-applied = The controller has the settings now, until it is unplugged.
moco-settings-saved = The settings are saved on the board.
moco-settings-imported = Loaded { $file }. Apply or Save to Board to send its settings.
moco-settings-imported-same = Loaded { $file }. The controller has these settings already.
moco-settings-exported = Kept the settings in { $file }.
moco-settings-read = Could not read the controller settings in { $file }: { $error }
moco-settings-write = Could not keep the controller settings in { $file }: { $error }
moco-setting-jog = Jog time
moco-setting-jog-hint = How long the motor keeps jogging without another command.
moco-setting-driver = Driver
moco-setting-driver-hint = What drives the motor: stepdir for a driver taking STEP and DIR pulses, or none for an axis nothing is wired to
moco-setting-step = STEP pin
moco-setting-step-hint = The board's pin wired to the driver's STEP
moco-setting-dir = DIR pin
moco-setting-dir-hint = The board's pin wired to the driver's DIR
moco-setting-en = Enable pin
moco-setting-en-hint = The board's pin wired to the driver's EN, or empty for none
moco-setting-steplow = Step on low
moco-setting-steplow-hint = Pulse STEP low rather than high, for drivers wired that way
moco-setting-reverse = Reverse
moco-setting-reverse-hint = Turn the motor the other way for the same steps
moco-setting-enhigh = Enable on high
moco-setting-enhigh-hint = Drive EN high rather than low to turn the motor on
moco-setting-speed = Top speed
moco-setting-speed-hint = The fastest the motor runs, in steps a second
moco-setting-accel = Acceleration
moco-setting-accel-hint = How fast the motor speeds up and slows down, in steps a second squared
moco-setting-min = Lowest
moco-setting-min-hint = The soft limit no move or jog takes the motor below, in steps
moco-setting-max = Highest
moco-setting-max-hint = The soft limit no move or jog takes the motor above, in steps
moco-setting-scale = Steps per unit
moco-setting-scale-hint = How many steps make one unit, to show positions in it
moco-setting-unit = Unit
moco-setting-unit-hint = What positions show in. Steps per unit is converted between units of length, and between degrees and revolutions
moco-unit-none = None (steps)
moco-unit-item = { $unit } · { $name }
moco-unit-mm = Millimeters
moco-unit-cm = Centimeters
moco-unit-in = Inches
moco-unit-deg = Degrees
moco-unit-rev = Revolutions
moco-unit-custom = Custom
moco-unit-custom-placeholder = such as ft
moco-unit-custom-hint = Any other unit's name, up to 7 letters, digits, dots, dashes, or underscores. Press Enter to use it
moco-unit-unconverted = Steps per unit is still { $scale }. Calibrate the motor in { $unit }.
moco-setting-name = Motor name
moco-setting-name-hint = The motor's name, which a motor added as an axis takes
moco-setting-other-hint = The controller's setting { $key }
moco-lane-hint = Click to select the axis and move the playhead. Double-click to add a key. Drag to select keys. Right-click for more.
moco-lane-empty = No keys in this shot. The axis stays in place. Double-click to add a key
moco-lane-empty-disabled = No keys in this shot. Double-click to add a key
moco-header-hint = Click to select the axis. Double-click to select all its keys. Drag up or down to reorder
moco-key-tooltip = Frame { $frame }: { $value } · { $fade }
    Click to select. Hold Shift or Ctrl to add to the selection. Drag to move the selected keys. Right-click for more.
moco-drag-tooltip = Frame { $frame } at { $value }
# $value is where the key under the pointer is.
moco-drag-keys-value = { $count } keys · { $value }
# $by is the change with its sign, such as +12, and $frames how many that is.
moco-drag-keys-frames = { $frames ->
    [one] { $count } keys: { $by } frame
   *[other] { $count } keys: { $by } frames
}
moco-keys-section = { $count } keys · { $axes ->
    [one] 1 axis
   *[other] { $axes } axes
}
moco-keys-frames = Frames
moco-keys-first-hint = The first selected key's frame. Drag or type to move all the selected keys together.
moco-keys-last-hint = The last selected key's frame. Drag or type to stretch or squeeze the move. The first frame stays, and two keys of an axis can't share a frame.
moco-keys-hint = Drag a selected key to move them all along the timeline, or up or down to change their positions.
moco-reverse = Reverse Move
moco-reverse-hint = Play the selected keys backward over the same frames
moco-reverse-disabled = Select keys on more than one frame, with room for them the other way around
moco-select-axis-keys = Select All Keys of This Axis
moco-room = Frames
moco-room-hint = How many frames to insert or remove on every axis
moco-room-insert = Insert
moco-room-insert-hint = { $count ->
    [one] Move every axis's keys from frame { $frame } on 1 frame later
   *[other] Move every axis's keys from frame { $frame } on { $count } frames later
}
moco-room-remove = Remove
moco-room-remove-hint = { $count ->
    [one] Remove the keys on frame { $frame } and move later keys 1 frame earlier on every axis
   *[other] Remove { $count } frames of keys from frame { $frame } on and move later keys earlier on every axis
}
moco-room-disabled = No axis has keys from frame { $frame } on that can move that far
error-moco-paste = Couldn't paste the keys of { $names }. This project has no axis with that name and kind.
moco-axis-unkeyed = Not keyed
moco-axis-unreachable = Camera can't control this axis
moco-motor-unreachable = Controller can't move it
moco-axis-disable = Disable Axis
moco-axis-disable-hint = Keep the axis and its keys, but leave it where it is in every shot
moco-axis-enable = Enable Axis
moco-axis-enable-hint = Have the axis follow its keys again. Nothing moves until the rig is next sent somewhere.
moco-axis-disabled = Disabled
moco-axis-disabled-detail = This axis is disabled, so it stays where it is in every shot. You can still change its keys.
moco-record-disabled = Every axis with keys is disabled. Enable one to record.
moco-axis-settle = Settle time
moco-axis-settle-hint = For previews and captures, wait this long after the camera accepts a focus change or the controller finishes its own settle time.
moco-setting-small = Small step
moco-setting-small-hint = How far the small step buttons in this motor's lane move it, in its unit. Leave empty for one that suits the unit.
moco-setting-large = Large step
moco-setting-large-hint = How far the large step buttons in this motor's lane move it, in its unit. Leave empty for one that suits the unit.
moco-setting-small-short = Small
moco-setting-large-short = Large
moco-setting-steps-row = Step buttons
moco-setting-steps-row-hint = How far the small and large step buttons in this motor's lane move it
moco-setting-backlash = Backlash
moco-setting-backlash-hint = Extra motor steps to take up play when reversing direction (0–32767). Set to 0 to disable.
moco-setting-settle = Settle time
moco-setting-settle-hint = Wait 0 to 30000 ms after movement before reporting the move complete. The project’s settle time applies afterward.
moco-motor-number = Motor
moco-motor-number-hint = Which motor of the controller this is, numbered as the controller numbers them
moco-motor-lane = Lane
moco-motor-lane-to = to
moco-motor-lane-hint = The lowest and highest positions keyed, which the lane runs between
moco-motor-controller = Controller
moco-motor-controller-hint = The controller this motor is on, by its name
moco-motor-controller-none = None
moco-motor-no-controller-picked = No controller picked
moco-motor-keys-wait = You can set keys now. The motor follows them once its controller can move it.
moco-motor-not-ready-detail = The controller has no driver on motor { $number }, so it can't move it.
moco-motor-position = Position
moco-motor-now = Motor is at
moco-motor-now-at = Motor is at { $steps }
moco-focus-plus = Increase focus by one percentage point at this frame
moco-focus-minus = Decrease focus by one percentage point at this frame
moco-position-plus = Add one motor step at this frame
moco-position-minus = Subtract one motor step at this frame
moco-motor-field-hint = Drag for fine adjustments or type the position measured from zero
moco-set-keyframe-hint = Set a key at the playhead where the motor is now
moco-key-all-hint = Set a key at the playhead for every motor where it is now
moco-key-all-moving = Wait for the rig to stop first
moco-key-all-outside = { $name } is past its limits. Move it back first.
moco-set-keyframe-moving = Wait for the motor to stop first
moco-set-keyframe-outside = The motor is past its limits. Move it back first.
moco-go-to-hint = Click to type where to move this motor
moco-go-to-typing = Press Enter to move the motor there, or Escape to cancel.
moco-go-to-outside = Enter a position from { $min } to { $max }, the motor's limits.
moco-jog-distance-hint = Move { $distance } with each click
moco-jog-step = Step
moco-jog-small = Small step
moco-jog-large = Large step
moco-jog-pick-hint = Right-click to pick the small and large steps
moco-jog-keep = Save to Board
moco-jog-keep-hint = Always use these steps for this motor. The controller saves all its settings, on boards with storage.
moco-jog-hint = Click to move the motor this far. Hold to keep it moving until you let go. Longer distances run faster.
moco-nudge-hint = { $steps ->
    [one] Move this motor by { $at } step
   *[other] Move this motor by { $at } steps
}
moco-nudge-disabled = The motor is moving, or this would take it past its limits
moco-motor-zero = Set Zero
moco-motor-zero-hint = Call where this motor is now 0, without moving it. Keys are measured from zero, so its keys in every shot will mean different places.
moco-stop-rig = Stop Rig
moco-stop-rig-hint = Slow every motor to a stop
moco-estop = E-Stop
moco-estop-hint = Emergency stop: stop every MOCO rig at once
moco-estop-stopped = Emergency stop. No motor moves until you resume. A motor stopped at speed may have lost its place, so check the rig before moving it.
moco-estop-resume = Resume Rig
moco-estop-resume-hint = Let the motors move again
moco-leave-title = Return the rig to Home before closing?
moco-leave-detail = Some motors aren't at Home. A controller that restarts assumes its motors are at Home, so their positions will be wrong if they aren't.
moco-leave-emergency = An emergency stop is holding the rig. To return it to Home, click Cancel, then Resume Rig.
moco-leave-failed = The rig didn't get to Home: { $why }
moco-leave-return = Return Home and Close
moco-leave-return-hint = Move every motor to Home together, then close Brick. Make sure nothing is in the way.
moco-leave-close = Close Anyway
moco-leave-close-hint = Close Brick and leave the motors where they are
moco-leave-returning = Returning the rig to Home…
moco-leave-returning-detail = Brick closes once every motor is at Home.
moco-remove-axis = Remove Axis
moco-remove-axis-hint = Remove this axis and its keys from all shots
moco-axis-settings = Axis settings
moco-axis-settings-hint = Show or hide the axis's name, settle time, and motor
moco-remove-axis-title = Remove “{ $name }”?
moco-no-camera = No camera connected. You can set keys now and connect a camera with digital focus control later.
moco-focus-relative = This camera can move focus nearer or farther but doesn't report the lens position. It can't follow focus keys.
moco-focus-unsupported = This camera lacks the digital focus control needed to follow focus keys.
moco-add-axis-first = Axes are shared across the project. Each shot has its own keys.
moco-playhead-hint = Change this value to set a key on the current frame.
moco-focus-field-hint = Drag or enter a focus position from 0% (nearest) to 100% (farthest)
moco-value-hint = Drag to adjust. Double-click to center
moco-value-now-hint = The pointer over the slider is where the rig is now.
moco-monitor-preview = Preview · frame { $frame }
moco-monitor-larger = Enlarge
moco-monitor-smaller = Shrink
moco-monitor-hint = Click here or on the picture. Drag the panel's left edge for any other size.
moco-rig-idle = Rig idle
moco-rig-not-ready = Rig isn't ready
moco-rig-moving = Frame { $frame } in { $seconds } s
moco-rig-in-position = In position for frame { $frame }
moco-rig-left-out = At frame { $frame }, except { $names }
moco-rig-left-out-hint = An axis moved by hand stays put until you key it. A motor also stays put when it isn't ready or its key is past its limits. Move Rig Here sends every axis.
moco-rig-at = Rig is at frame { $frame }
moco-rig-astray = Rig isn't at frame { $frame }
moco-rig-astray-axes = Not at frame { $frame }: { $names }
moco-rig-astray-hint = These axes aren't where their keys put them at the playhead. Move Rig Here sends every axis.
moco-rig-blocked = Can't get to frame { $frame }
moco-rig-jogging = Moving
moco-preview-frame = Recording frame { $frame }
moco-preview-progress = { $taken } of { $of }
moco-preview-moving = Waiting for the rig, about { $seconds } s
moco-preview-taking = Capturing live view
error-save-moco = Could not save the shot's camera moves: { $error }
error-save-axis = Could not save the axis: { $error }
error-remove-axis = Could not remove the axis: { $error }
error-moco-rig-not-in-position = Frame { $frame } wasn't captured because the rig didn't reach its position.
error-moco-rig-blocked = Frame { $frame } was not captured: { $why }
error-moco-history-out-of-date = the shot's camera moves changed outside the undo history.
moco-error-open = Could not open the MOCO controller's port { $port }: { $error }
moco-error-not-found = No Brick MOCO controller answered on its port. Check that the board runs Brick MOCO.
moco-error-newer = The MOCO controller speaks protocol { $proto }, newer than this version of Brick knows. Update Brick to drive it.
moco-error-lost = Lost the MOCO controller: { $error }
moco-error-no-simulator = The MOCO firmware's simulator is not built. Run `cargo xtask simulator` to build it.
moco-error-no-reply = The MOCO controller stopped answering.
moco-error-restarted = The MOCO controller started again.
moco-error-not-connected = The MOCO controller is not connected.
moco-error-no-controller = No controller is picked for the motor.
moco-error-controller-missing = No controller named { $name } is connected.
moco-error-controller-twice = More than one controller is named { $name }, so neither can be driven. Rename one in Controllers.
moco-error-emergency = An emergency stop holds the MOCO rig. Click Resume Rig to let it move again.
moco-error-stopped = The MOCO rig was stopped before it got there.
moco-error-refused = The MOCO controller refused: { $message } ({ $code })
moco-all-motors = All motors
moco-lane-key = Set Key
moco-lane-home-hint = Move this motor to Home. Right-click to set Home.
moco-lane-home-unset = This motor has no Home within its limits. Click to set it.
moco-lane-set-home-hint = Call where this motor is now Home, without moving it
moco-lane-zero-hint = Move this motor to zero. Right-click to set zero.
moco-lane-zero-outside = Zero is past this motor's limits. Click to set zero.
moco-lane-key-focus-hint = Set a key at the playhead where focus is now
moco-lane-off-key = The axis isn't where its keys put it at the playhead.
moco-focus-step = { $by }% focus
moco-focus-step-hint = Move the lens this far, or to the camera's next focus position
moco-focus-end = Focus goes no farther this way
moco-focus-now = Focus is at
moco-set-home = Set Home
moco-go-home = Go Home
moco-set-home-hint = Set Home for all project motors. The firmware saves Home automatically on supported boards.
moco-go-home-hint = Move every project motor to Home together. Right-click to set Home.
moco-go-home-disabled = Some motors have no Home within their limits. Click to set it.
moco-points-volatile = Some controllers only remember positions until reset. Check firmware and storage.
moco-set-rig-zero = Set Rig Zero
moco-go-zero = Go to Zero
moco-set-rig-zero-hint = Call where every project motor is now 0, without moving them. Keys are measured from zero, so keys in every shot will mean different places.
moco-zeroed-all = Zero set for all motors
moco-zeroed-one = Zero set for { $name }
moco-undo-zero = Undo Zero
moco-undo-zero-hint = Go back to the zero before, so keys mean the places they did. Nothing moves.
moco-zero-keep-hint = Keep this zero and hide this message
moco-home-row = Home
moco-home-hint = Where Home is, measured from zero. It's saved on the controller. Enter another and click Set, or click Set Here to make it where the motor is now. Nothing moves.
moco-home-older-hint = Where Home is, measured from zero. It's saved on the controller. Click Set Here to make it where the motor is now. To type it instead, update the controller's firmware.
moco-home-unkept-hint = Where Home is, measured from zero. This controller can't save it, so it's forgotten when you disconnect. Enter another and click Set, or click Set Here to make it where the motor is now. Nothing moves.
moco-home-disabled = Move the motor away from Home first, and wait for the rig to stop
moco-home-here-button = Set Here
moco-home-here = Set Home Here
moco-home-set-hint = Make the position entered Home, without moving the motor. Check it by sending the motor Home with nothing in the way.
moco-home-moving = Wait for the rig to stop first
moco-home-out-of-reach = This is outside the motor's limits, { $min } to { $max }
moco-position-button = Set
moco-position-set-button = Set Position
moco-position-hint = Where the motor is now, measured from zero. Enter where it really is and click Set to correct it without moving the motor. Its keys in every shot, its limits, and zero are measured from the new position.
moco-position-disabled = Enter a different position first, with the rig stopped
moco-position-set = Position set for { $name }
moco-undo-position = Undo Position
moco-undo-position-hint = Go back to measuring from the zero before, so keys mean the places they did. Nothing moves.
moco-go-zero-hint = Move every project motor to 0 steps together. Right-click to set zero.
moco-go-zero-disabled = 0 is outside a motor's limits

## Reference video (AU4, AU10, AU11)

reference-title = Reference video
reference-window-title = Reference Video
reference-none = This shot has no reference video. Add one on the Audio tab.
reference-reading = Reading the reference video…
reference-not-started = The reference video starts on frame { $frame }.
reference-ended = The reference video has ended.
reference-canceled = Video loading stopped.
reference-empty = The video has no frames.
reference-no-video = The file has no video.
reference-unreadable = The video cannot be read: { $error }
reference-unsupported-format = Unsupported video format. Use MP4 or QuickTime (MOV).
reference-unsupported-codec = Unsupported video codec ({ $codec }). Use H.264.

## X-sheet (AT23-AT27, AT40-AT44)

xsheet-title = X-sheet
xsheet-length = Planned
xsheet-length-hint = Set the planned shot length. All takes share this X-sheet.
# Column titles. Frame numbers the rows; the others are written in, and are
# the titles used where neither the shot nor Settings gives one.
xsheet-frame = Frame
xsheet-action = Action
xsheet-audio = Audio
xsheet-camera = Camera
xsheet-title-hint = Click to rename this column for the shot. Leave blank to use the title from Settings.
xsheet-own-title-hint = Click to rename this column.
# The title of a column the shot added and has not named.
xsheet-untitled = Untitled
xsheet-add-column = Add Column
xsheet-add-column-hint = Add a column for this shot or restore a removed column
xsheet-new-column = New Column
xsheet-rename-column = Rename
xsheet-remove-column = Remove Column
xsheet-remove-last-column-hint = Keep at least one column in the X-sheet
xsheet-remove-title = Remove the { $name } column?
xsheet-remove-detail = { $count ->
    [0] This column is empty. Undo restores it.
    [one] This also removes the entry in 1 row. Undo restores the column and its contents.
   *[other] This also removes entries in { $count } rows. Undo restores the column and its contents.
}
xsheet-resize-hint = Drag to resize adjacent columns. Double-click to reset all column widths.
xsheet-mouth = Mouth
xsheet-mouth-hint = { $name }: mouths marked on the Audio tab
xsheet-tag-hint = Click to tag this row as a key, a breakdown, or an in-between
xsheet-tag = Tag
xsheet-tag-key = Key
xsheet-tag-breakdown = Breakdown
xsheet-tag-inbetween = In-between
xsheet-tag-none = No tag
# The letters the tags show as, on the X-sheet and the timeline.
xsheet-tag-key-letter = K
xsheet-tag-breakdown-letter = B
xsheet-tag-inbetween-letter = I
xsheet-paste = Paste
xsheet-paste-hint = Paste the last X-sheet selection you copied. Ctrl+V pastes from the clipboard.
xsheet-clear = Clear
xsheet-insert-rows = { $count ->
    [one] Insert a Row Above
   *[other] Insert { $count } Rows Above
}
xsheet-delete-rows = { $count ->
    [one] Delete Row
   *[other] Delete { $count } Rows
}
xsheet-lasts-hint = Drag down to mark the duration. Double-click to remove the line.
xsheet-lasts = { $count ->
    [one] Lasts 1 more frame
   *[other] Lasts { $count } more frames
}
xsheet-live-hint = Live view. The next capture is frame { $frame }.
error-save-xsheet = Could not save the X-sheet: { $error }

## Drawing panel (AT28-AT36)

drawing-title = Drawing
drawing-shown = Shown
drawing-hidden = Hidden
drawing-hide-all-hint = Hide all drawings in the viewer
drawing-show-all-hint = Show all drawings in the viewer
drawing-tool-select = Select
drawing-tool-select-hint = Click to select a drawing. Drag to move it, drag handles to reshape it, or drag ticks to adjust spacing.
drawing-tool-pen = Pen
drawing-tool-pen-hint = Drag on the viewer to draw freehand
drawing-tool-line = Line
drawing-tool-line-hint = Drag to draw a straight line. Hold Shift for 15° increments
drawing-tool-curve = Curve
drawing-tool-curve-hint = Drag to draw a curve. Drag the round handles to bend it
drawing-color = Color
drawing-swatch-hint = Use this color
drawing-custom-color-hint = Pick any other color
drawing-width = Width
# A line width in points, with one decimal.
drawing-width-value = { $width } pt
drawing-width-hint = Set the line width for the selected drawing and new drawings
drawing-list = Drawings
drawing-none = Choose a tool and drag in the viewer to draw.
# Drawings are listed by what they are and their number in the shot.
drawing-name-stroke = Drawing { $number }
drawing-name-line = Line { $number }
drawing-name-curve = Curve { $number }
drawing-hide-one-hint = Hide this drawing
drawing-show-one-hint = Show this drawing
drawing-remove-hint = Remove this drawing. You can undo this.
drawing-select-hint = Select a drawing to add ticks or track a point in the image.
drawing-ticks = Ticks
drawing-ticks-hint = Mark each frame along the path with a tick
drawing-spaces-hint = Set the duration in frames. Each space between ticks represents one frame.
drawing-numbers = Numbers
drawing-tick-lines = Lines
drawing-tick-lines-hint = Short lines across the path, longer at the keys
drawing-tick-dots = Dots
drawing-tick-dots-hint = Dots on the path, larger and ringed at the keys
drawing-tick-rings = Rings
drawing-tick-rings-hint = Mark frames with rings and keys with thicker rings
drawing-tick-chart = Chart
drawing-tick-chart-hint = Show ticks on one side of the path and circle the keys
drawing-tick-size = Size
drawing-tick-size-hint = Double-click to reset tick size
# How large ticks are as a share of their usual size, with one decimal.
drawing-tick-size-value = { $size }×
drawing-numbers-hint = Number each tick by its frame
drawing-reverse = Reverse direction
drawing-reverse-hint = Start the frame count and spacing at the other end of the path
drawing-spacing = Spacing
drawing-spacing-even = Even
drawing-spacing-even-hint = The same distance between every tick
drawing-spacing-slow-out-hint = Start with close spacing and widen it toward the last key
drawing-spacing-slow-in-hint = Start with wide spacing and narrow it toward the last key
drawing-spacing-slow-in-out = Slow in and out
drawing-spacing-slow-in-out-hint = Space ticks closer at both keys and farther apart in the middle
drawing-spacing-graph-hint = The line shows distance along the path. Shading shows speed. Drag the round handles or the ticks in the viewer to adjust spacing. The ruler on the right shows the result. Double-click for even spacing.
drawing-frame-tick = Mark frame
drawing-frame-tick-hint = Circle the current frame's tick. In live view, the circle marks the next capture.
drawing-first-frame = First tick is frame
drawing-first-frame-hint = Frame number of the first tick
drawing-first-frame-here = This Frame
drawing-first-frame-here-hint = Start the ticks at the current frame
drawing-follow = Follow a point
drawing-follow-none = Pick a point on an object. The drawing follows it through the take and in live view.
drawing-follows-from = Follows a point picked on frame { $frame }.
# The frame the point was picked on, and how many other frames it was
# placed on by hand.
drawing-follows-corrected = Follows a point picked on frame { $frame }, { $count ->
    [one] corrected on 1 more
   *[other] corrected on { $count } more
}.
drawing-following = Following the point…  { $done } of { $total } frames
drawing-lost = { $count ->
    [one] Lost the point on frame { $frame }.
   *[other] Lost the point on { $count } frames, first on frame { $frame }.
} The drawing stays at the last known position until tracking resumes.
drawing-follows-next-capture = Tracking a point in live view. Tracking continues with the next capture.
drawing-anchor-missing = The frames with tracking points are no longer in this take. Pick a new point.
drawing-follow-hint = If tracking drifts, drag the target back into place. Brick also tracks from the corrected position.
drawing-show-lost-hint = Go to the next frame where tracking failed so you can reposition the target
drawing-uncorrect = Remove Correction
drawing-uncorrect-hint = Remove the manual correction and track this frame again
drawing-clear-corrections = Clear Corrections
drawing-clear-corrections-hint = Clear all manual corrections and track again from the original point
drawing-trail-frame-lost = Frame { $frame }: the point is lost
drawing-trail-frame-placed = Frame { $frame }: placed by hand
drawing-follows-other-take = Tracking a point in take { $take }. Pick a point for this take too.
drawing-pick = Pick Point
drawing-pick-hint = Click the point you want the drawing to follow in the viewer
drawing-pick-needs-picture = Show a captured frame or live view to pick a point
drawing-pick-cancel = Picking…
drawing-pick-cancel-hint = Click a point in the viewer or click here to cancel
drawing-stop-follow = Stop Following
drawing-stop-follow-hint = Stop tracking and leave the drawing in place
drawing-tag-pick = CLICK THE POINT TO FOLLOW
drawing-tag-pick-good = CLICK TO FOLLOW THIS POINT
drawing-tag-pick-weak = TRACKING MAY DRIFT · TRY A CORNER OR DISTINCT MARK
drawing-tag-pick-plain = PICK A POINT WITH MORE DETAIL
drawing-tag-correct = DRAG TO THE POINT ON THIS FRAME
drawing-tag-correct-live = DRAG TO THE POINT'S CURRENT POSITION
drawing-tag-locating = FINDING THE POINT…
error-save-drawings = Could not save the drawings: { $error }

## Project errors

project-invalid-config = { $path } is not a valid config file: { $error }
project-unsupported-fps = Unsupported frame rate of { $fps } fps. Choose from { $supported }
project-config-empty = the file is empty
project-config-restored = { $path } was damaged. Brick restored its last saved copy and kept the damaged file as { $kept }.
project-config-missing = { $path } was missing. Brick restored its last saved copy.
project-config-lost = { $path } was damaged and had no usable copy. Brick reset it to the defaults and kept the damaged file as { $kept }.
project-take-lost = { $path } was damaged and had no usable copy. Brick put the take's frames back in the order they were captured, without holds, and kept the damaged file as { $kept }.
project-config-gone = { $path } was missing and had no copy. Brick made a new one with the defaults, named after the folder.
project-take-gone = { $path } was missing and had no copy. Brick put the take's frames back in the order they were captured, without holds.
backup-working = Backing up this project…
backup-done = This project is backed up in { $path }.
backup-failed = This project is not backed up: { $error }
error-backup = The project could not be backed up, and Brick will keep trying: { $error }
backup-same-folder = The backup folder, { $path }, is the folder the project is in or is inside the project. Choose another folder in Settings, on another drive if you can.
project-newer = This project was last saved by a newer version of Brick. Update Brick to open it.
project-exists = { $path } already contains a project
project-already-open = { $path } is already open in Brick.
project-already-exists = already exists
project-no-parent = { $path } has no parent folder.
project-copy-inside = { $path } is inside the project. Save the copy outside it.
project-no-scene = No such scene.
project-no-shot = No such shot.
project-no-light = No such light.
project-no-device-ids = No device IDs left. You can't add more DMX devices.
project-no-light-ids = No light IDs left. You can't add more lights.
project-no-numbers = No numbers left here. You can't add more.
project-no-take = No such take.
project-restore-gone = This is no longer in the trash.
project-restore-no-scene = The scene was removed or renamed. Restore the scene or change its name back.
project-restore-no-shot = The shot was removed or renamed. Restore the shot or change its name back.
project-restore-take-exists = The shot already has a take { $number }.
project-rollback-failed = { $error } Undoing the change also failed: { $cleanup }
project-frame-saving = Wait for the capture to finish saving before editing frames.
project-writer-stopped = The capture could not be written because saving stopped.
project-no-test-shot = No such test shot.
project-image-not-in-take = Image { $image } is not in this take.
project-name-empty = A name cannot be empty.
project-name-too-long = Use no more than { $max } characters.
project-bad-file-name = “{ $name }” isn't a valid project filename.
project-no-audio = This audio isn't in the shot.
project-axis-exists = The rig already has this axis.
project-motor-exists = Another axis is already that motor of that controller.
project-no-axis = No such axis on the rig.
project-no-axis-ids = No axis IDs left. You can't add more axes.
project-scene-not-complete = Choose a take for every shot before marking the scene as done.

## Settings • Controllers
app-settings-controllers = Control Pads
app-settings-pad-battery = Battery
app-settings-pad-battery-detail = The status bar shows it at 20% or less
app-settings-pad-battery-no-pad = No pad connected
app-settings-pad-battery-unknown = Update the pad's firmware
app-settings-pad-battery-plugged-in = { $percent }%, plugged in
app-settings-pad-brightness = Backlight brightness
app-settings-pad-brightness-detail = For a connected pad running Brick's firmware
controller-numpad = Numpad
controller-macro = Macro pad
controller-enable = Enable controller
controller-numpad-detail = Numpad shortcuts work only in the Animation tab and pause while you type.
controller-macro-detail = Use F13–F24 or learn other keys. Shortcuts work only in Animation and pause while typing.
controller-layout = Layout
controller-reset = Restore the selected layout and original input keys
controller-select = Press a button on your pad or click a key below. Nothing will be captured here.
controller-assignment = { $key } key
controller-unassigned = Unassigned
controller-search = Find a command
controller-live = Live view
controller-overlay = Onion skin
controller-loop = Loop
controller-count = Count…
controller-capture = Capture
controller-xsheet = X-sheet
controller-previous = Previous
controller-next = Next
controller-num-lock = Num Lock
controller-no-results = No matching commands
controller-on = On
controller-off = Off
controller-blank = Blank
controller-review = Review
controller-reset-layout = Reset Layout
controller-reset-key = Reset Key
controller-replace = Replace custom commands with the { $layout } layout? Learned keys stay.
controller-apply = Apply
controller-cancel = Cancel
controller-disabled = This controller is off. Enable it to use your assignments in Animation.
controller-turn-on = Enable
controller-learn = Learn Key
controller-learn-help = Assign a different physical key to this button
controller-listen = Press a key without modifiers. Escape cancels.
controller-taken = That input belongs to the { $key } button. Choose another key.
controller-conflict = When enabled, { $key } overrides the keyboard shortcut for { $command }.
controller-conflicts = Keyboard shortcuts overridden when enabled ({ $count }). Hover for details.
controller-playback = Playback
controller-view = View
controller-edit = Edit
controller-series = Capture multiple frames
controller-multi = Capture { $count }

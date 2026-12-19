# English text for Brick (L1-L6).
#
# This is the reference translation: it holds every key the program uses.
# A new language is a copy of this file named by its language tag (for
# example `de-DE.ftl`) with the text after each `=` translated, listed in
# LANGUAGES in `src/i18n.rs`. Keys a translation leaves out are shown in
# English.
#
# Values the program places into text are written `{ $name }`. Plurals use
# Fluent selectors, for example:
#
#     frames = { $count ->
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

## Tabs (W2)

tab-direct = Direct
tab-audio = Audio
tab-lighting = Lighting
tab-cinematography = Cinematography
tab-moco = MOCO
tab-animation = Animation
tab-export = Export

## Status bar (U3)

status-camera = Camera
status-camera-none = None connected
status-camera-connecting = { $name } (connecting…)
status-camera-connected = { $name } (connected)
status-camera-lost = { $name } (disconnected)
status-active = Active
status-active-take = { $scene }  /  { $shot }  /  Take { $take }
status-no-take = No take active
no-take-open-direct = Go to the Direct tab
status-frames = Frames
status-disk = Disk
status-disk-frames = { $frames ->
    [one] { $frames } frame left
   *[other] { $frames } frames left
}
status-disk-free = { $size } free
status-disk-hint = { $free } free on the disk the project is on. The last capture took { $frame }, so about { $frames } more fit.
status-disk-hint-no-capture = { $free } free on the disk the project is on. Once the active take has a capture, this shows about how many more frames fit.
status-frame-rate = Frame rate
status-film-complete = Film complete
status-film-percent = { $percent }%
status-film-percent-unknown = —
status-film-complete-hint = The share of the film's length that is recorded. Done scenes count what was recorded, other scenes their estimate from the script.
status-film-recorded = Shot
status-film-recorded-hint = The length of the film recorded so far: the chosen takes of every scene marked as done.

## Opening, creating, and copying projects (F3-F9)

open-project-title = Open Project
project-copy-name = { $name } copy
copying-project = Copying project…

## Errors shown in the main window (U5)

error-read-script = Could not import { $file }: { $error }
error-import-script = Could not finish importing the script: { $error }
error-read-settings = Could not read the application settings: { $error }
error-save-theme = Could not save the theme: { $error }
warning-stabilizer-on = The lens's image stabilizer was on for the last picture. On a tripod it can move the picture slightly between frames, so turn off the stabilizer switch on the lens.
error-keep-awake = Could not keep the computer awake while the project is open: { $error }
keep-awake-reason = Animating a project
error-save-ui-scale = Could not save the UI scale: { $error }
error-save-tab = Could not save the tab shown: { $error }
error-save-settings = Could not save the settings: { $error }
error-save-animation = Could not save the Animation tab layout: { $error }
error-save-cinematography = Could not save the Cinematography preferences: { $error }
error-save-audio-layout = Could not save the Audio tab layout: { $error }
error-save-lighting-layout = Could not save the Lighting tab layout: { $error }
error-save-moco-layout = Could not save the MOCO tab layout: { $error }
error-save-guides = Could not save the project's composition guides: { $error }
error-create-menu-bar = Could not create the menu bar: { $error }
error-background-failed = A background task failed unexpectedly: { $error }
error-open-stopped = Opening the project stopped unexpectedly.
error-open-project = Could not open the project: { $error }
error-last-project-missing = The last project, { $path }, no longer exists.
error-open-last-project = Could not open the last project, { $path }: { $error }
error-save-recent = Could not save the recent projects: { $error }
error-open-project-folder = Could not open { $path }: { $error }
error-disk-almost-full = The disk the project is on is almost full: only about { $frames } more frames fit, with { $free } free. Make room before capturing more.
error-disk-almost-full-no-capture = The disk the project is on is almost full, with { $free } free. Make room before capturing more.
error-save-frame-rate = Could not save the frame rate: { $error }
error-rename-project = Could not rename the project: { $error }
error-empty-trash = Could not empty the trash: { $error }
error-restore = Could not put it back: { $error }
error-clear-cache = Could not clear the cache: { $error }
error-open-bug-report = Could not open the bug report page: { $error }
error-open-feature-request = Could not open the feature request page: { $error }
error-not-a-project = { $path } is not a Brick project because it has no project.conf.
error-capture-unfinished = The camera did not finish the capture before the project closed.
error-create-project = Could not create the project: { $error }
error-copy-stopped = The copy stopped unexpectedly.
error-open-copied-project = Could not open the copied project: { $error }
error-save-copy = Could not save the project as a copy: { $error }
error-save-last-camera = Could not save the last used camera: { $error }
error-unexpected-capture = A capture arrived that nothing was waiting for.
error-test-shot-orphaned = The test shot was not saved because its shot no longer exists.
error-save-test-shot = Could not save the test shot: { $error }
error-frame-orphaned = The frame was not saved because its take no longer exists.
error-save-frame = Could not save the frame: { $error }
error-use-test-settings = Could not use the test shot's settings: { $error }
error-save-camera-settings = Could not save the camera settings: { $error }
error-save-orientation = Could not save how the camera is mounted: { $error }
error-add-audio = Could not add { $file }: { $error }
error-add-reference = Could not use { $file } as the reference video: { $error }
error-save-audio = Could not save the shot's audio: { $error }

## Project picker (P2)

picker-new-project = New Project…
picker-open-project = Open Project…
picker-recent = Recent projects
picker-no-recent = No recent projects
picker-no-recent-hint = Projects you create or open are listed here.
picker-missing = Missing
picker-open = Open
picker-open-folder = Open folder
picker-remove = Remove from recent projects
picker-remove-hint = Remove from recent projects. The project itself is not touched.
picker-no-frames = No frames yet
picker-frames = { $count ->
    [one] { $count } frame
   *[other] { $count } frames
}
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
dialog-save-as-explanation = The whole project is copied and the copy is opened. The original is left unchanged.
dialog-name = Name
dialog-name-hint = Name your project
dialog-location = Location
dialog-browse = Browse…
dialog-choose-location = Choose a location
dialog-frame-rate = Frame rate
project-settings-title = Project Settings
project-settings-storage = Storage
project-settings-frame-rate-faster = Everything already animated will play faster, at { $fps } fps instead of { $was }.
project-settings-frame-rate-slower = Everything already animated will play slower, at { $fps } fps instead of { $was }.
project-settings-trash = Trash
project-settings-cache = Cache
project-settings-usage = { $files ->
    [one] 1 file
   *[other] { $files } files
} · { $size }
project-settings-usage-empty = Empty
project-settings-usage-unknown = Could not be measured: { $error }
project-settings-removed = Removed
project-settings-removed-note = Scenes, shots, and takes removed on the Direct tab stay in the trash until it is emptied, and can be put back.
project-settings-removed-scene = { $frames } · Scene · { $when }
project-settings-removed-shot = { $frames } · Shot in { $scene } · { $when }
project-settings-removed-take = { $frames } · { $scene } / { $shot } · { $when }
project-settings-removed-take-name = Take { $number }
project-settings-removed-no-frames = No frames
project-settings-restore = Restore
project-settings-restore-hint = Put it back where it was
project-settings-empty-trash = Empty Trash…
project-settings-empty-trash-confirm = { $files ->
    [one] Permanently delete 1 file?
   *[other] Permanently delete { $files } files?
}
project-settings-empty-trash-warning = This cannot be undone.
project-settings-delete = Delete Permanently
project-settings-clear-cache = Clear Cache
project-settings-save = Save
app-settings-title = Settings
app-settings-projects = Projects
app-settings-project-location = Location
app-settings-project-location-detail = The folder new projects are saved in, unless another is chosen when one is created. Left empty, the default is used.
app-settings-capture = Capture
app-settings-countdown = Countdown
app-settings-live-view = Live view
app-settings-disk = Disk
app-settings-low-disk = Low disk warning
app-settings-low-disk-detail = Once fewer frames fit on the disk the project is on than play in this many minutes, the status bar shows how many are left, in red. 0 shows it only when the disk is almost full.
app-settings-low-disk-tooltip = Minutes of frames, at the project's frame rate, up to 60.
app-settings-black-while-capturing = Black while capturing
app-settings-black-while-capturing-detail = Live view turns pitch black from when a capture starts until it is done, so the screen does not light the set. Off, live view shows as it is.
app-settings-webcams = Webcams
app-settings-frame-averaging-detail = Averages each webcam capture over this many frames to lower the noise of a still set. Anything that moves blurs. New shots start with it; a shot's own is changed on the Cinematography tab.
app-settings-dslrs = DSLRs
app-settings-camera-screen = Live view on the camera
app-settings-camera-screen-detail = Off keeps the camera's own screen dark while live view is shown here, so it does not light the set or run down the battery. It is left as it was once live view stops.
app-settings-turn-off-stabilizer = Turn off the stabilizer
app-settings-turn-off-stabilizer-detail = On a tripod, a lens's stabilizer can move the picture between frames. It is turned off while the camera is open and back on after, where the camera allows it: on Canon, some newer cameras with RF lenses.
app-settings-stabilizer-warning = Warn when the stabilizer is on
app-settings-stabilizer-warning-detail = After a picture is taken with the stabilizer on, a warning asks for its switch on the lens to be turned off.
app-settings-capture-delay = Delay
app-settings-capture-delay-tooltip = Seconds to count down before each capture, up to 60. 0 captures at once.
app-settings-capture-delay-detail = Counts down before a frame or test shot is taken, so hands and shadows can leave the set. Capture again to stop it. 0 captures at once.
capture-countdown = Cancel ({ $seconds })
app-settings-window = Window
app-settings-remember-window = Remember window position
app-settings-remember-window-detail = At launch, the window opens on the monitor, at the place and size, it was in when Brick last quit. Off, it opens at its default size where the system puts it.
app-settings-power = Power
app-settings-keep-awake = Keep awake
app-settings-on = On
app-settings-off = Off
app-settings-audio = Audio
app-settings-scrub-audio = Hear frames while scrubbing
app-settings-scrub-audio-detail = On the Audio tab, each frame the playhead is stepped or dragged to plays for a moment, to find sounds frame by frame.
app-settings-keep-awake-detail = While a project is open, the screen stays on and the computer does not sleep, so the camera stays connected between frames. Closing a laptop's lid still puts it to sleep.
app-settings-reopen-last-project = Reopen last project
app-settings-reopen-last-project-detail = At launch, the project open when Brick last quit opens again. Off, Brick starts at the project picker.
app-settings-frame-rate-detail = New projects start at this frame rate. A project's own can be changed later in Project Settings.
app-settings-sounds = Sounds
app-settings-playback = Playback
app-settings-playback-volume = Playback volume
app-settings-play-side = Playback resolution
app-settings-play-side-detail = Larger frames are sharper but slower to play.
app-settings-playback-volume-detail = How loud the project's audio and reference video play on the Animation, Audio, and Export tabs, 100% being as mixed. Sound effects keep their own volume.
app-settings-sound-effects = Sound effects
app-settings-sounds-enabled = Play sound effects
app-settings-sounds-enabled-detail = Sounds heard when a capture starts and when it is done, so the set can be left without watching the screen. Off silences them all.
app-settings-sounds-volume = Volume
app-settings-sounds-volume-detail = How loud every sound effect plays, 100% being as it was recorded. 30% by default.
app-settings-sound-preview = Play
app-settings-sound-preview-tooltip = Hear this sound now
app-settings-sound-choose = Choose a sound for { $effect }
app-settings-sound-choose-tooltip = Pick an audio file to play instead
app-settings-sound-reset-tooltip = Use Brick's own sound
sound-capture-start = Capture start
sound-capture-start-detail = Heard as the camera is asked for a frame or a test shot, once any countdown has run out.
sound-capture-done = Capture done
sound-capture-done-detail = Heard once the camera has taken the frame or test shot.
sound-unreadable = The { $effect } sound { $path } cannot be read, so Brick's own plays instead: { $error }
sound-builtin-unreadable = Brick's own { $effect } sound cannot be read: { $error }
sound-unplayable = A sound effect cannot be played: { $error }
app-settings-reset = Default
app-settings-reset-tooltip = Use the default location: { $path }
app-settings-error-no-folder = { $path } is not a folder.
app-settings-estimates = Script estimates
app-settings-seconds-per-page = Time a page
app-settings-seconds-suffix = { " " }s
app-settings-minutes-suffix = { " " }min
app-settings-seconds-per-page-detail = Screen time a page of script runs. The industry rule of thumb is a minute; fast animation runs shorter, long silent action longer.
app-settings-lines-per-page = Lines a page
app-settings-lines-per-page-detail = Lines on a page in the standard screenplay format, 55 by the rule of thumb. Scenes are estimated in eighths of such a page.
app-settings-estimates-reset-tooltip = Use the industry standard: 60 s a page, 55 lines a page
app-settings-xsheet = X-sheet
app-settings-xsheet-column = { $column } column
app-settings-xsheet-reset-tooltip = Use the program's own titles
app-settings-xsheet-explanation = The titles the X-sheet's columns show in shots that have not renamed them; a shot renames one by clicking its title on the Animation tab. Left empty, the program's own is used.
app-settings-shortcuts = Keyboard Shortcuts
app-settings-shortcuts-explanation = A command can have up to three shortcuts: a key, or up to three keys held together, with Ctrl, Cmd, Alt, or Shift. Click a shortcut to remove it.
app-settings-general = General
app-settings-shortcut-add-tooltip = Click, then press the keys. The shortcut is added when they are let go
app-settings-shortcut-press = Press keys…
app-settings-shortcut-pressing = { $shortcut }…
app-settings-shortcut-press-tooltip = Press the keys and let go, or click to cancel
app-settings-shortcut-remove-tooltip = Remove this shortcut
app-settings-shortcut-reset-tooltip = Use this command's default shortcuts
app-settings-shortcuts-reset-all = Reset All
app-settings-shortcuts-search = Search commands or keys
app-settings-shortcuts-no-match = No command matches the search.
app-settings-shortcut-add = + Add
app-settings-shortcuts-reset-all-tooltip = Use the default shortcuts for every command
app-settings-lighting = Lighting
app-settings-home-assistant = Home Assistant
app-settings-ha-address = Server
app-settings-ha-token = Access token
app-settings-ha-token-hint = Long-lived access token
app-settings-ha-test = Test
app-settings-ha-test-tooltip = Ask the server for its lights, to check its address and the token
app-settings-ha-testing = Asking the server…
app-settings-ha-answered = { $count ->
    [one] The server answered and has 1 light.
   *[other] The server answered and has { $count } lights.
}
app-settings-ha-explanation = Lights in Home Assistant are set through this server, at its address starting with http:// or https://, such as http://homeassistant.local:8123. An HTTPS server's certificate must be trusted by this computer. Make a long-lived access token at the bottom of your profile page in Home Assistant and paste it here. The token is kept in this computer's settings, not the project.
app-settings-dmx = DMX
app-settings-dmx-output = Output
app-settings-dmx-send-to = Send to
app-settings-dmx-broadcast = Broadcast to the whole network
app-settings-dmx-multicast = Multicast
app-settings-dmx-art-net-tooltip = The address of the Art-Net node, or leave empty to broadcast to every node on the network
app-settings-dmx-sacn-tooltip = The address of the sACN receiver, or leave empty to multicast each universe to its group
app-settings-dmx-port = Port
app-settings-dmx-pick-port = Pick the interface's port
app-settings-dmx-no-ports = No serial ports found. Plug the interface in and refresh.
app-settings-dmx-refresh-tooltip = Look for serial ports again
app-settings-dmx-explanation = DMX fixtures on the Lighting tab are sent through this output: Art-Net or sACN to a node on the network, or an ENTTEC DMX USB Pro, or an interface that speaks its protocol, on a serial port. Universes are numbered from 1, so Art-Net's first universe, 0, is universe 1. The USB interface sends universe 1.
size-bytes = { $size } B
size-kb = { $size } KB
size-mb = { $size } MB
size-gb = { $size } GB
dialog-project-folder = Saved as { $path }
dialog-error-no-name = Enter a name for the project.
dialog-error-no-location = Choose a location for the project.
dialog-error-relative-location = The location must be a full path.
dialog-error-exists = { $path } already exists.

## File and Help menus (F1-F16)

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
menu-capture = Capture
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

## UI scale (U10)

ui-scale-percent = { $percent }%

## Keyboard Shortcuts dialog (F13)

shortcuts-title = Keyboard Shortcuts
shortcuts-file = File
shortcuts-file-scope = Every tab
shortcuts-window = Window
shortcuts-window-scope = Every tab, with a project open
shortcuts-audio = Audio
shortcuts-audio-scope = Audio tab
shortcuts-lighting = Lighting
shortcuts-lighting-scope = Lighting tab
shortcuts-cinematography = Cinematography
shortcuts-cinematography-scope = Cinematography tab
shortcuts-moco = MOCO
shortcuts-moco-scope = MOCO tab
shortcuts-animation = Animation
shortcuts-animation-scope = Animation tab
shortcuts-export = Export
shortcuts-export-scope = Export tab
shortcut-new-project = New project
shortcut-open-project = Open project
shortcut-save-project-as = Save project as
shortcut-close-project = Close project
shortcut-quit = Quit
shortcut-settings = Settings
shortcut-switch-tab = Go to the { $tab } tab
shortcuts-none = No shortcut
shortcuts-or = or
shortcuts-hint = Press any shortcut to find what it does
shortcuts-holding = and now a key
shortcuts-found-none = Not used by any command
shortcuts-found-many = { $count } commands, each on its own tab
shortcuts-searching = Type to search. Esc goes back to pressing shortcuts.
shortcuts-search = Search, or press { $shortcut }
shortcuts-search-clear = Clear the search
shortcuts-no-match = Nothing matches “{ $search }”
shortcuts-no-match-detail = Try a key, such as Space, or a word, such as frame.
shortcuts-this-tab = This tab
shortcuts-this-tab-tooltip = The tab you are on
shortcuts-change = Change Shortcuts…
shortcuts-change-tooltip = Open Settings at its keyboard shortcuts
# A tooltip followed by the shortcuts that do the same, for example
# "Play or stop  (Space, K)".
shortcut-hint = { $action }  ({ $shortcut })
keymap-error-taken = { $shortcut } is already used for "{ $command }" ({ $group }). Remove it there first.
keymap-error-typing = { $shortcut } would stop that key being typed in text fields. Shortcuts that work on every tab need Ctrl, Cmd, or Alt, or a function key.
keymap-error-full = { $count ->
    [one] A command can have only one shortcut.
   *[other] A command can have at most { $count } shortcuts.
}

## The title card of About Brick and the project picker (F16, P2)

title-card-byline = An opinionated stop motion program
title-card-buddy = Make Buddy hop

## About Brick (F16)

about-version = Version
about-license = License
about-source = Source code
about-third-party = Third party components ({ $count })
about-edsdk = Canon DSLR support uses the Canon EDSDK. This software is based in part on the work of the Independent JPEG Group.
error-open-in-browser = Could not open { $url } in the browser: { $error }

## Report a Bug and Open Log Folder (F14, F15)

error-no-log-dir = This system has no log directory.
error-open-log-folder = Could not open the log folder { $path }: { $error }
error-crashed-last-time = Brick closed unexpectedly last time. To report it, attach its crash report, { $file }, from the log folder (Help menu, Open Log Folder).

shortcut-capture = Capture frame
shortcut-capture-frames = Capture { $count } frames
shortcut-capture-custom = Capture a number of frames
shortcut-capture-test-shot = Capture test shot
shortcut-play-stop = Play / stop
shortcut-previous-frame = Previous frame
shortcut-next-frame = Next frame
shortcut-first-frame = First frame
shortcut-last-frame = Last frame
shortcut-live-view = Return to live view
shortcut-remove-frame = Remove selected frame
shortcut-remove-previous-frame = Remove previous frame (press twice)
shortcut-replace-frame = Replace the selected frame, or stop replacing it
shortcut-overlay = Toggle onion skinning or the difference view
shortcut-guides = Toggle the composition guides
shortcut-loop = Toggle loop
shortcut-high-res = Toggle high resolution playback
shortcut-timeline = Collapse or expand the timeline
shortcut-xsheet = Show or hide the X-sheet
shortcut-reference = Show or hide the reference video
shortcut-drawing = Show or hide the drawing panel
shortcut-notes = Show or hide the notes
shortcut-mute = Mute or unmute the audio of playback
shortcut-play-audio = Play / stop the shot's audio
shortcut-audio-first = First frame
shortcut-audio-last = End of the audio
shortcut-audio-remove = Remove the selected sound
shortcut-audio-earlier = Move the selected sound a frame earlier
shortcut-audio-later = Move the selected sound a frame later
shortcut-audio-deselect = Cancel a drag, or deselect the sound
shortcut-play-lighting = Play / stop the lighting
shortcut-lighting-last = End of the shot
shortcut-lighting-add-key = Add a key for the selected light at the playhead
shortcut-lighting-remove = Remove the selected keys
shortcut-lighting-earlier = Move the selected keys a frame earlier
shortcut-lighting-later = Move the selected keys a frame later
shortcut-lighting-deselect = Cancel a drag, or deselect the keys or light
shortcut-lighting-select-all = Select every key
shortcut-lighting-previous-key = Go to the previous key
shortcut-lighting-next-key = Go to the next key
shortcut-play-moco = Play / stop the timeline
shortcut-moco-add-key = Add a key for the selected axis at the playhead
shortcut-moco-remove = Remove the selected key
shortcut-moco-deselect = Cancel a drag, or deselect the key
shortcut-undo = Undo
shortcut-redo = Redo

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

## Direct tab (DT1-DT8)

default-scene-name = Scene { $number }
default-shot-name = Shot { $number }
direct-scenes = Scenes
direct-shots = Shots
direct-takes = Takes
direct-frames = Frames
direct-add-scene = Add scene
direct-add-shot = Add shot
direct-add-shot-disabled = Select a scene to add a shot to it.
direct-new-take = New take
direct-no-scenes = This project has no scenes yet.
direct-no-shots = This scene has no shots yet.
direct-no-takes = This shot has no takes yet.
direct-select-shot = Select a shot to see its takes.
direct-no-frames = No frames
direct-badge-active = ACTIVE
direct-badge-chosen = CHOSEN
direct-make-active = Make active
direct-make-active-hint = Capture and playback work on the active take.
direct-active-take = Active take
direct-active-take-note = Capture and playback work on this take.
direct-mark-chosen = Mark as chosen take
direct-clear-chosen = Clear chosen take
direct-chosen-hint = Export uses the chosen take of each shot.
direct-chosen-take = Chosen take
direct-none = None
direct-project = Project
direct-frame-rate = Frame rate
direct-location = Location
direct-select-something = Select a scene, shot, or take to edit it.
direct-scene-number = Scene { $number }
direct-shot-number = Shot { $scene }.{ $shot }
direct-duration = Duration
direct-notes = Notes
direct-notes-hint-scene = Click here and type notes for this scene, such as its set, props, and lighting.
direct-notes-hint-shot = Click here and type notes for this shot, such as its framing and what moves in it.
direct-notes-hint-take = Click here and type notes for this take, such as what went well and what to fix next time.
direct-notes-tutorial =
    Notes are Markdown, styled as you type:
    ## Hashes start a heading
    - A dash starts a list item
    Wrap words for **bold**, *italics*, ~~strikethrough~~, or `code`
    > A greater-than sign starts a quote
direct-move-up = Move up
direct-move-down = Move down
direct-remove-scene = Remove scene…
direct-remove-shot = Remove shot…
direct-remove-take = Remove take…
direct-import-script = Import script…
direct-import-script-hint = Builds or updates the scene list from a film script: Fountain, Final Draft, Fade In, Highland, Celtx, PDF, Word, OpenDocument, RTF, or plain text.
direct-script-scene = Script scene
direct-shot-scene = Scene
direct-shot-scene-hint = Moves the shot with its takes and test shots to another scene. Shots can also be dragged in the scene list.
direct-badge-done = DONE
direct-script = Script
direct-estimate = Estimate
direct-estimate-hint = Estimated from the scene's length in the script, which can be tweaked in Settings.
direct-script-not-in-draft = This scene is not in the script last imported, so it has no part of the script to show.
direct-script-no-copy = The script this scene came from is not kept in the project. Import it again to read the scene here.
direct-script-failed = The script kept in the project could not be read: { $error }
direct-chosen-takes = Chosen takes
direct-chosen-of = { $chosen } of { $shots ->
    [one] { $shots } shot
   *[other] { $shots } shots
}
direct-recorded = Recorded
direct-done-note = The film length counts this scene as recorded.
direct-mark-done = Mark scene as done
direct-mark-done-hint = The film length counts the recorded length of a done scene instead of its estimate.
direct-mark-done-disabled = Every shot of the scene needs a chosen take before it can be done.
direct-mark-not-done = Mark scene as not done
direct-mark-not-done-hint = The film length goes back to the scene's estimate.
film-length = Film length
film-length-total = About { $length }
film-length-total-hint = Done scenes count what was recorded, other scenes their estimate from the script.
film-length-recorded = { $length } recorded · { $done } of { $scenes ->
    [one] { $scenes } scene
   *[other] { $scenes } scenes
} done
film-length-empty = Import a script to estimate the film's length, or mark scenes as done to count what was recorded.
film-length-unknown = { $count ->
    [one] { $count } scene has no estimate
   *[other] { $count } scenes have no estimate
}
film-length-unknown-hint = Scenes that are not in the script and not done are left out of the film length.
film-scene = Scene { $number } · { $name }
film-scene-recorded = Recorded: { $length }

script-import-pick = Import Script
script-filter = Film scripts
script-reading = Reading script…
script-import-title = Import script
script-found = { $count ->
    [one] The script has { $count } scene.
   *[other] The script has { $count } scenes.
}
script-up-to-date = The scene list already matches the script.
script-summary = { $new ->
    [one] { $new } new scene
   *[other] { $new } new scenes
}, { $renamed } renamed, { $kept } not in the script.
script-import-note = Scenes are put in the script's order. Scenes that are not in the script are kept with their shots and takes, after the scene they followed. A copy of the script is kept in the project.
script-new-draft = The scene list already matches the script, but the script has changed. Importing keeps the new draft in the project.
script-estimate = { $eighths ->
    [8] 1 page
   *[other] { $pages } pages
} · about { $length }
script-import-confirm = Import
script-change-new = NEW
script-change-renamed = RENAMED
script-change-not-in-script = NOT IN SCRIPT
script-renamed-from = Was “{ $name }”
script-scene-number = Scene { $number }
script-read-stopped = Reading the script stopped unexpectedly.
script-io-error = { $path }: { $error }
script-unsupported = .{ $extension } files cannot be imported. Supported script formats: { $supported }
script-unreadable = The file could not be read as a script: { $error }
script-no-content = the file holds no script text
script-pdf-failed = the PDF is damaged or uses features that cannot be read
script-no-scenes = No scene headings (such as INT. or EXT.) were found in the script.
error-save-changes = Could not save changes: { $error }

## Export tab (EX1-EX10)

export-what = Export
export-film = Whole film
export-no-chosen = NO CHOSEN TAKE
export-title = Exporting
export-chosen-explanation = The chosen take of each shot is exported.
export-take-explanation = Only this take is exported, whether or not it is the chosen take.
export-frames = Frames
export-skipped = { $count ->
    [one] This shot has no chosen take and is left out.
   *[other] These { $count } shots have no chosen take and are left out.
}
export-takes = Takes
export-takes-hint = Pick the take of each shot to export. It becomes the shot's chosen take. Click a shot to see it on the Direct tab.
export-no-chosen-option = No chosen take
export-no-takes = No takes yet
export-skipped-link-hint = Show this shot on the Direct tab
export-format = Format
export-format-original = Original
export-format-jpeg = JPEG
export-format-png = PNG
export-original-hint = The final images are copied exactly as the camera made them: RAW files, or JPEGs for shots captured as JPEG.
export-resolution = Resolution
export-full-resolution = Full resolution
export-height = { $height } pixels high
export-resolution-hint = Frames are scaled down to this height, keeping their shape. Smaller frames keep their size.
export-destination = Destination
export-destination-hint = Folder to write the frames to
export-destination-rule = Choose an empty folder outside the project. A folder that does not exist yet is created.
export-choose-destination = Choose a folder to export to
export-start = Export
export-running = Exporting frames…
export-canceling = Canceling and removing the exported frames…
export-progress = { $done } of { $total } frames
export-done = { $count ->
    [one] Exported { $count } frame to { $path }.
   *[other] Exported { $count } frames to { $path }.
}
export-open-folder = Open folder
export-canceled = The export was canceled. The frames it wrote were removed.
export-error-nothing = There are no frames to export.
export-error-no-destination = Choose a folder to export to.
export-error-relative-destination = The destination must be a full path.
export-error-inside-project = { $path } is inside the project. Export to a folder outside it.
export-error-not-a-folder = { $path } is not a folder.
export-error-not-empty = { $path } is not empty. Choose an empty folder so the export does not mix with other files.
export-error-read-destination = Could not read { $path }: { $error }
export-error-read = Could not read { $path }: { $error }
export-error-write = Could not write { $path }: { $error }
export-error-stopped = The export stopped unexpectedly.
export-error-failed = Could not export: { $error }
export-error-open-folder = Could not open { $path }: { $error }
export-error-sound = Could not read the sound { $path }: { $error }
# How much room an export takes (EX13).
export-size = Size
export-size-about = About { $size }
export-size-working = Working it out…
export-size-unknown = Unknown
export-free-space = { $size } free on this disk
# A number of bytes, for example "1.4 GB". The units are B, KB, MB, GB, and
# TB.
export-bytes = { $number } { $unit }
export-error-no-room = Not enough room: the export needs { $needed } and the disk has { $free } free.
export-warning-no-room = The export needs about { $needed } and the disk has { $free } free, so it may not fit.

## The Export tab's preview (EX11, EX12)

export-position = Frame { $frame } of { $frames }
export-preview-empty = Nothing to play
export-preview-empty-detail = Capture frames for these shots to see them here.
export-preview-empty-skipped = No shot here has a chosen take yet. Click one in the filmstrip to choose its take on the Direct tab.
export-preview-unreadable = This frame could not be read
export-play-hint = Play what is exported with its sound, or from the start once it has reached the end
export-first-hint = Go to the first frame
export-previous-hint = Step back a frame
export-next-hint = Step forward a frame
export-last-hint = Go to the last frame
export-loop-hint = Play over and over
export-mute-hint = The shots' audio plays with the frames. Click to mute it
export-unmute-hint = The shots' audio is muted. Click to hear it with the frames
export-reading-sound = Reading the shots' audio…
# A shot left out of the export, in the filmstrip, for example
# "1.3  Opening / Wide shot".
export-missing-hint = { $shot } has no chosen take and is left out. Click to choose one on the Direct tab.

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
remove-trash-note = Nothing is deleted until the trash is emptied. Until then, it can be put back from Project Settings.
remove-confirm = Move to trash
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

## Cinematography tab (CT1-CT11)

cine-live-view = Live view
cine-compare = Compare
cine-compare-hint = Compare the selected test shot with live view or another test.
cine-source-test = Test { $number }
cine-source = { $letter } · { $source }
cine-source-pick = Choose picture { $letter }
cine-source-show = Show picture { $letter }
cine-side = Side by side
cine-wipe = Wipe
cine-wipe-hint = Drag across the picture to move the divider.
cine-difference = Difference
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
cine-flicker = Run test
cine-flicker-disabled = Select a take and connect a camera. Wait for any countdown or capture to finish.
cine-flicker-hint = Keep the set still. Take a temporary series of pictures without adding them to the project.
cine-pictures = pictures
cine-flicker-count = Number of pictures (2–50)
cine-flicker-progress = { $done } / { $total }
cine-flicker-failed = Flicker test stopped. Could not read matching previews.
cine-flicker-range = Range
cine-flicker-luma = Luma
cine-flicker-mean = Mean luma
cine-flicker-samples = { $count } pictures
cine-flicker-rate = { $fps } fps
cine-flicker-range-hint = Difference between the highest and lowest picture averages, on a scale of 0–255.
cine-flicker-point = Picture { $number } · Mean luma { $luma } / 255
cine-flicker-local = Local RGB range · { $value } / 255
cine-flicker-heat = Variation
cine-flicker-play = Play at { $fps } fps
cine-flicker-stop = Stop playback
cine-flicker-map-hint = Warmer colors show more change. The scale shows the largest change in red, green or blue for each area, in levels out of 255.
cine-flicker-clear = Clear results
cine-compare-disabled = Select a test shot to compare it with live view or another test.
cine-zoom = Zoom
cine-zoom-fit = Fit
cine-zoom-level = { $level }×
cine-depth-of-field = Depth of field
cine-depth-of-field-hint = Show live view at the aperture the picture is taken at, so it shows how much is in focus. Cameras otherwise show it with the lens wide open, which is brighter but has less in focus.
cine-depth-of-field-disabled = This camera cannot preview the depth of field.
guides = Guides
guides-pick = Choose the aspect ratio and guides
guides-aspect = Aspect ratio
guide-thirds = Thirds
guide-center = Center
guide-none = No guide
cine-guides-hint = Show composition guides over the viewer. Saved with the project and shared with the Animation tab
guide-aspect-hint = Shade the picture outside this aspect ratio. Saved with the project and shared by the Cinematography and Animation tabs
guide-shade = Bars
guide-shade-hint = How dark the bars outside the aspect ratio are. Fully dark crops the picture to the aspect ratio and fills the view with it. Double click to reset
guide-safe = Broadcast safe
guide-safe-hint = Action safe (solid, 93%) and title safe (dashed, 90%) areas
cine-test-unreadable = Could not show test shot { $number }
cine-test-shots = Test shots
cine-test-shots-none = No test shots yet. Test shots are for checking light and exposure; they never become part of a take.
cine-unreadable = Unreadable
cine-camera-settings = Camera settings
cine-scopes = Scopes
cine-scopes-live = Live view
cine-scopes-test = Test shot { $number }
cine-scopes-none = No picture
cine-scopes-hide = Collapse scopes
cine-scopes-hide-hint = Fold the scopes away and stop measuring the picture
cine-scopes-show = Expand scopes
cine-scopes-show-hint = Show the scopes and measure the picture again
cine-scopes-resize-hint = Drag to make the scopes taller or shorter. Double click to return them to their default height.
cine-scopes-failed = Could not read the picture: { $reason }
cine-scope-histogram = Histogram
cine-scope-histogram-hint = How many pixels have each brightness, from black at the left to white at the right. The gray fill is brightness and the lines are the red, green, and blue channels.
cine-scope-waveform = Waveform
cine-scope-waveform-hint = How bright each part of the picture is, from its left edge to its right, with black at the bottom and white at the top.
cine-scope-parade = Parade
cine-scope-parade-hint = The waveform of the red, green, and blue channels side by side. Channels at different heights on something neutral show a color cast.
cine-scopes-crushed = Crushed { $percent }
cine-scopes-crushed-hint = The share of the picture that is pure black, with no detail left in the shadows.
cine-scopes-blown = Blown { $percent }
cine-scopes-blown-hint = The share of the picture with a channel at full brightness, losing detail in the highlights.
cine-settings-no-camera = Connect a camera to change its settings.
cine-image = Image
cine-capture-settings = Capture
cine-lens = Lens
cine-orientation = Orientation
cine-upside-down = Upside down
cine-upside-down-hint = The camera is mounted upside down. Live view and the frames are turned half a turn so they are seen the right way up. The camera's own files are kept as it made them.
cine-mirrored = Mirrored
cine-mirrored-hint = Live view and the frames are mirrored left to right, as for a camera that films the set through a mirror. The camera's own files are kept as it made them.
cine-color-temperature = Color temperature
cine-lens-focus = Lens focus
cine-lens-focus-disabled = Lens focus is driven while live view runs.
cine-focus-small = a small step
cine-focus-medium = a medium step
cine-focus-large = a large step
cine-focus-nearer = Focus nearer by { $step }
cine-focus-farther = Focus farther by { $step }
cine-focus-near = Near
cine-focus-far = Far
cine-autofocus = AF
cine-autofocus-hint = Focus once on the middle of the magnified area, or of the picture. Captures never autofocus.
cine-slider-default = Double-click to go back to { $value }.
cine-frame-averaging-hint = Each capture averages this many frames from the webcam to lower its noise. Anything that moves while they are taken blurs.
cine-no-take = Make a take active on the Direct tab to set its shot's camera settings and take test shots.
cine-test-shot = Test shot
cine-capturing = Capturing…
cine-capture-test-shot = Capture Test Shot
cine-capture-test-shot-disabled = Needs a connected camera and an active take.
cine-iso-value = ISO { $value }
cine-ev = { $stops } EV
cine-ev-unknown = — EV
cine-ev-hint = Exposure compared with the shot. Click to make this 0 EV.
cine-ruler-locked = { $setting } is locked.
cine-ruler-drag = Drag to change { $setting }.
cine-ruler-trade = Drag to trade { $first } and { $second } at the same exposure.
cine-ruler-link = Drag to adjust { $first } and { $second } together. Click to link them by locking { $other }.
cine-ruler-unlink = Drag to adjust { $first } and { $second } together. Click to unlink them.
cine-ruler-step-left = Move { $first } and { $second } one step left at the same exposure.
cine-ruler-step-right = Move { $first } and { $second } one step right at the same exposure.
cine-ruler-auto = Auto
cine-lock = Lock { $setting } so the other two trade without changing the exposure
cine-unlock = Unlock { $setting }
cine-camera = Camera
cine-no-camera = No camera
cine-no-cameras = No cameras detected
cine-choose-camera = Choose a camera
cine-connecting = Connecting…
cine-disconnected = Disconnected: { $reason }
cine-test-shot-number = Test shot { $number }
cine-test-no-settings = No camera settings were recorded with this test shot.
cine-test-shot-uses = The shot uses { $value }.
cine-test-shot-uses-camera = The shot uses the camera's value.
cine-use-settings = Use these settings
cine-use-settings-hint = Make these the shot's settings and set the camera to them.
cine-use-settings-disabled = The shot already uses these settings.
cine-setting-value = { $setting }: { $value }
cine-pane-test = TEST { $number }
cine-live-no-camera = No camera connected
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
camera-focus-unsupported = This camera's focus cannot be driven from Brick.
camera-focus-failed = Could not move the focus: { $error }
camera-depth-of-field-unsupported = This camera cannot preview the depth of field.
camera-depth-of-field-failed = Could not preview the depth of field: { $error }
camera-live-view-off = Live view is off.
camera-no-live-view-frame = No live view frame
camera-unreadable-live-view = Unreadable live view frame: { $error }
camera-no-final-quality = The camera is set to save neither RAW nor JPEG. Pick a resolution on the Cinematography tab.
camera-no-image = The camera sent no RAW file or JPEG.
camera-raw-without-jpeg = The camera's RAW file holds no JPEG to preview it with.
camera-incomplete-jpeg = The camera sent an incomplete JPEG.
camera-unreadable-capture = The captured image could not be read: { $error }
camera-encode-failed = Could not encode the image: { $error }
camera-turn-failed = The captured image could not be turned the way the camera is mounted.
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
camera-webcam-averaging-size-changed = The webcam changed its picture size while frames were being averaged.
camera-webcam-unsupported-resolution = This webcam does not support the resolution { $value }.
camera-webcam-refused-resolution = The webcam refused the resolution
camera-webcam-chose-resolution = The webcam chose { $chosen } instead of { $value }.
camera-webcam-unsupported-setting = This webcam does not support { $setting } { $value }.
camera-webcam-refused-setting = The webcam refused the setting
camera-webcam-no-format = the webcam sends no picture format Brick can read
camera-webcam-refused-format = the webcam would not send { $format }
camera-webcam-short-answer = the webcam sent a short answer
camera-webcam-no-control = the webcam does not have this control
camera-webcam-no-restart = the webcam's picture did not come back after the change
camera-simulated-name = Simulated camera
camera-simulated-neon-city-name = Simulated camera (neon city)
camera-simulated-moon-base-name = Simulated camera (moon base)
camera-simulated-missing = No simulated camera called { $id }.
camera-simulated-unsupported = The simulated camera does not support { $setting } { $value }.
camera-simulated-wrong-size = The simulated image has the wrong size.

## Canon DSLRs (C3)

canon-not-installed = This build of Brick has no Canon DSLR support.
canon-stopped = The Canon SDK stopped: { $reason }.
canon-timeout = The camera did not answer in time.
canon-busy = The camera is busy.
canon-in-use = The camera is in use by another program, such as EOS Utility or Image Capture.
canon-focus-failed = The camera could not focus.
canon-mirror-locked = The camera's mirror is locked up.
canon-cleaning-sensor = The camera is cleaning its sensor.
canon-no-card = The camera needs a memory card to take pictures.
canon-card-problem = The camera's memory card has a problem.
canon-card-locked = The camera's memory card is write protected.
canon-no-lens = No lens is attached to the camera.
canon-lens-manual-focus = The lens is set to manual focus. Set its focus switch to AF so Brick can drive it.
canon-sdk-error = Canon SDK error { $code }.

## Animation tab (AT1-AT18)

anim-no-take = Make a take active on the Direct tab to animate it.
anim-no-camera = Connect a camera on the Cinematography tab to capture frames.
anim-first-hint = First frame
anim-previous-hint = Previous frame
anim-play-hint = Play or stop
anim-next-hint = Next frame
anim-last-frame-hint = Last frame
anim-live = Live
anim-live-hint = Return to live view
anim-loop = Loop
anim-loop-hint = Play over and over
# A toggle that plays only the most recent frames. How many is set in the
# menu beside it and given in its hint.
anim-last = Last
anim-last-hint = { $count ->
    [one] Play only the most recent frame
   *[other] Play only the most recent { $count } frames
}
anim-last-pick = Set how many of the most recent frames to play
anim-last-frames = Frames
anim-last-frames-hint = How many of the most recent frames to play
anim-last-black = End on black
anim-last-black-hint = End playback on a black frame instead of live view, and stay on it when playback finishes
anim-high-res = High resolution
anim-high-res-hint = Play the captured images instead of the live view frames
anim-onion = Onion skin
anim-onion-hint = Show earlier frames over live view
anim-onion-frames-hint = How many earlier frames to show
anim-opacity-hint = How strongly earlier frames show over live view. Double click to reset
anim-difference = Difference
anim-difference-hint = Show only what changed since the previous frame
anim-overlay-pick = Choose the overlay and set up onion skinning
anim-onion-opacity = Opacity
anim-onion-frames = Earlier frames
anim-guides-hint = Show composition guides over the viewer. Saved with the project and shared with the Cinematography tab
# The position readout under the viewer. The timecode is hours, minutes,
# seconds, and frames, each given as two digits.
anim-timecode = { $hours }:{ $minutes }:{ $seconds }:{ $frames }
# Labels on the ruler above the timeline: the live view card, and the start
# of each second at the project frame rate.
anim-ruler-live = LIVE
anim-ruler-seconds = { $seconds }s
anim-capture = Capture
anim-capturing = Capturing…
anim-capture-replace = Replace { $frame }
anim-capture-waiting-rig = Waiting for rig { $seconds } s
anim-rig-moving = MOCO rig moving · { $seconds } s
anim-rig-holding = Capture waits for the rig · { $seconds } s
anim-capture-hint = Capture a frame at the capture point
anim-capture-disabled = Needs a connected camera.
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
anim-frames-seconds-tip = Add s for seconds: 2s is { $count } frames at { $fps } fps.
anim-frames-presets = Common counts
anim-frames-note = { $count ->
    [one] One frame at the capture point, { $seconds } s at { $fps } fps.
   *[other] { $count } frames in a row at the capture point, { $seconds } s at { $fps } fps.
}
anim-frames-range = Type from 1 to { $max } frames, or seconds such as 2s.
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
anim-show-timeline-hint = Show the timeline's frames again
anim-show-xsheet = Show X-sheet
anim-show-xsheet-hint = Plan the shot frame by frame beside the viewer
anim-hide-xsheet = Hide X-sheet
anim-hide-xsheet-hint = Hide the X-sheet to give the viewer more room
xsheet-show = Show X-sheet
xsheet-show-hint = Plan the shot frame by frame beside the details
xsheet-hide = Hide X-sheet
xsheet-hide-hint = Hide the X-sheet to give the timeline more room
notes-show = Show notes
notes-show-hint = Read and write the notes of the active take's scene, shot, and take
notes-hide = Hide notes
notes-hide-hint = Hide the notes to give the tab more room
notes-placeholder-scene = Add scene notes…
notes-placeholder-shot = Add shot notes…
notes-placeholder-take = Add take notes…
error-save-notes-layout = Could not save the notes layout: { $error }
notes-no-take = Make a take active on the Direct tab to see its notes here.
anim-show-drawing = Show drawing panel
anim-show-drawing-hint = Draw lines, curves, and spacing charts over the viewer as references
anim-hide-drawing = Hide drawing panel
anim-hide-drawing-hint = Hide the drawing panel. The drawings stay over the viewer
anim-show-reference = Show reference video
anim-show-reference-hint = Show the shot's reference video at the frame in the viewer
anim-hide-reference = Hide reference video
anim-hide-reference-hint = Hide the reference video
anim-reference-pick = Choose where the reference video is shown
anim-reference-beside = Beside the viewer
anim-reference-beside-hint = Show the reference video in the X-sheet's place
anim-reference-window = In its own window
anim-reference-window-hint = Show the reference video in a window of its own, which can go on another screen
anim-mute = Mute
anim-mute-hint = The shot's audio plays with the frames. Click to mute it
anim-unmute = Unmute
anim-unmute-hint = The shot's audio is muted. Click to hear it with the frames
anim-hide-waveform = Hide waveform
anim-hide-waveform-hint = Take the waveform away from under the frames to give the viewer more room
anim-show-waveform = Show waveform
anim-show-waveform-hint = Show the waveform of the shot's audio under the frames
anim-waveform-resize-hint = Drag to make the waveform taller or shorter. Double click for the default height
anim-undo = Undo
anim-redo = Redo
anim-hold = Hold
anim-hold-hint = Show this frame one frame longer without copying the image
anim-move-left = Move left
anim-move-left-hint = Move this frame and its holds one place earlier
anim-move-right = Move right
anim-move-right-hint = Move this frame and its holds one place later
anim-remove = Remove
anim-replace = Replace
anim-replace-hint = Capture the selected frame again in its place, keeping its holds. Live view shows the set, the lights, and the rig as they are for that frame first
anim-replace-cancel = Cancel
anim-replace-cancel-hint = Stop replacing the frame, and put the capture point back
anim-replacing = Replacing frame { $frame }
anim-remove-hint = Move this frame to the project trash
anim-frame-width = Frame width
anim-frame-width-hint = Make the timeline's frames narrower to fit more in view. Double click for the widest
anim-capture-at-end = Capture at end
anim-capture-at-end-hint = New frames go after the last frame
anim-capturing-before = Capturing before frame { $frame }
anim-hold-frame = Hold frame
anim-capture-after = Capture after this frame
anim-replace-frame = Replace this frame
anim-remove-frame = Remove frame
anim-no-frames = No frames yet. Press Enter to capture the first one.
anim-live-card-hint = Live view. The next capture goes here. Drag it to capture somewhere else.
anim-missing = Missing
anim-frame-card-hint = Frame { $frame }, image { $image }. Drag to move it with its holds, drag the right edge of its last hold to hold it longer or shorter, right click for more.
error-change-frames = Could not change the frames: { $error }
error-undo = Could not undo: { $error }
error-redo = Could not redo: { $error }
error-history-out-of-date = the take was changed in a way the history does not know about.
error-audio-history-out-of-date = the shot's audio was changed in a way the history does not know about.
error-drop-no-take = Make a take active on the Direct tab to add audio to its shot.
error-drop-not-audio = Not added: { $file } is not an audio file or a video.
error-drop-videos = No video was added: a shot has one reference video, so drop one at a time.

## Audio tab (AU1-AU17)

audio-no-take = Make a take active on the Direct tab to add audio to its shot.
audio-empty = This shot has no audio yet. Add audio files to hear with the animation, and a reference video to animate to, or drop them here.
audio-drop = Drop audio files to add them at frame { $frame }, or a video to animate to
audio-add = Add Audio…
audio-undo = Undo
audio-redo = Redo
audio-add-hint = Add audio files to the shot, starting at the playhead
audio-add-title = Add Audio
audio-files = Audio files
audio-set-reference = Set Reference Video…
audio-replace-reference = Replace Reference Video…
audio-reference-hint = Pick a video to animate to. A video it replaces goes to the project trash
audio-reference-title = Reference Video
audio-videos = Videos
audio-importing = { $count ->
    [one] Adding 1 file…
   *[other] Adding { $count } files…
}
audio-play = Play
audio-stop = Stop
audio-play-hint = Play the shot's audio from the playhead, or from the start once it has reached the end
audio-stop-hint = Stop, leaving the playhead where it is
audio-first-hint = Go to the first frame
audio-previous-hint = Step back a frame and hear it
audio-next-hint = Step forward a frame and hear it
audio-last-hint = Go to the last frame of the audio
audio-position = Frame { $frame } of { $frames }
audio-fit = Fit
audio-fit-hint = Zoom to show the whole shot
audio-zoom = Zoom
audio-zoom-hint = How wide each frame is on the timeline. Pinch, or scroll with Ctrl (Cmd on macOS) held, over the timeline to zoom there. Double click to reset
audio-ruler-hint = Click to move the playhead, or drag to scrub and hear each frame
audio-lane-hint = Drag to change the frame it starts on
audio-starts-on = Starts on frame { $frame }
audio-mix = Mix
audio-mix-hint = All the sounds below mixed together, as the shot plays them. Click to move the playhead
audio-take-end = Take: { $count ->
    [one] 1 frame
   *[other] { $count } frames
}
audio-planned-end = Planned: { $count ->
    [one] 1 frame
   *[other] { $count } frames
}
audio-frame = Frame { $frame }
audio-select-hint = Select an audio file or the reference video on the timeline to change it.
audio-length = { $length } ({ $frames ->
    [one] 1 frame
   *[other] { $frames } frames
})
audio-reading = Reading…
audio-placement = Placement
audio-level = Level
audio-overview-hint = Click or drag to move the playhead and hear it
audio-starts = Starts on frame
audio-starts-hint = The frame it starts on. Before frame 1 it is already playing when the shot starts
audio-ends = Ends on frame
audio-ends-hint = The last frame it is heard on. Move where it starts to change it
audio-volume = Volume
audio-volume-hint = How loud it plays, 100% being as recorded. Double click to reset
audio-header-volume-hint = How loud it plays, 100% being as recorded. Drag, or click to type
audio-volume-left-out-hint = Left out, so its volume can't be changed until it is heard again
audio-its-audio = Its audio
audio-its-audio-hint = Whether the video's own audio is part of the shot's audio
audio-heard = In the mix
audio-heard-hint = Whether it is part of the shot's audio, heard on every tab
audio-mute = Mute
audio-mute-hint = Mute: leave it out of the shot's audio, on every tab
audio-unmute-hint = Muted. Click to hear it again
audio-solo = Solo
audio-solo-hint = Solo: hear only the soloed sounds, while on the Audio tab
audio-header-hint = Click to select it. Drag its bottom edge to make every lane taller or shorter, or double click the edge to reset
audio-reference-silent = Its audio cannot be heard: { $error }
audio-reference-no-sound = The video has no sound.
audio-remove = Remove from shot
audio-remove-reference = Remove reference video
audio-remove-hint = Take it off the shot. Its file goes to the project trash
audio-no-track = The file has no audio.
audio-silent = The file's audio is empty.
audio-unsupported = The file's format or codec is not supported.
audio-unreadable = The file cannot be read: { $error }
audio-output-none = There is no audio output to play on.
audio-output-unavailable = The shot's audio cannot be played: { $error }

## Lighting tab (LT1-LT12)

lighting-no-take = Make a take active on the Direct tab to light its shot.
lighting-empty = No lights yet. Add Light adds a DMX fixture or a light in Home Assistant.
lighting-add-light = Add Light…
lighting-add-light-hint = Add a light on the set to the project, for every shot to key
lighting-add-key = Add Key
lighting-add-key-hint = Key the selected light at the playhead as it looks there
lighting-add-key-disabled = Select a light on the timeline first
lighting-add-key-keyed = The light already has a key on this frame
lighting-add-hint = Add the lights on the set, then key how each looks on the shot's frames. Live view above shows the set as they change.
lighting-select-hint = Select a light on the timeline to change it and its keys.
lighting-lights = Lights
lighting-ruler-hint = Click or drag to move the playhead
lighting-lane-hint = Click to select the light and move the playhead here. Double click to add a key here. Drag to select the keys in a box, with Shift or Ctrl held to add them to the selection. Right click for more
lighting-lane-rest = No keys: as the light is without keys
lighting-lane-left = No keys: left as it is
lighting-mute = Mute
lighting-solo = Solo
lighting-lock = Lock
lighting-unmute-hint = Unmute this light in the preview
lighting-unlock-hint = Unlock this light and its keys for editing
lighting-solo-hint = Solo — preview only soloed lights while Lights follow is on
lighting-mute-hint = Mute — turn this light off in the preview, even when soloed
lighting-lock-hint = Lock — protect this light and its keys from edits in this shot
lighting-locked = This light is locked. Click the padlock in its header to unlock it.
lighting-uncontrolled = Add a key or set a default look to preview this light
lighting-preview-off = Off in preview
lighting-header-hint = Click to select the light. Double click to select all its keys
lighting-key-tooltip = Frame { $frame }: { $look } · { $fade }
    Click to select it, with Shift or Ctrl held to add it to the selection. Drag to move the selected keys along their lanes or up and down to change their intensity, with Shift held to do only one. Right click for its fade and more
lighting-drag-tooltip = Frame { $frame } at { $intensity }
lighting-drag-many-tooltip = { $count } keys: { $frames } frames, { $intensity }%
lighting-play-hint = Play the lighting from the playhead, or from the start once it has reached the end
lighting-previous-hint = Step back a frame
lighting-next-hint = Step forward a frame
lighting-previous-key-hint = Go to the selected light's previous key, or any light's without one selected
lighting-next-key-hint = Go to the selected light's next key, or any light's without one selected
lighting-last-hint = Go to the end of the shot
lighting-follow = Lights follow
lighting-follow-on-hint = The lights follow the playhead as it moves and plays, and as keys change. Click to edit without changing the lights
lighting-follow-off-hint = The lights are left as they are while you edit. Click to have them follow the playhead
lighting-no-camera = No camera connected
lighting-camera-starting = Starting live view…
lighting-edit-light = Edit Light…
lighting-edit-light-hint = Change its name, how it is reached, and how it looks without keys
lighting-presets-hide = Hide Stops, Whites, and Gels
lighting-presets-hide-hint = Leave only the sliders in the key's card
lighting-presets-show = Show Stops, Whites, and Gels
lighting-presets-show-hint = Bring the stops, whites, and gels back to the key's card
lighting-remove-light = Remove Light
lighting-remove-light-hint = Take the light off the project, with its keys in every shot
lighting-remove-title = Remove { $name }?
lighting-remove-detail = Its keys in every shot are removed too. This can't be undone.
lighting-dmx-summary = DMX universe { $universe }, addresses { $first }–{ $last }
lighting-dmx-short = DMX { $universe } · { $first }–{ $last }
lighting-ha-summary = Home Assistant { $entity }
lighting-dmx-badge = DMX
lighting-dmx-place = U{ $universe } · { $first }–{ $last }
lighting-ha-badge = HA
lighting-dims = Dims
lighting-on-off = On and off
lighting-color = Color
lighting-white = White
lighting-kelvin-range = { $warm }–{ $cool } K
lighting-look-kelvin = { $intensity } · { $kelvin } K
lighting-look-color = { $intensity } · { $color }
lighting-key-section = Key
lighting-playhead-section = At the playhead
lighting-frame = Frame
lighting-frame-hint = The frame the key is on. It can't be moved onto another of the light's keys
lighting-intensity = Intensity
lighting-intensity-hint = How bright the light is. Double click for full
lighting-intensity-field-hint = Type an intensity, or drag to change it
lighting-stops = Stops
lighting-stops-now = Now
lighting-stops-now-hint = The intensity now
lighting-stops-full = At full
lighting-stops-off = Off
lighting-stops-below-full = { $stops } below full
lighting-stops-below-full-hint = How many stops the light is below full, to the nearest third
lighting-stop-up-hint = Open up { $stops } stop to { $intensity }, doubling the intensity for each stop
lighting-stop-down-hint = Stop down { $stops } stop to { $intensity }, halving the intensity for each stop
lighting-stop-limit-hint = { $stops } would take it past full
lighting-stop-off-hint = A light that is off has nothing to open up
lighting-temperature = Temperature
lighting-temperature-hint = The color temperature of its white, warmer to the left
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
lighting-gel-limit-hint = { $gel } would take it past the light's whites
lighting-gel-hint = { $gel }: shift { $mireds } mired, to { $kelvin } K
lighting-hue = Hue
lighting-hue-hint = The color's hue, around the color wheel
lighting-saturation = Saturation
lighting-saturation-hint = How deep the color is, from white to the pure hue
lighting-hex-hint = The color as #RRGGBB hex
lighting-rgb-hint = Red, green, and blue, from 0 to 255
lighting-color-gel-hint = { $gel }, Lee { $number }, { $hex }
lighting-fade = Fade
lighting-fade-span = Frames { $from }–{ $to }
lighting-fade-each = From each key to the next
lighting-fade-in = In
lighting-fade-in-hint = The fade into this key, from the key before it
lighting-fade-in-none = No key before this one to fade from
lighting-fade-out = Out
lighting-fade-out-hint = The fade out of this key, to the key after it
lighting-fade-out-none = No key after this one to fade to
lighting-fade-smooth = Smooth
lighting-fade-smooth-hint = Ease out of the first key and into the second
lighting-fade-linear = Linear
lighting-fade-linear-hint = Go from the first key to the second at an even pace
lighting-fade-hold = Hold
lighting-fade-hold-hint = Stay as the first key until the second one's frame
lighting-fade-slow-out = Slow out
lighting-fade-slow-out-hint = Leave the first key slowly and speed up into the second
lighting-fade-slow-in = Slow in
lighting-fade-slow-in-hint = Leave the first key quickly and settle slowly into the second
lighting-fade-curve = Custom curve
lighting-fade-curve-hint = Go from the first key to the second along a curve of your own
lighting-fade-graph-hint = Drag the curve up or down to change its progress at that time. Drag either handle for more control. Hold Shift to lock one direction. Double click for Smooth.
curve-editor = Curves
curve-collapse = Minimize
curve-expand = Show curves
curve-select = Select a key or click between two keys on the timeline.
curve-add-keys = Add two keys on the same lane to edit a curve.
curve-mixed = Mixed
curve-mixed-hint = The graph shows the active key’s curve. Editing it applies that curve to every selected key.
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
lighting-fade-reverse-hint = Turn the fade around, so it leaves the first key as it arrived at the second
lighting-fade-menu = Fade
lighting-fade-menu-hint = Set the highlighted fade, or each selected key's fade to the next when several are selected
lighting-fade-menu-disabled = Select a key, or put the playhead between two keys of the selected light
lighting-keys-selected = { $count } keys selected
lighting-keys-section = { $count } keys · { $lights ->
    [one] 1 light
   *[other] { $lights } lights
}
lighting-keys-hint = Changes here go to every selected key: only what you change, as each light can show it.
lighting-remove-keys = Remove Keys
lighting-copy-keys = Copy
lighting-cut-keys = Cut
lighting-paste-keys = Paste Here
lighting-paste-keys-hint = Paste the keys last copied, from the frame clicked. Ctrl+V pastes from the clipboard at the playhead
lighting-add-key-here = Add Key on Frame { $frame }
lighting-select-light-keys = Select All Keys of This Light
lighting-remove-key = Remove Key
lighting-remove-key-hint = Take the key off the light
lighting-preset-custom = Custom
lighting-preset-dimmer = Dimmer
lighting-preset-dimmer-16 = Dimmer, 16 bit
lighting-preset-rgb = RGB
lighting-preset-rgbw = RGBW
lighting-preset-dimmer-rgb = Dimmer and RGB
lighting-preset-dimmer-rgbw = Dimmer and RGBW
lighting-preset-dimmer-temperature = Dimmer and color temperature
lighting-channel-intensity = Intensity
lighting-channel-intensity-fine = Intensity, fine
lighting-channel-red = Red
lighting-channel-green = Green
lighting-channel-blue = Blue
lighting-channel-white = White
lighting-channel-temperature = Color temperature
lighting-channel-fixed = Fixed value
lighting-dialog-add-title = Add Light
lighting-dialog-edit-title = Edit Light
lighting-dialog-add = Add
lighting-dialog-light = Light
lighting-dialog-fixture = Fixture
lighting-dialog-name = Name
lighting-dialog-name-hint = Key light
lighting-dialog-dmx = DMX
lighting-dialog-home-assistant = Home Assistant
lighting-dialog-universe = Universe
lighting-dialog-universe-hint = The universe the fixture is in, numbered from 1
lighting-dialog-address = Address
lighting-dialog-address-hint = The fixture's start address, from 1 to 512, as set on it
lighting-dialog-addresses = Takes { $first }–{ $last }
lighting-dialog-preset = Channels
lighting-dialog-channel = Channel { $address }
lighting-dialog-fixed-hint = The value this channel is always sent, from 0 to 255
lighting-dialog-remove-channel = Remove
lighting-dialog-add-channel = + Add Channel
lighting-dialog-temperature-range = White range
lighting-dialog-dmx-explanation = List the fixture's channels in the order of its DMX mode, from its start address. A channel it needs that never changes, such as a mode or strobe channel, is a fixed value. The white range is the color temperatures its color temperature channel runs from 0 to 255.
lighting-dialog-pick = Lights on the server
lighting-dialog-reading = Reading the server's lights…
lighting-dialog-none-found = The server has no lights.
lighting-dialog-no-server = Set up the Home Assistant server in Settings to pick from its lights.
lighting-dialog-read-failed = The server's lights could not be read.
lighting-dialog-search-hint = Search lights
lighting-dialog-no-match = No light matches the search.
lighting-dialog-type-instead = Not in the list? Type its entity ID
lighting-dialog-pick-instead = Pick from the server's lights
lighting-dialog-entity = Entity ID
lighting-dialog-entity-hint = The light's entity ID in Home Assistant, such as light.key_light
lighting-dialog-refresh = Refresh
lighting-dialog-refresh-hint = Read the server's lights again
lighting-dialog-abilities = Features
lighting-dialog-can-dim = Dim
lighting-dialog-can-color = Color
lighting-dialog-can-white = Color Temp
lighting-dialog-ha-explanation = The light's features are read from the server when it is picked. Change them here if the server has them wrong.
lighting-dialog-without-keys = In a shot without keys
lighting-dialog-rest-set = Set a look
lighting-dialog-rest-leave = Leave as it is
lighting-dialog-rest-set-explanation = The light looks like this in every shot with no keys for it.
lighting-dialog-rest-leave-explanation = The light is sent nothing in a shot with no keys for it, so it stays as it was.
lighting-dialog-error-name = The light needs a name.
lighting-dialog-error-channels = The fixture needs a channel.
lighting-dialog-error-past-end = The fixture's channels run past address 512 to { $last }.
lighting-dialog-error-entity = The entity ID must be a light's, starting with light.
dmx-art-net = Art-Net
dmx-sacn = sACN
dmx-usb-pro = USB Pro
error-save-light = Could not save the light: { $error }
error-remove-light = Could not remove the light: { $error }
error-save-lighting = Could not save the shot's lighting: { $error }
error-lighting-history-out-of-date = the shot's lighting was changed in a way the history does not know about.

## MOCO tab (MC1-MC8)
moco-no-take = Make a take active on the Direct tab to key its shot's camera moves.
moco-empty = Nothing is on the timeline yet. Add Axis to key part of the rig, such as the camera's focus.
moco-add-axis = Add Axis
moco-add-axis-hint = Add a part of the rig to key, with a lane of its own in every shot
moco-axis-focus = Focus
moco-axis-focus-hint = The lens's focus, where the camera sets it digitally, from near to far
moco-axis-added = The rig already has this axis
moco-add-key = Add Key
moco-add-key-hint = Key the selected axis at the playhead where it is there
moco-add-key-disabled = Select an axis on the timeline first
moco-add-key-no-axis = Add an axis first
moco-remove-key = Remove Key
moco-remove-key-hint = Remove the selected key
moco-remove-key-disabled = Select a key on the timeline first
moco-play-hint = Play the timeline from the playhead, showing the preview where one was taken
moco-previous-key-hint = Go to the previous key and select it
moco-next-key-hint = Go to the next key and select it
moco-move-rig = Move Rig Here
moco-move-rig-hint = Send the rig to where the keys put it on the playhead's frame. The rig takes time to get there, and the details say once it has
moco-preview = Preview Move
moco-preview-hint = Send the rig to each frame from the playhead in turn, wait for it to get into position, and keep a frame of live view there; then play the frames kept at the frame rate, as the move will look
moco-preview-stop = Stop Preview
moco-preview-stop-hint = Stop taking the preview, keeping the frames taken so far
moco-rig-disabled = Connect a camera and key an axis first
moco-lane-hint = Click to select the axis and move the playhead here. Double click to add a key here
moco-lane-empty = No keys in this shot: the axis is left where it is. Double click to add one
moco-header-hint = Click to select the axis
moco-key-tooltip = Frame { $frame }: { $value } · { $fade }
moco-drag-tooltip = Frame { $frame } at { $value }
moco-axis-unkeyed = Not keyed
moco-axis-unreachable = Camera can't move it
moco-axis-section = Axis
moco-axis-name = Name
moco-axis-settle = Settle time
moco-axis-settle-hint = How long the axis takes to get into position once it is sent one. A preview and a capture wait this long after the camera takes it
moco-remove-axis = Remove Axis
moco-remove-axis-hint = Take the axis off the rig, with its keys in every shot
moco-remove-axis-title = Remove “{ $name }”?
moco-remove-axis-detail = Its keys are taken out of every shot. This can't be undone.
moco-focus-digital = The camera sets its focus digitally, so it follows the keys.
moco-no-camera = No camera is connected. Keys can still be set, and are followed once a camera that sets its focus digitally is connected.
moco-focus-relative = This camera's lens focus is only driven nearer or farther, as it does not say where the lens is, so it can't follow focus keys yet.
moco-focus-unsupported = This camera does not set its focus digitally, so it can't follow focus keys.
moco-select-axis = Select an axis on the timeline to see its keys.
moco-add-axis-first = Add Axis puts a part of the rig on the timeline to key.
moco-key-section = Key
moco-playhead-section = Frame { $frame }
moco-playhead-hint = Change it to key the axis on this frame.
moco-focus-field-hint = Where the lens is focused, from nearest at 0% to farthest at 100%. Drag or type to change
moco-value-hint = Drag to change. Double click to return to the middle
moco-near = Near
moco-far = Far
moco-monitor-live = Live view
moco-monitor-preview = Preview · frame { $frame }
moco-rig-idle = The rig moves only when asked: Move Rig Here, Preview Move, or capturing on the Animation tab.
moco-rig-moving = Moving the rig to frame { $frame }, about { $seconds } s to go.
moco-rig-in-position = The rig is in position for frame { $frame }.
moco-preview-progress = Previewing frame { $frame }, { $taken } of { $of } taken. { $waiting }
moco-preview-moving = Waiting for the rig, about { $seconds } s.
moco-preview-taking = Taking live view.
error-save-moco = Could not save the shot's camera moves: { $error }
error-save-axis = Could not save the axis: { $error }
error-remove-axis = Could not remove the axis: { $error }
error-moco-rig-not-in-position = Frame { $frame } was not captured: the MOCO rig did not get into position for it.
error-moco-history-out-of-date = the shot's camera moves were changed in a way the history does not know about.
error-replace-frame = Could not put the new frame in the old one's place, so it was added beside it: { $error }
error-dmx-off = DMX lights are not set because no DMX output is picked. Pick one on the Lighting page of Settings.
error-dmx-socket = Could not open a network socket for DMX: { $error }
error-dmx-send = Could not send DMX: { $error }
error-dmx-address = Could not find the DMX address { $address }.
error-dmx-no-port = DMX lights are not set because no serial port is picked for the USB interface. Pick one on the Lighting page of Settings.
error-dmx-open-port = Could not open the DMX interface on { $port }: { $error }
error-dmx-write-port = Could not send DMX to the interface on { $port }: { $error }
error-ha-not-set-up = { $light } and other Home Assistant lights are not set because no Home Assistant server is set up. Set one up on the Lighting page of Settings.
error-ha-settings = Home Assistant lights are not set: { $error }
error-ha-no-server = No Home Assistant server is set up.
error-ha-https = This computer's processor cannot make the secure connection HTTPS needs. Use the Home Assistant server's local address starting with http://, such as http://homeassistant.local:8123.
error-ha-address = { $address } is not a Home Assistant server's address.
error-ha-unreachable = Could not reach Home Assistant at { $address }: { $error }
error-ha-token = Home Assistant refused the access token. Check it in Settings.
error-ha-light = Home Assistant could not set { $entity } (status { $status }).
error-ha-status = Home Assistant answered with status { $status }.
error-ha-answer = Home Assistant's answer could not be read: { $error }

## Reference video (AU4, AU10, AU11)

reference-title = Reference video
reference-window-title = Reference Video
reference-none = This shot has no reference video. Add one on the Audio tab.
reference-reading = Reading the reference video…
reference-not-started = The reference video starts on frame { $frame }.
reference-ended = The reference video has ended.
reference-canceled = Reading the video was stopped.
reference-empty = The video has no pictures.
reference-no-video = The file has no video.
reference-unreadable = The video cannot be read: { $error }
reference-unsupported-format = The video's format is not supported. Use an MP4 or QuickTime (MOV) file.
reference-unsupported-codec = The video's codec ({ $codec }) is not supported. Use H.264 video.

## X-sheet (AT23-AT27, AT40-AT44)

xsheet-title = X-sheet
xsheet-length = Planned
xsheet-length-hint = How long the shot is planned to run. The X-sheet is the shot's, so every take follows it.
# Column titles. Frame numbers the rows; the others are written in, and are
# the titles used where neither the shot nor Settings gives one.
xsheet-frame = Frame
xsheet-action = Action
xsheet-audio = Audio
xsheet-camera = Camera
xsheet-title-hint = Click to rename this column for the shot. Leave it empty for the default title from Settings.
xsheet-own-title-hint = Click to rename this column.
# The title of a column the shot added and has not named.
xsheet-untitled = Untitled
xsheet-add-column = Add column
xsheet-add-column-hint = Add a column for the shot, such as one for each character, or bring back a column removed
xsheet-new-column = New column
xsheet-rename-column = Rename
xsheet-remove-column = Remove column
xsheet-remove-last-column-hint = The X-sheet keeps at least one column
xsheet-remove-title = Remove the { $name } column?
xsheet-remove-detail = { $count ->
    [0] Nothing is written in it. Undo brings it back.
    [one] What is written in it, on 1 row, is removed too. Undo brings it back.
   *[other] What is written in it, on { $count } rows, is removed too. Undo brings it back.
}
xsheet-resize-hint = Drag to make the columns either side wider or narrower. Double-click to give every column its default width.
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
xsheet-copy = Copy
xsheet-cut = Cut
xsheet-paste = Paste
xsheet-paste-hint = Paste what was last copied in the X-sheet here. Ctrl+V pastes from the clipboard.
xsheet-clear = Clear
xsheet-insert-rows = { $count ->
    [one] Insert a row above
   *[other] Insert { $count } rows above
}
xsheet-delete-rows = { $count ->
    [one] Delete row
   *[other] Delete { $count } rows
}
xsheet-lasts-hint = Drag down to show how long this lasts. Double-click to remove the line.
xsheet-lasts = { $count ->
    [one] Lasts 1 more frame
   *[other] Lasts { $count } more frames
}
xsheet-frame-hint = Show frame { $frame }
xsheet-live-hint = Live view. The next capture is frame { $frame }.
error-save-xsheet = Could not save the X-sheet: { $error }

## Drawing panel (AT28-AT36)

drawing-title = Drawing
drawing-shown = Shown
drawing-hidden = Hidden
drawing-hide-all-hint = The drawings show over the viewer. Click to hide them all
drawing-show-all-hint = The drawings are hidden. Click to show them over the viewer
drawing-tool-select = Select
drawing-tool-select-hint = Click a drawing to select it, drag it to move it, drag its handles to reshape it, and drag its ticks along it to space them
drawing-tool-pen = Pen
drawing-tool-pen-hint = Drag on the viewer to draw freehand
drawing-tool-line = Line
drawing-tool-line-hint = Drag on the viewer to draw a straight line. Hold Shift for steps of 15 degrees
drawing-tool-curve = Curve
drawing-tool-curve-hint = Drag on the viewer to draw a curve, then drag its round handles to bend it
drawing-color = Color
drawing-swatch-hint = Use this color
drawing-custom-color-hint = Pick any other color
drawing-width = Width
# A line width in points, with one decimal.
drawing-width-value = { $width } pt
drawing-width-hint = How thick the selected drawing's line is, and new ones'
drawing-list = Drawings
drawing-none = Nothing is drawn yet. Pick a tool and drag on the viewer.
# Drawings are listed by what they are and their number in the shot.
drawing-name-stroke = Drawing { $number }
drawing-name-line = Line { $number }
drawing-name-curve = Curve { $number }
drawing-hide-one-hint = Hide this drawing
drawing-show-one-hint = Show this drawing
drawing-remove-hint = Remove this drawing. It can be undone
drawing-select-hint = Select a drawing to give it ticks or have it follow a point of the picture.
drawing-ticks = Ticks
drawing-ticks-hint = Mark the frames along the line, a tick for each, like an animator's spacing chart
drawing-spaces = Frames
drawing-spaces-hint = How many frames the line takes from end to end, the spaces between its ticks
drawing-numbers = Numbers
drawing-tick-lines = Lines
drawing-tick-lines-hint = Short lines across the path, longer at the keys
drawing-tick-dots = Dots
drawing-tick-dots-hint = Dots on the path, larger and ringed at the keys
drawing-tick-rings = Rings
drawing-tick-rings-hint = A ring at each frame, like the outline of a ball at each place, bolder at the keys
drawing-tick-chart = Chart
drawing-tick-chart-hint = An animator's spacing chart: ticks to one side of the path, the keys circled
drawing-tick-size = Size
drawing-tick-size-hint = How large the ticks are. Double click for their usual size
# How large ticks are as a share of their usual size, with one decimal.
drawing-tick-size-value = { $size }×
drawing-tick-color = Color
drawing-numbers-hint = Number each tick by its frame
drawing-reverse = Reverse direction
drawing-reverse-hint = Run the ticks from the other end of the path, so the first frame and the spacing start there
drawing-spacing = Spacing
drawing-spacing-even = Even
drawing-spacing-even-hint = The same distance between every tick
drawing-spacing-slow-out = Slow out
drawing-spacing-slow-out-hint = Ticks close together leaving the first key, spreading out toward the last
drawing-spacing-slow-in = Slow in
drawing-spacing-slow-in-hint = Ticks spread out leaving the first key, closing up into the last
drawing-spacing-slow-in-out = Slow in and out
drawing-spacing-slow-in-out-hint = Ticks close together at both keys and spread out between them
drawing-spacing-graph-hint = The velocity curve. The line rises from the first key to the last, how far along each frame is, and the shaded area is how fast it moves. Drag the round handles, or the ticks over the viewer, to change the spacing. Double click for even spacing. The ruler at the right shows the ticks as they are spaced.
drawing-frame-tick = Mark frame
drawing-frame-tick-hint = Ring the tick of the frame in the viewer, so the next capture's place shows in live view
drawing-first-frame = First tick is frame
drawing-first-frame-hint = The frame the first tick is for
drawing-first-frame-here = This frame
drawing-first-frame-here-hint = Make the first tick the frame in the viewer
drawing-follow = Follow a point
drawing-follow-none = Pick a point on the object this drawing goes with, and the drawing moves with it from frame to frame and in live view.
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
} The drawing stays where it was last found until it is found again.
drawing-follows-next-capture = Follows a point set in live view. Live view follows it now, and the frames from the next one captured.
drawing-anchor-missing = The frames the point was placed on are no longer in the take. Pick the point again.
drawing-follow-hint = Where the point goes astray, drag its target on the viewer to where it should be. The point is followed from there too.
drawing-show-lost = Show frame { $frame }
drawing-show-lost-hint = Show the next frame the point is lost on, to drag its target to where it should be
drawing-uncorrect = Remove correction
drawing-uncorrect-hint = Follow the point on this frame again, rather than keep it where it was placed by hand
drawing-clear-corrections = Clear corrections
drawing-clear-corrections-hint = Follow the point again on every frame it was placed on by hand, keeping the frame it was picked on
drawing-trail-frame = Frame { $frame }
drawing-trail-frame-lost = Frame { $frame }: the point is lost
drawing-trail-frame-placed = Frame { $frame }: placed by hand
drawing-follows-other-take = Follows a point in take { $take }. Pick a point to follow one in this take too.
drawing-pick = Pick point
drawing-pick-hint = Then click the point on the viewer the drawing is to move with
drawing-pick-needs-picture = Show a captured frame or live view to pick a point on it
drawing-pick-cancel = Picking…
drawing-pick-cancel-hint = Click the point on the viewer, or here to stop picking
drawing-stop-follow = Stop following
drawing-stop-follow-hint = Leave the drawing where it is now, no longer moving with the point
drawing-tag-pick = CLICK THE POINT TO FOLLOW
drawing-tag-pick-good = CLICK TO FOLLOW THIS POINT
drawing-tag-pick-weak = LITTLE DETAIL HERE, SO IT MAY SLIDE · A CORNER OR A MARK FOLLOWS BEST
drawing-tag-pick-plain = NOTHING HERE TO FOLLOW · PICK A SPOT WITH MORE DETAIL
drawing-tag-correct = DRAG TO WHERE THE POINT IS ON THIS FRAME
drawing-tag-correct-live = DRAG TO WHERE THE POINT IS NOW
drawing-tag-locating = FINDING THE POINT…
error-save-drawings = Could not save the drawings: { $error }

## Project errors (P1-P16)

project-io-error = { $path }: { $error }
project-invalid-config = { $path } is not a valid config file: { $error }
project-unsupported-fps = { $fps } fps is not supported, use one of { $supported }
project-exists = { $path } already contains a project
project-already-open = { $path } is already open in Brick.
project-already-exists = already exists
project-no-parent = { $path } has no parent folder.
project-copy-inside = { $path } is inside the project. Save the copy outside it.
project-no-scene = No such scene.
project-no-shot = No such shot.
project-no-light = No such light.
project-no-light-ids = This project has given out every light ID, so no more lights can be added.
project-no-take = No such take.
project-restore-gone = This is no longer in the trash.
project-restore-no-scene = Its scene is gone or was renamed. Put the scene back or rename it first.
project-restore-no-shot = Its shot is gone or was renamed. Put the shot back or rename it first.
project-restore-take-exists = The shot already has a take { $number }.
project-rollback-failed = { $error } Undoing the change also failed: { $cleanup }
project-frame-saving = A capture is being saved to this take. Try the frame edit again when it appears.
project-writer-stopped = The capture could not be written because saving stopped.
project-no-test-shot = No such test shot.
project-image-not-in-take = Image { $image } is not in this take.
project-name-empty = A name cannot be empty.
project-name-too-long = A name can be at most { $max } characters.
project-bad-script-name = “{ $name }” cannot be used as the name of the script file.
project-bad-file-name = “{ $name }” cannot be used as the name of a file in the project.
project-no-audio = No such audio in the shot.
project-axis-exists = The rig already has this axis.
project-no-axis = No such axis on the rig.
project-no-axis-ids = There are no more axis ids to give out.
project-scene-not-complete = A scene can only be done when every one of its shots has a chosen take.

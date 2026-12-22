# UI

- **U1** — The UI design must be that of a professional piece of software. The interface design is flat.

- **U2** — The default theme is black. Color accents in every theme (U8) are the color of a brick, dark red.

- **U3** — The main window has the File, View, Capture, Window, and Help menus (F1, U9, F40, F17, F11) and tab bar at the top and a status bar at the bottom. The status bar shows the active camera and its connection state, the active scene/shot/take, the room left for captures on the project's disk once it runs low (P18), the project frame rate, and the frame count. While a project is open it also shows how much of the film is complete, the share of the film's length (DT15) that is recorded as a whole percent rounded down, and the length of the film shot so far, the recorded length of done scenes (DT14), on every tab.

- **U4** — The minimum supported window size is 1280x720. Layouts must scale correctly on high DPI displays.

- **U5** — Errors are shown inside the program window and never only in a log.

- **U6** — Live view is framed by a brick red border (U2) wherever it is shown, so it is never mistaken for a captured frame or test shot.

- **U7** — The program's icon is Buddy, a smiling brick shaped like a lunchbox, in light gray centered on a brick red (U2) rounded square (see `docs/branding.md`). The program sets it as its window icon, so the taskbar or dock shows it, and the installers use the same icon (B5, B6, B7). On macOS it takes the form macOS gives app icons, on Apple's app icon grid: Buddy as big as the grid allows on a rounded square with Apple's smooth corners, inside a clear margin with a soft shadow, so it sits among the other apps in the Dock and Finder. The app bundle's icon and the window icon the running program sets are the same.

- **U8** — The built-in themes are Black (U2), Dark Gray, Light, High Contrast, and Match System, which uses Black or Light following the operating system's dark mode setting and switches when it changes. Every theme is flat (U1) with brick red accents, and text stays readable on every background and accent of every theme. Live view keeps its brick red border (U6), and labels drawn over camera images look the same in every theme.

- **U9** — The main window has a View menu between the File and Capture menus (F40), placed the same way as the File menu (F1). It is available on every tab and when no project is open. Its Theme submenu lists the themes (U8) with the current one checked, and its UI Scale submenu sets the size of the interface (U10). Picking a theme applies it at once, even while a project is being copied or exported, and it is saved with the application settings (P11), not the project.

- **U10** — The View menu (U9) has a UI Scale submenu listing 80%, 90%, 100%, 110%, 125%, 150%, 175%, and 200%, with the current one checked. The default is 100%. The scale sizes the whole interface on top of the operating system's display scaling (U4). Picking a scale applies it at once, even while a project is being copied or exported, and it is saved with the application settings (P11), not the project. There are no keyboard shortcuts for it. The minimum window size (U4) grows with scales above 100% so layouts keep the same space, as far as the screen allows.

- **U11** — Unless Settings says not to (F34), the main window opens at the size it was last closed at, maximized or full screen if it was, and on the monitor and at the place it was closed at where the operating system lets a program place its window (not on Wayland). A monitor no longer connected opens it on one that is. The size is kept at every UI scale (U10), and is never smaller than the minimum (U4).

- **U12** — Switching tabs eases rather than snaps. The brick red highlight in the tab bar slides from the tab it leaves to the tab switched to, each title lit as the highlight passes under it, and the tab switched to fades in, quick at first and slowing to a stop, settling within 0.15 seconds. A switch made during another slides on from where the highlight is. A project opening fades its tab in with the highlight already on it. A panel taking another's place beside the Animation tab's viewer (AT26, AT28, AU10) fades in the same way as it slides in from the side of its button, and the highlight of the buttons that pick it slides from the button of the panel it replaces. Menus and popups fade in as they open.

- **U13** — A tab with nothing in it yet says so in the middle, under Buddy, with a button that takes the next step. On the Direct tab these are a project with no scenes, which offers to add one or import a script (DT10), a scene with no shots, and a shot with no takes; on the Audio, Lighting, and MOCO tabs, a shot with no audio or reference video (AU2), a project with no lights (LT2), and a rig with no axes (MC2). The tabs that need an active take show it too while there is none (DT4). Buddy is in the two colors of the logo (`docs/branding.md`), hops as the tab is shown and when clicked, with the same surprises, as on the title card (F16), and is left out where there is no room for it. Errors and missing cameras are never shown with Buddy.

- **U14** — Buttons and menu items that do something are named in title case, such as Add Scene and Capture After This Frame, on every tab and in every dialog, as are the menus (U3) and the titles of dialogs that do what they name. Labels, settings, toggles, and states, such as Onion skin and Active take, are in sentence case, and so are hints, questions, and messages.

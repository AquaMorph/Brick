# Branding

Brick's logo is Buddy, a smiling brick shaped like a lunchbox. The lunchbox is a nod to the Lunchbox, one of the first dedicated stop motion devices, which captured and played back frames from a camera. Buddy is drawn flat in one or two colors so it stays clear down to 16 pixels.

The name, Buddy, and the logos, wordmark, and app icon here are trademarks. They are not under the MIT license that covers the code. See [TRADEMARKS.md](../TRADEMARKS.md) for how they can be used.

![Brick's logo in each of its forms, and the color palette](branding/overview.svg)

## Logo

| Form | File | Use |
|---|---|---|
| App icon | [`com.aquamorph.brick.svg`](../crates/brick/linux/com.aquamorph.brick.svg) | Light gray Buddy centered on a brick red rounded square. The program's window icon, the Linux desktop icon, and the Windows installer icon. On macOS it is drawn on Apple's app icon grid instead: Buddy larger, on a rounded square with Apple's smooth corners and a soft shadow, inside a clear margin. |
| Two color | [`logo-two-color.svg`](branding/logo-two-color.svg) | Brick red box with an ink handle, feet, and face, on white or other light backgrounds. The preferred logo outside the app icon. |
| Two color, on dark | [`logo-two-color-on-dark.svg`](branding/logo-two-color-on-dark.svg) | Brick red box with a light gray handle, feet, and face, on black or other dark backgrounds. |
| One color | [`logo-one-color.svg`](branding/logo-one-color.svg) | Ink only, where color is not available, such as print or embossing. |
| One color, on dark | [`logo-one-color-on-dark.svg`](branding/logo-one-color-on-dark.svg) | Light gray only, reversed out of dark backgrounds. |

The logo files are cropped tight to Buddy and have transparent backgrounds. The screen, buttons, and the gaps between the faces of the box are cut out, so they show whatever is behind the logo.

The app icon is drawn twice: as the SVG, and in code by [`brick-icon`](../crates/brick-icon/src/lib.rs) for the window icon, which the build script draws (R14), the Windows `.ico`, and the macOS `.icns`. A test checks that both have the same shapes, so change them together. The code also draws Buddy alone, for the title card of About Brick (F16) and the project picker (P2), and for the card of the New Project dialog (P3).

Project folders get their own icon (P17), drawn by [`brick-folder-icon`](../crates/brick-folder-icon/src/lib.rs): the system's folder recolored brick red, with light gray Buddy on its front, as on the app icon. The front of the folder becomes exactly brick red and every other colored part as much lighter or darker than the front as the system drew it, so it keeps the system's shape and shading; white parts, such as the paper in Finder's folders, stay white. Buddy's screen, buttons, and gaps are cut out, so the red shows through them.

### Usage

- Leave clear space around the logo of at least the height of Buddy's handle.
- Keep Buddy in the palette below. Don't recolor it, add gradients or shadows, or outline it.
- Don't stretch, rotate, or redraw it, or move its face or buttons, except to animate it, as below.
- Below 32 pixels, use the app icon rather than a logo file on a busy background.

### In Motion

Buddy can come to life, as on About Brick (F16). Only then can its box squash, stretch, lean, and turn, its lid open, and its handle, feet, buttons, and face move.

- Start and end every act on the logo exactly as it is drawn here. Never leave Buddy standing in any other pose, or use one as the logo.
- Animate it pose to pose, from the logo's own shapes in the logo's colors. The parts are in [`buddy`](../crates/brick-icon/src/buddy/mod.rs), and the key poses in [`acts.rs`](../crates/brick-icon/src/buddy/acts.rs).
- Leave room around it: about two fifths of its height above, and a sixth to each side.

## Wordmark

The name is written "Brick", with a capital B, in Fredoka Medium. It goes beside or below Buddy as a lockup, or stands on its own where Buddy is already shown nearby.

![The wordmark and the lockups of Buddy and the wordmark](branding/wordmark-overview.svg)

| Form | Light backgrounds | Dark backgrounds |
|---|---|---|
| Horizontal lockup | [two color](branding/lockup-horizontal-two-color.svg), [one color](branding/lockup-horizontal-one-color.svg) | [two color](branding/lockup-horizontal-two-color-on-dark.svg), [one color](branding/lockup-horizontal-one-color-on-dark.svg) |
| Stacked lockup | [two color](branding/lockup-stacked-two-color.svg), [one color](branding/lockup-stacked-one-color.svg) | [two color](branding/lockup-stacked-two-color-on-dark.svg), [one color](branding/lockup-stacked-one-color-on-dark.svg) |
| Wordmark | [brick red](branding/wordmark.svg), [ink](branding/wordmark-one-color.svg) | [light gray](branding/wordmark-on-dark.svg) |

The horizontal lockup is the default, for headers and anywhere wide. The stacked lockup is for square spaces such as a splash screen or a social media avatar. In the horizontal lockup, the wordmark's capitals run from the top of Buddy's lid to the bottom of the box, so the name is exactly as tall as the box, with the handle above and the feet below. The gap between them is about a sixth of Buddy's width. In the stacked lockup, Buddy stands on the name: its feet sit just above the capitals, which are a little over half of Buddy's height, and the middle of the box's front face is over the middle of the name, so Buddy looks centered even though its side makes it wider on the right. Use the files rather than setting the pieces again.

About Brick (F16) and the project picker (P2) show the horizontal lockup on the same title card. It reads Buddy's place and the wordmark's outlines from [`lockup-horizontal-one-color.svg`](branding/lockup-horizontal-one-color.svg), so the program ships no copy of Fredoka, and a change to the lockup files shows there too.

The wordmark is brick red on light backgrounds and light gray on dark ones, never brick red on dark, where it is too faint to read. One color lockups use ink or light gray for both Buddy and the name.

## Typography

| Use | Typeface |
|---|---|
| Wordmark and branding headlines | [Fredoka](https://fonts.google.com/specimen/Fredoka), Medium (500) |
| The program's interface | egui's default fonts, Ubuntu Light and Hack, with Ubuntu Bold for bold text |

Fredoka is a rounded sans serif whose soft ends echo Buddy's rounded corners. It is licensed under the SIL Open Font License, so it can be used and shipped freely. In the logo files the wordmark is set as outlines, so they look the same without Fredoka installed. For other branding, such as a website or a release banner, Fredoka Medium can be used for headlines, with body text in a plain sans serif.

Fredoka is for branding only. The interface keeps its own fonts so it stays calm and readable (U1).

## Color Palette

| Color | Hex | RGB | Use |
|---|---|---|---|
| Brick red | `#962A1E` | 150, 42, 30 | The brand color. The app icon's background, the logo's body, and the accent in every theme (U2). |
| Ink | `#0E0E0E` | 14, 14, 14 | Dark details and backgrounds. The surface color of the Black theme. |
| Light gray | `#DEDEDE` | 222, 222, 222 | Buddy on the app icon, and details on dark backgrounds. The text color of the dark themes. |

The colors come from the program's themes in [`theme.rs`](../crates/brick-ui/src/theme.rs). The themes also use lighter brick reds for hovered and highlighted elements:

| Use | Hex | RGB |
|---|---|---|
| Hover, Black and Dark Gray themes | `#B23828` | 178, 56, 40 |
| Hover, Light theme | `#AA3224` | 170, 50, 36 |
| Accent, High Contrast theme | `#BE3020` | 190, 48, 32 |
| Hover, High Contrast theme | `#FF6E5A` | 255, 110, 90 |

These are for interface states only and are not part of the logo.

Brick red is too faint for text on ink, so the website uses a lighter tint of it, clay, for links, highlighted text, and icons on dark backgrounds:

| Use | Hex | RGB |
|---|---|---|
| Clay, links and highlights on dark backgrounds | `#D9604F` | 217, 96, 79 |
| Clay, hovered links | `#E0705F` | 224, 112, 95 |

Clay has a contrast ratio of about 5.3:1 on ink, so it meets WCAG AA for text. It is not for the logo or for fills, such as buttons, which stay brick red.

Light gray on brick red has a contrast ratio of about 5.9:1, and ink on light gray about 14:1, so both meet WCAG AA for text. Ink on brick red is only about 2.4:1. That is enough for the handle and feet of the two color logo, which sit beside the red rather than on it, but too little for text, so set text on brick red in light gray.

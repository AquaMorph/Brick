# Branding

Brick's logo is Buddy, a smiling brick shaped like a lunchbox. The lunchbox is a nod to the Lunchbox, one of the first dedicated stop motion devices, which captured and played back frames from a camera. Buddy is drawn flat in one or two colors so it stays clear down to 16 pixels.

![Brick's logo in each of its forms, and the color palette](branding/overview.svg)

## Logo

| Form | File | Use |
|---|---|---|
| App icon | [`com.aquamorph.brick.svg`](../crates/brick/linux/com.aquamorph.brick.svg) | Light gray Buddy centered on a brick red rounded square. The program's window icon, the Linux desktop icon, and the Windows installer icon. |
| Two color | [`logo-two-color.svg`](branding/logo-two-color.svg) | Brick red box with an ink handle, feet, and face, on white or other light backgrounds. The preferred logo outside the app icon. |
| Two color, on dark | [`logo-two-color-on-dark.svg`](branding/logo-two-color-on-dark.svg) | Brick red box with a light gray handle, feet, and face, on black or other dark backgrounds. |
| One color | [`logo-one-color.svg`](branding/logo-one-color.svg) | Ink only, where color is not available, such as print or embossing. |
| One color, on dark | [`logo-one-color-on-dark.svg`](branding/logo-one-color-on-dark.svg) | Light gray only, reversed out of dark backgrounds. |

The logo files are cropped tight to Buddy and have transparent backgrounds. The screen, buttons, and the gaps between the faces of the box are cut out, so they show whatever is behind the logo.

The app icon is drawn twice: as the SVG, and in code by [`icon.rs`](../crates/brick/src/icon.rs) for the window icon and the Windows `.ico`. A test checks that both have the same shapes, so change them together.

### Usage

- Leave clear space around the logo of at least the height of Buddy's handle.
- Keep Buddy in the palette below. Don't recolor it, add gradients or shadows, or outline it.
- Don't stretch, rotate, or redraw it, or move its face or buttons.
- Below 32 pixels, use the app icon rather than a logo file on a busy background.

## Color Palette

| Color | Hex | RGB | Use |
|---|---|---|---|
| Brick red | `#962A1E` | 150, 42, 30 | The brand color. The app icon's background, the logo's body, and the accent in every theme (U2). |
| Ink | `#0E0E0E` | 14, 14, 14 | Dark details and backgrounds. The surface color of the Black theme. |
| Light gray | `#DEDEDE` | 222, 222, 222 | Buddy on the app icon, and details on dark backgrounds. The text color of the dark themes. |

The colors come from the program's themes in [`theme.rs`](../crates/brick/src/theme.rs). The themes also use lighter brick reds for hovered and highlighted elements:

| Use | Hex | RGB |
|---|---|---|
| Hover, Black and Dark Gray themes | `#B23828` | 178, 56, 40 |
| Hover, Light theme | `#AA3224` | 170, 50, 36 |
| Accent, High Contrast theme | `#BE3020` | 190, 48, 32 |
| Hover, High Contrast theme | `#FF6E5A` | 255, 110, 90 |

These are for interface states only and are not part of the logo.

Light gray on brick red has a contrast ratio of about 5.9:1, and ink on light gray about 14:1, so both meet WCAG AA for text. Ink on brick red is only about 2.4:1. That is enough for the handle and feet of the two color logo, which sit beside the red rather than on it, but too little for text, so set text on brick red in light gray.

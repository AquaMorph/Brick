# Website

Brick's website (B21) is a [Hugo](https://gohugo.io) site in `website/`. It has a home page, a download page, the documentation, and the blog, Frame by Frame.

## Setting Up

Install Hugo 0.163 or newer, the extended edition, which encodes the WebP images the site is served with, for example with `brew install hugo`, or from [Hugo's releases](https://github.com/gohugoio/hugo/releases). The website's images and font are kept in [Git LFS](https://git-lfs.com), like the program's sound effects, so fetch them:

```sh
git lfs install
git lfs pull
```

A clone without them holds pointer files, and the build stops and says so.

## Previewing

```sh
cd website
hugo server
```

Then open the address it prints. The page reloads as files change. The preview shows drafts too, which `config/development/hugo.toml` turns on; `hugo server --buildDrafts=false` shows the site without them. `hugo` alone builds the site into `website/public/`.

The download page reads the latest release from GitHub's API as the site is built, and links the releases page when there is no release yet or GitHub cannot be reached. Set `HUGO_GITHUB_TOKEN` to a GitHub token if the API's limit for anonymous requests is reached. Hugo keeps the answer for an hour.

## Layout

| Path | What it holds |
|---|---|
| `hugo.toml` | The site's settings, menus, and the folders it mounts: `docs/branding/` for Buddy and the wordmark, and the app icon, so the site never keeps copies of them. |
| `config/development/hugo.toml` | Settings for the preview only, which the published site never reads. |
| `content/_index.md` | The home page's words, in its front matter: the headline, the program's tabs, and the features. |
| `layouts/_partials/app/` | The home page's drawing of the program in HTML: `window.html` draws its window, tab bar, and status bar, and a partial for each tab draws that tab. |
| `content/download/_index.md` | The install instructions. The installers above them come from the latest release. |
| `content/docs/` | The documentation, a page for each area, ordered by `weight`. A folder with an `_index.md`, such as `controllers/`, is a page with pages of its own under it. |
| `layouts/docs/section.json` | The search index, generated from the documentation and its heading links. |
| `data/cameras.json` | Canon model aliases and exceptions from section 1.3 of the EDSDK API Programming Reference. Regenerate with [cargo xtask cameras](edsdk.md#updating-the-website). |
| `data/pads/` | The controllers the documentation draws: where each key is, and what it does and its color on each tab. Change a pad's file with its firmware in `firmware/controllers/`. |
| `content/frame-by-frame/` | Frame by Frame's posts, served under `/frame-by-frame/`. |
| `layouts/` | The templates. Shortcodes are in `layouts/_shortcodes/`. |
| `assets/css/main.css`, `assets/js/main.js` | The styles and the small scripts: Buddy's hop, the home page's tabs, the screenshot viewer, and the footer's frame counter. |
| `assets/js/buddy.js`, `assets/js/buddy-acts.json` | Buddy's acts, drawn on a canvas, and their poses, written by the program ([below](#buddys-acts)). |
| `assets/js/eggs.js` | The scenes around the home page's Buddy on holidays ([below](#holiday-scenes)). |
| `assets/js/flasher.js` | Flashes a pad over WebHID, as `flash.py` in its folder of `firmware/controllers/` does. Change the two together. |
| `assets/firmware/` | The latest release's pad firmware, which the website workflow puts there and git ignores. To try the page with one, put an image at `keychron-v0-ultra/brick-pad.bin` in it. |
| `assets/css/app.css`, `assets/js/app.js` | The home page's drawing of the program: its styles, and the parts that work, from playing frames and sound to the scopes. |
| `assets/film/` | The frames, test shots, and tune of the film the screenshots stage, which the drawing of the program shows. |
| `assets/screenshots/` | The screenshots, drawn by `cargo xtask screenshots`. |
| `assets/icons/` | The program's icons as SVG files, drawn by the same task from the program's own code. |
| `static/fonts/` | Fredoka, the headline typeface, and the program's own faces for its drawing, Ubuntu and Hack, with their licenses. |

## Writing a Post

```sh
cd website
hugo new content frame-by-frame/onion-skins-explained.md
```

The post starts as a draft, which `hugo server` shows and the published site leaves out. Fill in its front matter:

```yaml
title: Onion Skins, Explained
date: 2026-12-10
description: One sentence for the post's card and for search engines.
cover: animation-onion-skin   # a screenshot's name, for the card
topics: [animation]           # listed on the blog, each with a page of its posts
draft: false                  # publishes it
```

Write in American English (B13); the spelling check reads the website too.

## Hiding a Documentation Page

Add `draft: true` to a page's front matter to keep it off the published site:

```yaml
title: MOCO tab
draft: true
```

`hugo server` still shows the page, marked **Draft** in the sidebar and beside its title. The published site has no page, sidebar entry, or search result for it. Remove the line to publish it. The page's source stays public in the repository.

A draft `_index.md` hides only itself. To hide the pages in its folder too, pass the setting on to them:

```yaml
draft: true
cascade:
  draft: true
```

Links to a draft from published pages lead nowhere on the published site, so the website workflow's link check fails until they are removed. The home page's link to a tab's guide goes away by itself.

## Shortcodes

| Shortcode | What it shows |
|---|---|
| `{{< screenshot name="audio" alt="…" caption="…" >}}` | A screenshot from `assets/screenshots/`, by its name, resized for every screen, opening full size when clicked. `alt` describes it for screen readers. |
| `{{< kbd "Ctrl+Shift+Z" >}}` | A keyboard shortcut, each key in its own cap. |
| `{{< note >}}…{{< /note >}}` | A note. `{{< note tip >}}` and `{{< note warning >}}` are a tip and a warning. |
| `{{< copy >}}` a code block `{{< /copy >}}` | A code block with a button that copies it. |
| `{{< pad "keychron-v0-ultra" >}}` | A controller from `data/pads/`, drawn as it is lit on each tab, with keys that say what they do. Once a page. |
| `{{< pad-keys "keychron-v0-ultra" "audio" >}}` | A list of what a controller's keys do on a tab. |
| `{{< pad-colors "keychron-v0-ultra" >}}` | What a controller's colors mean. |
| `{{< pad-flasher >}}` | Flashes the Keychron V0 Ultra 8K from its page (B45). Once a page. |
| `{{< release >}}` | The latest release's version. |

## Screenshots

Every screenshot of the program is drawn by one command, so they can all be drawn again whenever the program changes (B22):

```sh
cargo xtask screenshots
```

It builds the program's `screenshots` example, which stages a short film, The Clockwork Moon, with the simulated camera of development builds (C9) in `/tmp/Films` (in the temporary folder on Windows), capturing its frames as an animator does. It then shows the program on each tab and dialog and draws each one off screen with the graphics card, as the window draws it, into `website/assets/screenshots/`. It takes a minute or two, and needs a graphics card, so it runs on a desktop rather than in CI.

It also draws every one of the program's icons into `website/assets/icons/` as an SVG file, with the same code that draws them in the program (`Icon::paint`), so the website's icons are exactly the program's and change when they do. Use one in a template with `{{ partial "icon.html" "film-light" }}`; it takes the color of the text around it. The website uses no other icons, apart from GitHub's mark for links to the repository; where the program has no icon for something, the website shows none.

The screenshots are PNG files at 2880x1800 pixels, a 1440x900 window at two pixels to the point. Hugo makes the WebP sizes the site serves. Commit the new files, which Git LFS takes.

It also copies the frames the simulated camera captured, its test shots, and the film's tune into `website/assets/film/`, with the tune's peaks in `tune.json`, for the home page.

### The Drawing of the Program

The home page shows the program drawn in HTML rather than in screenshots, at the program's own 1440x900 points, zoomed to fit the page. Its tab bar is the page's tab list, and it works where that is cheap: playing frames and the tune, onion skins, drawings, guides, zoom, scopes read from the test shot itself, and picking scenes, shots, and formats. Each tab's partial in `layouts/_partials/app/` copies the program's screenshot of that tab, with the same film: when a tab changes in the program, change its partial to match. The text is the program's own words, from `crates/brick-i18n/locales/en-US.ftl`.

The typefaces are subsets of egui's Ubuntu Light and Hack and of the program's Ubuntu Bold, as WOFF2 files.

### Buddy's Acts

Buddy does the same surprises as in the program (F16). Their poses, drawing by drawing, and which ones Buddy does when left standing or clicked are in `assets/js/buddy-acts.json`, which the program writes. A test fails when they differ from the program's, so after changing an act, write them again:

```sh
BRICK_WRITE_ACTS=1 cargo test -p brick the_website_has_the_same_acts
```

`assets/js/buddy.js` draws the poses as `crates/brick-icon/src/buddy/draw.rs` does. When a shape, a prop, or what the screen shows changes there, change it here to match.

### Holiday Scenes

On some days a scene takes the place of the home page's hop trail and Buddy plays along. It runs the full width of the program's window, but stays sparse and faint away from Buddy, to keep the eye on it. `assets/js/eggs.js` draws the scenes on a canvas, and the visitor's own clock picks the day. Add `?egg=` and a scene's name to the home page's address to see it on any day, such as `http://localhost:1313/?egg=halloween`.

| Name | Day | Scene |
|---|---|---|
| `newyear` | January 1 | A film leader counts down on Buddy's screen, then fireworks keep going off over the year. |
| `valentine` | February 14 | The hop trail draws a heart that beats and gives off small ones, and Buddy is smitten. |
| `leapday` | February 29 | An extra frame drops into a filmstrip, whose last frames then jump as they play. |
| `animation` | October 28, International Animation Day | A zoetrope spins until its drawings hop, now and then one hops off along the window, and Buddy hops in time. |
| `halloween` | October 31 | The top of the page goes dark, Buddy's screen is carved like a pumpkin, and bats fly by. |
| `snow` | All of December | A snowman is built and snow settles on Buddy, until a click, or Buddy, shakes it off. |

A scene opens once and then goes on for as long as it is in view, with Buddy doing an act every few seconds. A click on the scene plays the opening again, except in the snow, where it shakes Buddy. Visitors who ask for reduced motion see one drawing of it, which moves for a few seconds when clicked. Only the scenery is new: Buddy keeps to its [branding](branding.md), standing as the logo between acts.

### Adding a Screenshot

The screenshots are taken in `crates/brick/src/app/screenshots.rs`. Each method of `Session` sets the program up the way a user would, mostly with keys (`press`, `press_with`) and clicks on controls by the names screen readers are told (`click`), lets it settle, and draws it with `shoot("name")`, which writes `name.png`. The film itself is staged in `stage` and `dress`. Add a step there, run the task, and use the new name in a `screenshot` shortcode.

## Publishing

The website workflow (`.github/workflows/website.yml`) builds the site and publishes it to GitHub Pages when the website or the branding changes on the default branch, and the release workflow runs it once a release is published, so the download page links the new installers. It can also be run by hand from the Actions tab. To turn it on, choose **GitHub Actions** as the source under the repository's **Settings → Pages**. The workflow sets the site's address from what Pages reports, so a custom domain needs no change to `hugo.toml`.

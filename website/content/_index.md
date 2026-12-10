---
title: Brick
description: An opinionated stop motion program for Canon DSLRs and webcams, on Linux, macOS, and Windows.
headline: Stop motion,
headlineAccent: with opinions.
lede: "**Brick** makes stop motion one way, and makes it fast. Plan, light, shoot, and play back with Canon DSLRs and webcams on Linux, macOS, and Windows."
meta: Free and open source under the MIT license.

tabsFirst: 4 # Animation
tabs:
  - key: direct
    name: Direct
    icon: clapperboard
    screenshot: direct-script
    title: Break the film down.
    text: Import your script and Brick builds the scenes for you, estimates how long each runs, and shows how much of the film you've shot.
    alt: The Direct tab showing a film's scenes, its length bar, and the selected scene's part of the script
  - key: audio
    name: Audio
    icon: speaker
    screenshot: audio
    title: Animate to sound.
    text: Lay dialogue and music on a timeline, scrub it frame by frame for lip sync, and add a reference video to match.
    alt: The Audio tab with a music file's waveform on the shot's timeline
  - key: lighting
    name: Lighting
    icon: film-light
    screenshot: lighting
    title: Key the lights.
    text: Fade, flicker, and set the sun with DMX fixtures and Home Assistant lights that follow every frame you capture.
    alt: The Lighting tab with three lights keyed across the shot
  - key: cinematography
    name: Cinematography
    icon: camera
    screenshot: cinematography
    title: Dial in the camera.
    text: Exposure rulers, scopes, focus, and test shots that remember the settings they were taken with.
    alt: The Cinematography tab with a test shot, a histogram, and the camera's exposure rulers
  - key: animation
    name: Animation
    icon: bouncing-ball
    screenshot: animation-onion-skin
    title: Animate.
    text: Onion skins, a difference view, an X-sheet, spacing charts drawn over the picture, and playback that never drops a frame.
    alt: "The Animation tab: live view of a tabletop set with onion skins, the X-sheet, and the timeline of captured frames"
  - key: export
    name: Export
    icon: export
    screenshot: export
    title: Send it out.
    text: Preview the whole film with its sound, then write the frames as the camera made them or as JPEG or PNG.
    alt: The Export tab previewing the whole film with its filmstrip and the export settings

featuresTitle: Opinionated, so you can focus on the film.
features:
  - icon: camera
    title: Canon DSLRs and webcams
    text: Control a Canon DSLR's exposure, focus, and RAW files over USB, or plug in any webcam. Live view is always framed in red, so you never mistake it for a frame.
  - icon: play
    title: Fast, all the way down
    text: Brick opens in under a tenth of a second and has each capture ready in under another, even for a 50 megapixel RAW file.
  - icon: onion
    title: Onion skins and difference
    text: See the last five frames through the next, or only what moved since the last one.
  - icon: folder
    title: Never loses your work
    text: Everything saves as you go. Removed frames go to the project's trash, and nothing is deleted until you say so.
  - icon: film
    title: Standard frame rates
    text: Shoot at 24 frames a second, or at 8, 12, 15, or 30. Only the rates films are made at, so your editor never has to guess.
  - icon: film-light
    title: Lights that animate
    text: Key DMX fixtures and Home Assistant lights frame by frame, so a fade, a flicker, or a sunset plays out as you capture.
  - icon: x-sheet
    title: A real X-sheet
    text: Plan the action, dialogue, and camera moves frame by frame, right beside the picture.
  - icon: pencil
    title: Free and open source
    text: MIT licensed and written in safe Rust. Your projects are plain folders of images and readable text files.
---

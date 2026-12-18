---
title: Direct tab
description: Break the film into scenes, shots, and takes, import the script, and track how much is shot.
weight: 3
---

The Direct tab is where a film is planned and managed. Its scene list is on the left, the selected scene, shot, or take is in the middle, and its details are on the right.

{{< screenshot name="direct" alt="The Direct tab with the scene list, a shot's two takes, and the active take's details" >}}

## Scenes, shots, and takes

**Add scene** and **Add shot** add to the scene list, and **New take** adds a take to the selected shot. Scenes and shots can be renamed in their details and reordered. Takes are numbered for you.

Drag a shot in the scene list to move it: dropped on a scene, it goes to the end of that scene; dropped on a shot, it goes before or after it, depending on which half you drop it on. A shot can also be moved by picking another scene in its details. A moved shot takes its takes, test shots, notes, and camera settings with it.

Removing a scene, shot, or take asks first, and its images go to the [project's trash](../projects/#saving-the-trash-and-the-cache). Until the trash is emptied, it can be put back from **File → Project Settings**.

### The active take

Exactly one take is active at a time. Select a take and choose **Active take** to work on it: the Audio, Lighting, Cinematography, MOCO, and Animation tabs switch to it, and the camera takes the settings saved for its shot.

### Take cards

Each take shows a thumbnail of its first frame, how many frames it has, and how long it runs at the project's frame rate. Hover over a take to play it in its thumbnail, looping. A long take is sampled so its preview lasts no more than five seconds.

### The chosen take

One take of each shot can be marked as its **chosen take**, the one that goes in the film. Export uses the chosen takes, and the Export tab can change them too.

## Notes

Scenes, shots, and takes each have a notes field. Notes are written in Markdown and styled as you type: headings, **bold**, *italics*, ~~strikethrough~~, `code`, lists, quotes, and links, with the Markdown marks kept but dimmed.

## Importing a script

**Import script…** at the bottom of the scene list builds the scene list from your film's script. Brick reads:

| Format | Files |
|---|---|
| Fountain | `.fountain`, `.spmd`, and plain text `.txt` |
| Final Draft | `.fdx` |
| Fade In and Open Screenplay Format | `.fadein`, `.osf` |
| Highland | `.highland` |
| Celtx | `.celtx` |
| Documents | PDF, Word `.docx`, OpenDocument `.odt`, RTF, and HTML |

Every scene heading, such as `INT. KITCHEN - NIGHT`, becomes a scene named after it, keeping the scene number the script gives it and, where the format has one, its synopsis as the scene's notes. Brick lists the changes for you to confirm before anything is changed.

### Importing a new draft

Importing a script into a project that already has scenes updates the scene list instead of adding it again. Each scene of the new draft is matched to the scene it was imported as before, by its heading and number, its heading, or its location. A matched scene keeps its shots, takes, and notes, and takes its new heading as its name, unless you renamed it. New scenes are added, and the scenes are put in the script's order. Scenes that aren't in the script are never removed.

Brick keeps a copy of the script in the project's `script/` folder. A new draft replaces it, and the old copy goes to the trash.

### Reading the script

Select a scene that came from the script to see its part of the script, laid out like a screenplay page: action, character names, parentheticals, dialogue, and transitions at their usual indents.

{{< screenshot name="direct-script" alt="A scene selected on the Direct tab, showing its part of the script and its estimated length" >}}

## How long the film runs

Each scene from the script has an estimated length, measured in eighths of a page as script breakdowns count it, at a minute a page. The time a page runs and the lines on a page can be changed in [Settings](../settings/).

A scene can be **marked as done** once it has shots and every one of them has a chosen take. A done scene's length is the length of its chosen takes.

The **film length bar** across the top of the tab shows the whole film: a part for each scene, in order and as long as it runs, with the done scenes filled in brick red. Beside it are the film's length, how much of it is recorded, and how many scenes are done. Hover over a part to see its scene, and click it to select the scene. The status bar shows how much of the film is complete on every tab.

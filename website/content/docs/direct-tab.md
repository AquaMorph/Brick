---
title: Direct tab
description: Organize scenes, choose takes, and track the running time of your film.
weight: 3
---

Select a scene, shot, or take on the left. Review it in the center and edit its details on the right.

{{< screenshot name="direct" alt="The Direct tab with the scene list, a shot's two takes, and the active take's details" >}}

## Scenes, shots, and takes

Choose **Add Scene**, then **Add Shot**. Select a shot and choose **New Take** for each attempt. Brick numbers takes automatically. You can rename scenes and shots in their details and reorder them in the list.

Drag a shot onto a scene to append it, or onto the top or bottom half of another shot to place it before or after that shot. You can also select a destination scene in the shot’s details. Takes, tests, notes, and camera settings move with it.

Confirm removal to move a scene, shot, or take to the [project trash](../projects/#saving-the-trash-and-the-cache). Restore it in **File → Project Settings** before emptying the trash.

### The active take

Select **Active take** to continue shooting. Brick loads the shot’s camera settings and switches Audio, Lighting, Cinematography, MOCO, and Animation to that shot and take. Only one take can be active across the project.

### Take cards

Each card shows the first frame, frame count, and duration. Hover for a looping preview. Brick samples longer takes to keep previews to five seconds or less.

### The chosen take

Use **Mark as Chosen Take** to select one take per shot for [Export](../export-tab/). You can keep filming another take without changing the cut. Changing the chosen take in Export updates it here too.

## Notes

Write separate notes for each scene, shot, and take. Brick formats Markdown as you type and dims the markup. Use headings, **bold**, *italics*, ~~strikethrough~~, `code`, lists, quotes, and links. Press {{< kbd "N" >}} in Audio, Lighting, Cinematography, MOCO, or Animation to edit the active notes.

## Importing a script

Choose **Import Script…** below the scene list. Review the proposed changes before confirming.

| Format | Files |
|---|---|
| Fountain | `.fountain`, `.spmd`, and plain text `.txt` |
| Final Draft | `.fdx` |
| Fade In and Open Screenplay Format | `.fadein`, `.osf` |
| Highland | `.highland` |
| Celtx | `.celtx` |
| Documents | PDF, Word `.docx`, OpenDocument `.odt`, RTF, and HTML |

Each heading, such as `INT. KITCHEN - NIGHT`, becomes a scene. Brick preserves scene numbers and uses any synopsis as the scene notes.

### Importing a new draft

Import the revised script the same way. Brick matches scenes by heading and number, then by heading or location.

- Matched scenes keep their shots, takes, notes, and any custom names. Other names follow the revised headings.
- New scenes join the list in script order. Scenes omitted from the draft stay in the project.

Brick keeps a copy of the script in the project's `script/` folder. A new draft replaces it, and the old copy goes to the trash.

### Reading the script

Select an imported scene to read its screenplay with the original script elements laid out for action, characters, parentheticals, dialogue, and transitions.

{{< screenshot name="direct-script" alt="A scene selected on the Direct tab, showing its part of the script and its estimated length" >}}

## How long the film runs

Brick estimates each imported scene’s duration in eighths of a page, at one minute per page. Adjust seconds and lines per page in [Settings](../settings/#general).

Once a scene has at least one shot and every shot has a chosen take, mark the scene **done**. Its chosen takes now determine its running time.

The **film length bar** shows scenes in order, sized by duration. Completed scenes appear in brick red. Hover to identify a scene or click to select it. The totals show running time, recorded time, and completed scenes. Check the status bar on any tab for overall progress.

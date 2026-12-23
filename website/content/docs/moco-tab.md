---
title: MOCO tab
description: Key the axes of a motion control rig frame by frame, starting with the camera's focus, and preview moves at the pace the rig can keep.
weight: 7
---

The MOCO tab is for motion control: keying how the rig moves and sets the camera from frame to frame of a shot. For now the rig's one kind of axis is the lens's **focus**, for focus pulls and racks animated a frame at a time. Robots that move the camera will be added as axes here too.

The timeline is empty until you add an axis. The axes belong to the project, the same in every shot. How each one is keyed belongs to the shot, shared by its takes, and moves with the shot.

{{< screenshot name="moco" alt="The Focus lane with a move from 80% to 55% selected and a fitted graph of the move between frames 10 and 16" >}}

## Adding axes

**Add Axis** adds a part of the rig, with a lane of its own on the timeline. **Focus** keys the lens's focus where the camera sets it digitally: a webcam's focus, as a share of its range from 0% to 100%, as the Cinematography tab shows it. A Canon DSLR's lens can only be driven nearer or farther, because the camera doesn't say where the lens is, so it can't follow focus keys yet.

Select an axis to see its details. The pencil beside its name shows its settings: its name and its **settle time**, how long it takes to get into position once it's sent one. The bin beside it, **Remove Axis**, takes it off the rig, with its keys in every shot.

## Keys

- **Add Key**, or {{< kbd "K" >}}, keys the selected axis at the playhead where it is there. A double click on a lane adds a key there.
- Click a key to select it. Drag it along the lane to another frame, or up and down to another position. Hold {{< kbd "Shift" >}} to drag only one way.
- The details at the right hold the selected key's frame and position.
- With no key selected, the details hold where the axis is at the playhead. Changing it keys the axis on that frame.
- The small pointer over the position slider is where the rig is now, so you can see how far it is from the key.

### Shaping a move

Click between two keys, or select a key and pick **In** or **Out** on the **Curves** bar below the lanes. Pull the line up or down on the timeline or drag the round handles to adjust how the move starts and finishes. The key positions stay fixed.

**Curves** fits the move to a larger graph below the lanes. Choose **Focus** to see the lens position or **Progress** to see how far the move has gone. Drag the frame numbers beneath the graph to scrub without moving the rig. Choose **Minimize** for more space on the timeline. Click **Show Curves** on the bar above the playback controls to restore the graph. The [curve controls](../lighting-tab/#editing-a-curve) work the same way as in Lighting.

## Moving the rig and previewing a move

A rig takes time to get into position, so moving the playhead never moves it. A small monitor of live view sits at the top of the details, with where the rig is under it.

- **Move Rig Here** sends the rig to where the keys put it on the playhead's frame. The details say while it's moving and once it's in position.
- **Preview Move** sends the rig to each frame in turn from the playhead, waits for it to get into position, and keeps a frame of live view there. Once every frame is taken, they play at the project frame rate, as the move will look once animated, and the monitor shows the preview frame at the playhead. **Stop Preview** stops early, keeping the frames taken.

## When you animate

On the [Animation tab](../animation-tab/), the rig is sent to the next frame's position after each capture, so live view shows the next frame as it will be captured. While it moves, a badge in the corner of live view says how long it has left, and a capture waits until the rig is in position.

To capture a single frame again, use **Replace** on the Animation tab: the rig goes back to that frame's position first, and the new capture takes the old frame's place.

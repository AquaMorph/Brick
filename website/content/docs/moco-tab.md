---
title: MOCO tab
description: Plan and preview moves with motion control (MOCO).
weight: 7
---

Brick moves two kinds of axis: **Focus**, the camera’s lens, and **Motor**, a stepper motor of a do-it-yourself rig, such as a slider or a pan head, on a controller running the [Brick MOCO firmware](https://github.com/AquaMorph/Brick/tree/main/firmware/brick-moco). Focus works with Canon DSLRs, by [counting the lens’s steps](#focus-on-a-canon-dslr), and with webcams that have digital focus control.

For a focus pull, set one key with the foreground sharp and a second with the background sharp. The curve between them determines how quickly focus shifts.

## Make a first move

1. Choose **Add Focus** or **Add Motor**. You can plan a focus pull with the camera disconnected.
2. Choose **Set First Key** and adjust the starting position in the panel on the right. Changing the position on an empty frame also adds a key.
3. The bar above the lanes suggests a second key one second later. Accept that frame or choose another with the frame field or ruler. Click **Add Key at Frame** and adjust the new key’s position. It starts at the same position as the first key.
4. Click either frame and position in the bar to edit that end of the move. The rig moves into position as you adjust it, so watch live view. Use **Curves** below the lanes to change how the axis travels between the two positions.

{{< screenshot name="moco" alt="The Focus lane with a move from 80% to 55% selected and a fitted graph of the move between frames 10 and 16" >}}

## Adding axes

Choose **Add Axis → Focus** to create a timeline lane for the lens. On a webcam, focus positions run from 0% to 100% of its focus range, matching [Cinematography](../cinematography-tab/#camera-settings). The axis is available throughout the project. Keys belong to the shot and apply to all its takes.

For a motor, choose **Add Axis → Motor → Open Controllers** to find and name a controller. If only one named controller is connected, its motors appear directly in the menu. With several controllers, choose the controller first. Then [pose the rig](#posing-the-rig) to set its keys.

Select the axis and click the pencil to rename it or change **settle time**. Allow enough time for the lens to reach each position. **Remove Axis** deletes the axis and its keys across every shot.

### Focus on a Canon DSLR

A Canon DSLR doesn’t report where its lens is, so Brick counts steps from the far end of the focus range. 100% is the far end, and each percent below it is one step nearer. Leave the lens switch on AF.

- **The first move takes a while.** The lens goes to its far end once after the camera connects. From then on each percent takes about a third of a second, nearer or farther.
- **Start the count over after touching the lens.** Brick can’t tell when you zoom, change lenses, or turn the focus ring. Click any **Lens focus** button on the [Cinematography tab](../cinematography-tab/#lens-focus), then **Move Rig Here**. Do the same if focus looks slightly off after a lot of moving back and forth.
- **Check the nearest positions.** Lenses differ in how far they travel, so the lowest percentages may all look the same, or may not reach the closest focus.

## Posing the rig

Set up a move by eye: move the motors while watching live view, then key where they are.

Every lane has its own controls beside the axis’s name, so you can move any axis without selecting it first. Drag an axis’s name up or down to reorder the lanes. Drag the bottom edge of any lane’s controls to make all the lanes taller or shorter. Short lanes fit more axes but hide the step buttons. Double-click the edge to go back to the usual height.

1. Click a small or large step on either side of the motor’s position to move that far, or hold it to keep the motor moving until you let go. Longer steps run faster. Right-click a step to pick other distances for that motor, and click **Save to Board** there to keep them on its controller. For any other distance, type it beside **Step buttons** in the motor’s settings under **Controllers**.
2. To go straight to a position, click the current position, type a new one, and press {{< kbd "Enter" >}}. {{< kbd "Escape" >}} cancels. The band under the position shows where the motor is between its soft limits, with ticks at Home and zero.
3. Repeat for the other motors, then press {{< kbd "Shift+K" >}} or click the diamond beside **All motors** to set a key for every motor at the playhead. The diamond on a lane keys just that axis. It turns red when the axis isn’t where its keys put it.
4. Move the playhead to where the move ends, pose the rig again, and key it. **Record Current Move**, at the bottom right, shows you the result.

The house sends a motor to its Home and the **0** sends it to zero. Right-click either one to set it where the motor is now. The buttons beside **All motors**, above the lanes, do the same for every motor at once.

To see where a motor’s Home is, open **Controllers** and select the motor. **Home** is under **Calibration**, measured from zero. Click **Set Here** to make Home where the motor is now, or type a position and click **Set**. Nothing moves either way, so check a typed Home by sending the motor there with nothing in the way. If Home can’t be typed, [update the controller’s firmware](https://github.com/AquaMorph/Brick/tree/main/firmware/brick-moco).

Focus has steps and a diamond too. If the camera’s focus positions are farther apart than the step, it moves to the next one.

Keys are measured from zero. If you set a new zero by mistake, click **Undo Zero** in the details panel and your keys go back to meaning the places they did.

Motors stop at the soft limits set in **Controllers**. Set each motor’s unit and steps per unit there to work in millimeters, centimeters, inches, degrees, revolutions, or a unit of your own. Changing between units of length, or between degrees and revolutions, converts the steps per unit for you. The steps offered follow the unit and how far the motor can travel.

### Correcting a motor’s position

If a motor was turned by hand or skipped steps, tell Brick where it really is. Nothing moves when you do.

1. Open **Controllers** and select the motor.
2. Under **Calibration**, type or drag its **Position**.
3. Click **Set**.

Keys, soft limits, and zero are then measured from the corrected position. To go back, click **Undo Position** in the details panel.

### Setting where a motor begins and ends

Set the ends of a motor’s travel so it can’t run past them. Set zero first, since the ends are measured from it.

1. Open **Controllers**, select the motor, and click **Calibrate** beside **Begin and end**.
2. Move the motor to one end of its travel and click **Set Begin**. Move it to the other and click **Set End**.
3. Click **Save Ends**. The motor stops at both from now on, and its lane on the timeline runs between them.

If the motor already has limits and you need to go past them, click **Lift Limits**. Move slowly: nothing stops the motor at the end of the rig until you save. **Cancel** puts the old limits back.

## Keys

- Select the axis and press {{< kbd "K" >}} or click **Add Key** to keep its timeline position at the playhead. For the first key, Brick uses the rig’s position if available. Double-click the lane to add a key elsewhere.
- Step forward with the right arrow even past the last key. The details panel follows the playhead.
- Drag a key horizontally to change its frame or vertically to change its position. Hold {{< kbd "Shift" >}} to constrain the drag to one direction. {{< kbd "Alt+Left" >}} and {{< kbd "Alt+Right" >}} move the selected key a frame.
- Select a key to edit its frame and position in the details panel. With no key selected, changing the position creates a key at the playhead.
- Compare the pointer above the slider (current rig position) with the target value.

### Changing several keys at once

Select keys across any axes, then edit them as one move:

- Drag across empty parts of the lanes to draw a box around keys. Hold {{< kbd "Shift" >}} and click a key to add it or take it out. Double-click an axis’s name for all its keys, or press {{< kbd "Ctrl+A" >}} for every key in the shot.
- Drag any selected key sideways to move them all in time, or up and down to change their positions. A drag only goes one way, so retiming a move never changes where it points.
- In the details panel, change the first of the two **Frames** to move the selection, or the last to stretch or squeeze it.
- **Reverse Move** plays the selected keys backward over the same frames.
- {{< kbd "Ctrl+C" >}}, {{< kbd "Ctrl+X" >}}, and {{< kbd "Ctrl+V" >}} copy, cut, and paste keys at the playhead, including into another shot or project. Keys go to the axes with the same names. Keys copied from a single axis go to the axis you’ve selected, if it’s the same kind.

If **Rig follows** is on, the rig moves when a change puts it somewhere else at the playhead. Check that nothing is in the way before you paste or reverse a move.

To add or cut a pause, right-click a lane at the frame where it starts, type a number beside **Frames**, and click **Insert** or **Remove**. Later keys on every axis shift together. Lights, sounds, and frames you’ve already captured stay where they are.

### Fine adjustments

Use the slider for large changes. For smaller changes, drag the number slowly or click it to type an exact position. The **−** and **+** buttons beside the number change focus by one percentage point or a motor position by one step, even when the field shows degrees or millimeters.

You can also hold {{< kbd "Up" >}} to increase the position or {{< kbd "Down" >}} to decrease it. Holding a key counts as one change to undo. Adjusting a frame between keys creates a key there.

### Shaping a move

Click between two keys, or select a key and pick **In** or **Out** on the **Curves** bar below the lanes. Pull the line up or down on the timeline or drag the round handles to adjust how the move starts and finishes. The key positions stay fixed.

**Curves** fits the move to a larger graph below the lanes. Choose **Focus** to see the lens position or **Progress** to see how far the move has gone. Drag the frame numbers beneath the graph to scrub without moving the rig. Click the down arrow at the right of the bar for more space on the timeline. Click the up arrow on the bar above the playback controls to restore the graph. The [curve controls](../lighting-tab/#editing-a-curve) work the same way as in Lighting.

## Watching the rig as you edit

While **Rig follows** is on, at the right of the playback controls, the rig moves into position for the frame at the playhead as you change a key, its curve, or undo a change. Live view shows the result while you’re still dragging. Scrubbing and playback never move the rig.

Click **Rig follows** to turn it off and edit without moving anything. Brick remembers your choice.

- Click the live view picture or **Enlarge** to see it larger, and click again to shrink it. Drag the left edge of the panel for any other size.
- Moving an axis with the buttons beside its name also updates its key, if there’s one at the playhead. Going to Home or zero doesn’t. Turn **Rig follows** off to move an axis without changing the key.
- On a frame without a key, an axis you moved by hand stays put while you change the others’ keys, until you key it. The line under live view names any axis that isn’t where its keys put it.
- **Stop Rig**, on the same line, stops the motors.

## Moving the rig and previewing a move

Moving the playhead leaves the rig in place, so send it there when you want to look. When the rig isn’t where the keys put it at the playhead, the bar above the lanes says which frame it’s at, with a red **Move Rig Here** button beside it. The line under live view names the axes that are off.

- **Move Rig Here** in that bar, or {{< kbd "R" >}}, sends every axis to its position at the playhead. Wait for the panel to confirm it has settled.
- **Record**, at the bottom of the panel on the right, previews the move. Brick moves the rig to each frame, waits for it to settle, and saves a live view picture. It then plays the move at the project frame rate. Scrub to inspect individual frames. This moves all keyed axes together and requires live view.
- The arrow beside **Record** picks which frames it records. Picking one doesn’t move the rig.
  - **Current move**: from one key to the next around the playhead, including both ends.
  - **Out-of-date frames**: only those that are missing or that the move changed since. The rest are kept.
  - **Whole move**: every frame of the shot from scratch.
  - **Custom range**: the first and last frames you type.
- To check the timing of a long move sooner, set **Draft**, above **Record**, to **2nd**, **3rd**, or **4th**, and record. Brick then takes only every 2nd, 3rd, or 4th frame. The draft plays at full speed, holding each frame until the next one recorded. After you change a key, record **Out-of-date frames** to draft only what changed. To fill in the skipped frames, set **Draft** to **Off** and record **Out-of-date frames**. The bar under the ruler shows the frames a draft skipped as a short gray band.
- The bar under the ruler shows which frames have an up-to-date preview: a tall gray band where they do, and a thin red line where the move changed since or nothing was recorded yet. Undoing a change brings its previews back. Where the rig stays still for several frames, recording one of them covers them all.
- The line above **Record** says how many frames it takes and about how long that is, from the motors’ speeds and the axes’ settle times. While it records, the line shows the time left. Hover over a choice in the menu to see its time before you pick it.
- If the keys put a motor past its soft limits, those frames are marked before you run the move: a red band on the motor’s lane, starting at the limit, and a tall red band on the bar under the ruler. Brick won’t record frames that include them, and hovering over **Record** says which motor and which frames. Move the keys or change the motor’s limits, or record other frames with **Custom range**.
- You can switch to another program or workspace while a preview records. The rig keeps moving, and Brick’s **E-Stop** is out of sight until you come back to its window.
- Keys stay locked while a preview records. Every keyed motor must be connected.
- **Stop Preview** fills up as frames are recorded. Click it to end the run and keep the previews collected so far.

## Emergency stop

While a controller is connected, **E-Stop** sits in the bottom right corner on every tab. It turns solid red while the rig moves, and a band along its bottom edge empties as the move ends. Click it, or press {{< kbd "F12" >}} or {{< kbd "Ctrl+." >}}, to stop every motor on every rig at once. It works even with a dialog open.

Nothing moves again until you click **Resume Rig**. Motors stopped at speed can skip steps and lose their place, so check the rig against a known position first, and [correct its position](#correcting-a-motors-position) if it’s off.

The motors stay powered to hold their load. E-Stop relies on the computer and the USB cable, so also keep a switch within reach that cuts the motors’ power.

## Closing Brick

A controller that restarts assumes its motors are at Home. If any motor with a Home is somewhere else when you close Brick, it asks what to do:

- **Return Home and Close** moves every motor to Home together, then closes Brick. Make sure nothing is in the way.
- **Close Anyway** closes Brick and leaves the motors where they are.
- **Cancel** keeps Brick open, and stops the motors if they’re on their way.

## When you animate

In [Animation](../animation-tab/), the rig moves to the next position after each capture. The badge shows the estimated wait. If the rig can’t reach the target, Brick blocks capture and stops any series in progress.

Use [Replace](../animation-tab/#replacing-a-frame) to return the rig to an earlier frame’s position and reshoot that frame.

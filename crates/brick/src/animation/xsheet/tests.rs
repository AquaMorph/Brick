use brick_project::FrameRate;

use super::*;

const ACTION: ColumnId = ColumnId::Builtin(Column::Action);
const AUDIO: ColumnId = ColumnId::Builtin(Column::Audio);
const CAMERA: ColumnId = ColumnId::Builtin(Column::Camera);

/// Runs the X-sheet for one UI frame with `events`.
fn frame(
    ctx: &egui::Context,
    tab: &mut AnimationTab,
    project: &mut Project,
    take: TakeId,
    events: Vec<egui::Event>,
) {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(400.0, 600.0),
        )),
        events,
        ..Default::default()
    };
    let mut errors = Vec::new();
    let mut output = ctx.run_ui(input, |ui| {
        tab.xsheet(ui, project, take, Shown::Live(0), &mut errors);
    });
    output.textures_delta.clear();
    assert!(errors.is_empty(), "{errors:?}");
}

fn key(key: Key, modifiers: Modifiers) -> Vec<egui::Event> {
    vec![egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }]
}

/// A project with one shot and one take of it.
fn shot() -> (tempfile::TempDir, Project, ShotId, TakeId) {
    let dir = tempfile::tempdir().unwrap();
    let mut project =
        Project::create(&dir.path().join("Film"), "Film", FrameRate::default()).unwrap();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let take = project.add_take(shot).unwrap();
    (dir, project, shot, take)
}

fn sheet(project: &Project, shot: ShotId) -> XSheet {
    project.shot(shot).unwrap().xsheet().clone()
}

fn editing_at(index: usize, column: ColumnId) -> Editing {
    Editing {
        index,
        column,
        text: String::new(),
        original: String::new(),
        focus: true,
    }
}

#[test]
fn cells_save_as_typed_and_keys_move_between_them() {
    let (_dir, mut project, shot, take) = shot();
    let ctx = egui::Context::default();
    let mut tab = AnimationTab::default();
    let cell =
        |project: &Project, index, column| sheet(project, shot).cell(index, column).to_owned();
    let editing = |tab: &AnimationTab| {
        tab.xsheet_view
            .editing
            .as_ref()
            .map(|e| (e.index, e.column))
    };

    tab.xsheet_view.editing = Some(editing_at(0, ACTION));
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    assert!(ctx.text_edit_focused());
    let text = vec![egui::Event::Text("lift".into())];
    frame(&ctx, &mut tab, &mut project, take, text);
    // Saved as it is typed.
    assert_eq!(cell(&project, 0, ACTION), "lift");

    // Enter edits the cell below.
    frame(
        &ctx,
        &mut tab,
        &mut project,
        take,
        key(Key::Enter, Modifiers::NONE),
    );
    assert_eq!(editing(&tab), Some((1, ACTION)));
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    assert!(ctx.text_edit_focused());

    // Tab edits the cell beside it, and Shift+Tab goes back.
    frame(
        &ctx,
        &mut tab,
        &mut project,
        take,
        key(Key::Tab, Modifiers::NONE),
    );
    assert_eq!(editing(&tab), Some((1, AUDIO)));
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    let text = vec![egui::Event::Text("OO".into())];
    frame(&ctx, &mut tab, &mut project, take, text);
    frame(
        &ctx,
        &mut tab,
        &mut project,
        take,
        key(Key::Tab, Modifiers::SHIFT),
    );
    assert_eq!(editing(&tab), Some((1, ACTION)));
    assert_eq!(cell(&project, 1, AUDIO), "OO");
    frame(&ctx, &mut tab, &mut project, take, Vec::new());

    // Escape puts back what the cell held and stops editing.
    let text = vec![egui::Event::Text("oops".into())];
    frame(&ctx, &mut tab, &mut project, take, text);
    assert_eq!(cell(&project, 1, ACTION), "oops");
    frame(
        &ctx,
        &mut tab,
        &mut project,
        take,
        key(Key::Escape, Modifiers::NONE),
    );
    assert_eq!(cell(&project, 1, ACTION), "");
    assert_eq!(editing(&tab), None);
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    assert!(!ctx.text_edit_focused());
    assert_eq!(cell(&project, 0, ACTION), "lift");

    // Each cell written is one change to undo, and the one put back
    // by Escape is none (AT44).
    assert_eq!(tab.history.undo.len(), 2);
    let mut errors = Vec::new();
    tab.undo(&mut project, take, &mut errors);
    assert_eq!(cell(&project, 1, AUDIO), "");
    assert_eq!(cell(&project, 0, ACTION), "lift");
    tab.undo(&mut project, take, &mut errors);
    assert_eq!(cell(&project, 0, ACTION), "");
    tab.redo(&mut project, take, &mut errors);
    assert_eq!(cell(&project, 0, ACTION), "lift");
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn titles_are_the_shots_then_settings_then_the_programs() {
    let mut sheet = XSheet::default();
    let mut defaults = Titles::default();
    assert_eq!(shown_title(AUDIO, &sheet, &defaults), "Audio");
    defaults.set(Column::Audio, "Sound");
    assert_eq!(shown_title(AUDIO, &sheet, &defaults), "Sound");
    sheet.set_title(Column::Audio, "Lip sync");
    assert_eq!(shown_title(AUDIO, &sheet, &defaults), "Lip sync");
    assert_eq!(shown_title(ACTION, &sheet, &defaults), "Action");
    // A column of the shot's own, untitled until it is named.
    let own = sheet.add_column();
    assert_eq!(shown_title(own, &sheet, &defaults), "Untitled");
    sheet.set_title(own, "Eyes");
    assert_eq!(shown_title(own, &sheet, &defaults), "Eyes");
}

#[test]
fn titles_save_as_typed_and_escape_puts_them_back() {
    let (_dir, mut project, shot, take) = shot();
    let ctx = egui::Context::default();
    let mut tab = AnimationTab::default();
    let title = |project: &Project, column| sheet(project, shot).title(column).to_owned();
    let editing = |tab: &AnimationTab| tab.xsheet_view.title.as_ref().map(|e| e.column);

    tab.xsheet_view.title = Some(title_editing(&XSheet::default(), AUDIO));
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    assert!(ctx.text_edit_focused());
    assert!(tab.editing_xsheet());
    let text = vec![egui::Event::Text("Sound".into())];
    frame(&ctx, &mut tab, &mut project, take, text);
    assert_eq!(title(&project, AUDIO), "Sound");

    // Tab edits the title beside it.
    frame(
        &ctx,
        &mut tab,
        &mut project,
        take,
        key(Key::Tab, Modifiers::NONE),
    );
    assert_eq!(editing(&tab), Some(CAMERA));
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    let text = vec![egui::Event::Text("Cam".into())];
    frame(&ctx, &mut tab, &mut project, take, text);
    assert_eq!(title(&project, CAMERA), "Cam");

    // Escape puts back what it was and stops editing.
    frame(
        &ctx,
        &mut tab,
        &mut project,
        take,
        key(Key::Escape, Modifiers::NONE),
    );
    assert_eq!(title(&project, CAMERA), "");
    assert_eq!(editing(&tab), None);

    // Enter keeps it.
    tab.xsheet_view.title = Some(title_editing(&sheet(&project, shot), ACTION));
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    let text = vec![egui::Event::Text("Move".into())];
    frame(&ctx, &mut tab, &mut project, take, text);
    frame(
        &ctx,
        &mut tab,
        &mut project,
        take,
        key(Key::Enter, Modifiers::NONE),
    );
    assert_eq!(editing(&tab), None);
    assert_eq!(title(&project, ACTION), "Move");
    assert_eq!(title(&project, AUDIO), "Sound");
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    // Each title is a change of its own (AT44).
    assert_eq!(tab.history.undo.len(), 2);
}

#[test]
fn copied_cells_paste_back_with_their_lines() {
    let (_dir, mut project, shot, take) = shot();
    let ctx = egui::Context::default();
    let mut tab = AnimationTab::default();
    let mut start = XSheet::default();
    start.set_cell(0, Column::Action, "walk");
    start.set_lasts(0, Column::Action, 3);
    start.set_cell(0, Column::Audio, "OO");
    project.set_xsheet(shot, start).unwrap();

    tab.xsheet_view.selection = Some(Selection::cells((0, 0), (0, 1)));
    tab.xsheet_clips.push(Clip::Copy);
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    let (text, _) = tab.xsheet_copied.clone().unwrap();
    assert_eq!(text, "walk\tOO\n");

    // Pasted on row 10, as the clipboard gives it back.
    tab.xsheet_view.selection = Some(Selection::cells((10, 0), (10, 0)));
    tab.xsheet_clips
        .push(Clip::Paste(text.replace('\n', "\r\n")));
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    let pasted = sheet(&project, shot);
    assert_eq!(pasted.cell(10, ACTION), "walk");
    assert_eq!(pasted.lasts(10, ACTION), 3);
    assert_eq!(pasted.cell(10, AUDIO), "OO");
    // What was pasted is selected.
    assert_eq!(
        tab.xsheet_view.selection,
        Some(Selection::cells((10, 0), (10, 1)))
    );

    // Text from elsewhere is read as a spreadsheet's cells.
    tab.xsheet_view.selection = Some(Selection::cells((20, 1), (20, 1)));
    tab.xsheet_clips
        .push(Clip::Paste("AH\tpush in\textra\nM".into()));
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    let pasted = sheet(&project, shot);
    assert_eq!(pasted.cell(20, AUDIO), "AH");
    assert_eq!(pasted.cell(20, CAMERA), "push in");
    assert_eq!(pasted.cell(21, AUDIO), "M");

    // Cutting clears the selection's cells, and each is one change.
    tab.xsheet_view.selection = Some(Selection::rows_from(20, 21));
    tab.xsheet_clips.push(Clip::Cut);
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    assert_eq!(sheet(&project, shot).cell(20, AUDIO), "");
    assert_eq!(tab.history.undo.len(), 3);
    let mut errors = Vec::new();
    tab.undo(&mut project, take, &mut errors);
    assert_eq!(sheet(&project, shot).cell(21, AUDIO), "M");
    // Undoing lets go of the selection and shows where it changed.
    assert_eq!(tab.xsheet_view.selection, None);
    assert_eq!(tab.xsheet_view.reveal, Some(20));
}

#[test]
fn delete_clears_the_selection_as_one_change() {
    let (_dir, mut project, shot, take) = shot();
    let ctx = egui::Context::default();
    let mut tab = AnimationTab::default();
    let mut start = XSheet::default();
    start.set_cell(2, Column::Camera, "pan");
    start.set_tag(3, Some(Tag::Key));
    project.set_xsheet(shot, start.clone()).unwrap();
    tab.xsheet_view.selection = Some(Selection::rows_from(2, 3));
    let mut errors = Vec::new();
    tab.clear_xsheet_selection(&ctx, &mut project, take, &mut errors);
    assert!(sheet(&project, shot).is_empty());
    tab.undo(&mut project, take, &mut errors);
    assert_eq!(sheet(&project, shot), start);
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn letting_go_of_a_drag_moves_the_selection() {
    let (_dir, mut project, shot, take) = shot();
    let ctx = egui::Context::default();
    let mut tab = AnimationTab::default();
    let mut start = XSheet::default();
    start.set_cell(0, Column::Action, "walk");
    project.set_xsheet(shot, start).unwrap();

    // Picked up on row 1 and let go on row 5.
    tab.xsheet_view.selection = Some(Selection::cells((0, 0), (0, 0)));
    tab.xsheet_view.drag = Some(Drag::Move {
        grab: (0, 0),
        to: (4, 1),
    });
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    let moved = sheet(&project, shot);
    assert_eq!(moved.cell(0, ACTION), "");
    assert_eq!(moved.cell(4, AUDIO), "walk");
    assert_eq!(tab.xsheet_view.drag, None);
    assert_eq!(
        tab.xsheet_view.selection,
        Some(Selection::cells((4, 1), (4, 1)))
    );
    assert_eq!(tab.history.undo.len(), 1);

    // A duration line drawn down from it.
    tab.xsheet_view.drag = Some(Drag::Lasts {
        index: 4,
        column: AUDIO,
        lasts: 6,
    });
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    assert_eq!(sheet(&project, shot).lasts(4, AUDIO), 6);
    assert_eq!(tab.history.undo.len(), 2);
}

#[test]
fn clicking_another_cell_starts_a_change_of_its_own() {
    let (_dir, mut project, shot, _) = shot();
    let ctx = egui::Context::default();
    let mut tab = AnimationTab::default();
    let mut errors = Vec::new();
    // Typed in a cell whose text field has already let go.
    tab.change_xsheet(&mut project, shot, &mut errors, |s| {
        s.set_cell(0, Column::Action, "walk");
    });
    let saved = sheet(&project, shot);
    let columns = saved.columns();
    tab.row_event(
        &ctx,
        &mut project,
        shot,
        &saved,
        &columns,
        0,
        0,
        5,
        RowEvent::Cell {
            column: 1,
            shift: false,
        },
        &mut errors,
    );
    assert_eq!(tab.history.undo.len(), 1);
    assert_eq!(
        tab.xsheet_view
            .editing
            .as_ref()
            .map(|e| (e.index, e.column)),
        Some((5, AUDIO))
    );
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn a_new_column_is_named_as_one_change() {
    let (_dir, mut project, shot, take) = shot();
    let ctx = egui::Context::default();
    let mut tab = AnimationTab::default();
    let mut errors = Vec::new();
    let mut added = None;
    tab.change_xsheet(&mut project, shot, &mut errors, |s| {
        added = Some(s.add_column());
    });
    let own = added.unwrap();
    tab.xsheet_view.title = Some(title_editing(&sheet(&project, shot), own));
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    let text = vec![egui::Event::Text("Eyes".into())];
    frame(&ctx, &mut tab, &mut project, take, text);
    frame(
        &ctx,
        &mut tab,
        &mut project,
        take,
        key(Key::Enter, Modifiers::NONE),
    );
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    assert_eq!(sheet(&project, shot).title(own), "Eyes");
    assert_eq!(tab.history.undo.len(), 1);
    tab.undo(&mut project, take, &mut errors);
    assert_eq!(sheet(&project, shot).columns(), [ACTION, AUDIO, CAMERA]);
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn holds_run_down_from_their_frame() {
    let frames = [1, 2, 2, 2, 3, 4, 4];
    assert_eq!(exposure(&frames, 0), Exposure::Frame { held: false });
    assert_eq!(exposure(&frames, 1), Exposure::Frame { held: true });
    assert_eq!(exposure(&frames, 2), Exposure::Hold { more: true });
    assert_eq!(exposure(&frames, 3), Exposure::Hold { more: false });
    assert_eq!(exposure(&frames, 4), Exposure::Frame { held: false });
    assert_eq!(exposure(&frames, 6), Exposure::Hold { more: false });
    assert_eq!(exposure(&frames, 7), Exposure::None);
}

#[test]
fn a_row_number_shows_its_frame_or_live_view() {
    let mut tab = AnimationTab::default();
    // [1 | 2 3], with the plan running past them.
    tab.show_row(2, 1, 3);
    assert_eq!(tab.view, View::Frame(2));
    tab.show_row(1, 1, 3);
    assert_eq!(tab.view, View::Live);
    tab.show_row(0, 1, 3);
    assert_eq!(tab.view, View::Frame(0));
    // Rows with no frame on them show nothing new.
    tab.show_row(3, 1, 3);
    assert_eq!(tab.view, View::Frame(0));
    tab.show_row(9, 1, 3);
    assert_eq!(tab.view, View::Frame(0));
    // At the end of the take, the row after its frames is live view.
    tab.show_row(3, 3, 3);
    assert_eq!(tab.view, View::Live);
}

#[test]
fn rows_reach_the_longest_of_plan_take_writing_and_lines() {
    let mut sheet = XSheet::default();
    // The take's frames and the live view row after them.
    assert_eq!(row_count(&sheet, 0), 1);
    assert_eq!(row_count(&sheet, 10), 11);
    sheet.set_length(48);
    assert_eq!(row_count(&sheet, 10), 48);
    assert_eq!(row_count(&sheet, 60), 61);
    sheet.set_cell(99, Column::Action, "bow");
    assert_eq!(row_count(&sheet, 60), 100);
    sheet.set_lasts(99, Column::Action, 20);
    assert_eq!(row_count(&sheet, 60), 120);
}

#[test]
fn scrolling_keeps_a_row_in_sight_moving_as_little_as_needed() {
    let viewport = ROW_HEIGHT * 10.0;
    // Already in sight.
    assert_eq!(offset_to_show(3, 0.0, viewport), 0.0);
    // Below: it becomes the last row in sight.
    assert_eq!(offset_to_show(12, 0.0, viewport), ROW_HEIGHT * 3.0);
    // Above: it becomes the first.
    assert_eq!(
        offset_to_show(2, ROW_HEIGHT * 5.0, viewport),
        ROW_HEIGHT * 2.0
    );
}

#[test]
fn columns_fill_the_row_without_overlapping() {
    let row = Rect::from_min_size(egui::pos2(10.0, 0.0), Vec2::new(360.0, ROW_HEIGHT));
    let layouts = [
        vec![ACTION, AUDIO, CAMERA],
        vec![ACTION, AUDIO, CAMERA, ColumnId::Own(1), ColumnId::Own(2)],
        vec![AUDIO, ColumnId::Own(1)],
    ];
    for columns in layouts {
        // With and without mouth columns (AU18), however many.
        for count in [0, 1, 2, 3, 40] {
            let width = mouths_width(count, row.width());
            let rects = cell_rects(row, width, &columns, &[]);
            assert_eq!(rects.number.left(), row.left());
            assert_eq!(rects.tag.left(), rects.number.right());
            assert_eq!(rects.exposure.left(), rects.tag.right());
            assert_eq!(rects.mouth.left(), rects.exposure.right());
            assert_eq!(rects.mouth.width(), width);
            let shared: f32 = mouth_cells(rects.mouth, count).map(|c| c.width()).sum();
            assert!((shared - width).abs() < 0.01);
            let mut left = rects.mouth.right();
            for (_, rect) in &rects.cells {
                assert!((rect.left() - left).abs() < 0.01, "{columns:?}");
                assert!(rect.width() > 0.0);
                left = rect.right();
            }
            assert_eq!(left, row.right());
        }
    }
}

/// The pointer moved to `pos`, pressed or let go there.
fn pointer(pos: Pos2, pressed: Option<bool>) -> Vec<egui::Event> {
    let mut events = vec![egui::Event::PointerMoved(pos)];
    if let Some(pressed) = pressed {
        events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    events
}

#[test]
fn the_cross_on_a_title_removes_its_column() {
    let (_dir, mut project, shot, take) = shot();
    let ctx = egui::Context::default();
    let mut tab = AnimationTab::default();
    let mut start = XSheet::default();
    start.set_cell(0, Column::Audio, "OO");
    project.set_xsheet(shot, start).unwrap();
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    let audio = tab.xsheet_view.column_x[1];
    let cross = egui::pos2(
        audio.max - 11.0,
        tab.xsheet_view.title_strip.unwrap().center().y,
    );
    frame(&ctx, &mut tab, &mut project, take, pointer(cross, None));
    frame(
        &ctx,
        &mut tab,
        &mut project,
        take,
        pointer(cross, Some(true)),
    );
    frame(
        &ctx,
        &mut tab,
        &mut project,
        take,
        pointer(cross, Some(false)),
    );
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    // Nothing is removed until it is confirmed.
    assert_eq!(tab.xsheet_view.removing, Some(AUDIO));
    assert!(tab.dialog_open());
    assert_eq!(sheet(&project, shot).columns(), [ACTION, AUDIO, CAMERA]);

    // Escape cancels it.
    let escape = key(Key::Escape, Modifiers::NONE);
    frame(&ctx, &mut tab, &mut project, take, escape);
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    assert_eq!(tab.xsheet_view.removing, None);
    assert_eq!(sheet(&project, shot).columns(), [ACTION, AUDIO, CAMERA]);
    assert!(tab.history.undo.is_empty());

    // Remove Column, the red button at the dialog's bottom right,
    // removes it.
    tab.xsheet_view.removing = Some(AUDIO);
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    let area = ctx
        .memory(|m| m.area_rect(egui::Id::unique("xsheet_remove_column")))
        .unwrap();
    let button = egui::pos2(area.right() - 22.0 - 65.0, area.bottom() - 22.0 - 15.0);
    for pressed in [None, Some(true), Some(false)] {
        frame(&ctx, &mut tab, &mut project, take, pointer(button, pressed));
    }
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    assert_eq!(tab.xsheet_view.removing, None);
    let removed = sheet(&project, shot);
    assert_eq!(removed.columns(), [ACTION, CAMERA]);
    assert_eq!(removed.cell(0, AUDIO), "");
    // Not editing its title, and undone as one change.
    assert!(!tab.editing_xsheet());
    assert_eq!(tab.history.undo.len(), 1);
    let mut errors = Vec::new();
    tab.undo(&mut project, take, &mut errors);
    assert_eq!(sheet(&project, shot).cell(0, AUDIO), "OO");
}

#[test]
fn dragging_the_edge_between_titles_resizes_both_columns() {
    let (_dir, mut project, shot, take) = shot();
    let ctx = egui::Context::default();
    let mut tab = AnimationTab::default();
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    let action = tab.xsheet_view.column_x[0];
    let y = tab.xsheet_view.title_strip.unwrap().center().y;
    let edge = egui::pos2(action.max, y);
    let moves = [
        pointer(edge, None),
        pointer(edge, Some(true)),
        pointer(edge - Vec2::new(20.0, 0.0), None),
        pointer(edge - Vec2::new(40.0, 0.0), None),
    ];
    for events in moves {
        frame(&ctx, &mut tab, &mut project, take, events);
    }
    // Shown while it is dragged, and saved only once it is let go.
    assert!(tab.xsheet_view.resize.is_some());
    assert_eq!(sheet(&project, shot).width(AUDIO), None);
    let released = pointer(edge - Vec2::new(40.0, 0.0), Some(false));
    frame(&ctx, &mut tab, &mut project, take, released);
    let resized = sheet(&project, shot);
    let width = action.max - action.min;
    assert_eq!(resized.width(ACTION), Some((width - 40.0).round() as u32));
    assert_eq!(resized.width(AUDIO), Some(AUDIO_WIDTH as u32 + 40));
    assert_eq!(resized.width(CAMERA), Some(CAMERA_WIDTH as u32));
    assert_eq!(tab.history.undo.len(), 1);
    // Drawn at those widths.
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    let audio = tab.xsheet_view.column_x[1];
    assert!((audio.max - audio.min - (AUDIO_WIDTH + 40.0)).abs() < 1.0);
}

#[test]
fn an_edge_stops_before_a_column_is_too_narrow() {
    let resize = Resize {
        left: 0,
        origin: 0.0,
        start: vec![100.0, 60.0, 80.0],
        widths: Vec::new(),
    };
    assert_eq!(resize.dragged(20.0), [120.0, 40.0, 80.0]);
    assert_eq!(resize.dragged(200.0), [136.0, 24.0, 80.0]);
    assert_eq!(resize.dragged(-200.0), [24.0, 136.0, 80.0]);
}

#[test]
fn widths_given_are_kept_in_proportion() {
    // Every column given a width: they share what there is.
    let columns = [ACTION, AUDIO];
    let widths = column_widths(300.0, &columns, &[Some(100.0), Some(50.0)]);
    assert_eq!(widths, [200.0, 100.0]);
    // Only some: Action still takes what the others leave.
    let widths = column_widths(300.0, &columns, &[None, Some(120.0)]);
    assert_eq!(widths, [180.0, 120.0]);
}

#[test]
fn action_takes_what_is_left_until_the_columns_share() {
    let widths = column_widths(400.0, &[ACTION, AUDIO, CAMERA], &[]);
    assert_eq!(
        widths,
        [
            400.0 - AUDIO_WIDTH - CAMERA_WIDTH,
            AUDIO_WIDTH,
            CAMERA_WIDTH
        ]
    );
    // Too narrow: Action keeps its narrowest and the others share
    // the rest.
    let columns = [ACTION, AUDIO, ColumnId::Own(1), ColumnId::Own(2)];
    let widths = column_widths(300.0, &columns, &[]);
    assert_eq!(widths[0], ACTION_MIN);
    assert!((widths.iter().sum::<f32>() - 300.0).abs() < 0.01);
    assert!(widths[1] < AUDIO_WIDTH);
    // Without Action, the columns share it all.
    let widths = column_widths(320.0, &[AUDIO, CAMERA], &[]);
    assert!((widths.iter().sum::<f32>() - 320.0).abs() < 0.01);
}

#[test]
fn selections_cover_rows_or_blocks() {
    let rows = Selection::rows_from(5, 2);
    assert_eq!(rows.rows(), 2..6);
    assert_eq!(rows.columns(4), 0..4);
    assert!(rows.contains(3, None, 4));
    assert!(rows.contains(3, Some(3), 4));
    let block = Selection::cells((4, 2), (1, 1));
    assert_eq!(block.rows(), 1..5);
    assert_eq!(block.columns(4), 1..3);
    assert!(!block.contains(2, None, 4));
    assert!(!block.contains(2, Some(0), 4));
    // A column removed since leaves it narrower.
    assert_eq!(block.columns(2), 1..2);
}

#[test]
fn moved_blocks_stay_on_the_sheet() {
    let block = Selection::cells((2, 1), (3, 2));
    // Dragged down three rows and one column left.
    assert_eq!(move_target(block, (2, 1), (5, 0), 4), (5, 0));
    // Never above the first row or past the last column.
    assert_eq!(move_target(block, (3, 1), (0, 3), 4), (0, 2));
    // Whole rows stay in the first column.
    let rows = Selection::rows_from(4, 4);
    assert_eq!(move_target(rows, (4, 0), (8, 2), 4), (8, 0));
}

#[test]
fn differences_are_found_on_their_row() {
    let mut a = XSheet::default();
    a.set_cell(3, Column::Action, "walk");
    let mut b = a.clone();
    assert_eq!(first_difference(&a, &b), None);
    b.set_tag(7, Some(Tag::Key));
    assert_eq!(first_difference(&a, &b), Some(7));
    b.set_lasts(3, Column::Action, 2);
    assert_eq!(first_difference(&a, &b), Some(3));
}

/// Draws the X-sheet as another tab does, beside its details, with `events`
/// read first as the app reads them (AT48).
fn beside_frame(
    ctx: &egui::Context,
    tab: &mut AnimationTab,
    project: &mut Project,
    playhead: usize,
    events: Vec<egui::Event>,
) -> Option<usize> {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(1280.0, 720.0),
        )),
        events,
        ..Default::default()
    };
    let mut errors = Vec::new();
    let mut picked = None;
    let mut output = ctx.run_ui(input, |ui| {
        tab.read_xsheet_keys(
            ui.ctx(),
            crate::keymap::Command::AudioRemove,
            crate::keymap::Command::AudioDeselect,
        );
        let mut width = *XSHEET_WIDTHS.start();
        let mut side = crate::animation::SidePanel::XSheet;
        let mut notes = crate::notes_panel::NotesPanel::default();
        picked = crate::animation::Beside::new(tab, &mut width, &mut notes).show(
            ui,
            "test_xsheet",
            project,
            playhead,
            &mut side,
            &mut errors,
        );
    });
    output.textures_delta.clear();
    assert!(errors.is_empty(), "{errors:?}");
    picked
}

#[test]
fn another_tab_clears_and_lets_go_of_the_selection_with_its_keys() {
    let (_dir, mut project, shot, take) = shot();
    // The other tabs show the active take's shot.
    project.set_active(Some(take)).unwrap();
    let ctx = egui::Context::default();
    let mut tab = AnimationTab::default();
    let mut start = XSheet::default();
    start.set_cell(2, Column::Camera, "pan");
    start.set_cell(5, Column::Action, "hop");
    project.set_xsheet(shot, start).unwrap();
    beside_frame(&ctx, &mut tab, &mut project, 0, Vec::new());

    // The tab's Delete clears the selected cells, not what it selected.
    tab.xsheet_view.selection = Some(Selection::rows_from(2, 3));
    beside_frame(
        &ctx,
        &mut tab,
        &mut project,
        0,
        key(Key::Delete, Modifiers::NONE),
    );
    assert_eq!(sheet(&project, shot).cell(2, CAMERA), "");
    assert_eq!(sheet(&project, shot).cell(5, ACTION), "hop");
    // Undone with the Animation tab's frame edits (AT44).
    assert_eq!(tab.history.undo.len(), 1);

    // Its Escape lets go of the selection.
    tab.xsheet_view.selection = Some(Selection::rows_from(5, 5));
    beside_frame(
        &ctx,
        &mut tab,
        &mut project,
        0,
        key(Key::Escape, Modifiers::NONE),
    );
    assert_eq!(tab.xsheet_view.selection, None);
    assert_eq!(sheet(&project, shot).cell(5, ACTION), "hop");

    // Without a selection the keys are left for the tab.
    tab.xsheet_view.anchor = Some((5, 0));
    let mut events = key(Key::Delete, Modifiers::NONE);
    events.push(egui::Event::Cut);
    beside_frame(&ctx, &mut tab, &mut project, 0, events);
    assert_eq!(sheet(&project, shot).cell(5, ACTION), "hop");
}

#[test]
fn a_frame_number_on_another_tab_moves_its_playhead() {
    let mut tab = AnimationTab::default();
    tab.beside.drawing = true;
    tab.show_row(7, 0, 3);
    assert_eq!(tab.beside.picked, Some(7));
    // The Animation tab's viewer is left as it was.
    assert_eq!(tab.view, View::Live);

    tab.beside.drawing = false;
    tab.beside.picked = None;
    tab.show_row(1, 0, 3);
    assert_eq!(tab.beside.picked, None);
    assert_eq!(tab.view, View::Frame(1));
}

/// AT25: the shortcuts are on again once the cell is out of sight.
#[test]
fn scrolling_a_cell_out_of_sight_stops_editing_it() {
    let (_dir, mut project, shot, take) = shot();
    let mut long = sheet(&project, shot);
    long.set_length(500);
    project.set_xsheet(shot, long).unwrap();
    let ctx = egui::Context::default();
    let mut tab = AnimationTab::default();
    tab.xsheet_view.editing = Some(editing_at(0, ACTION));
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    assert!(ctx.text_edit_focused());
    // The row just below the last one seen is drawn too.
    let below = (tab.xsheet_view.viewport / ROW_HEIGHT).ceil() as usize;
    tab.xsheet_view.editing.as_mut().unwrap().index = below;
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    assert!(!tab.editing_xsheet());

    tab.xsheet_view.editing = Some(editing_at(0, ACTION));
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    frame(&ctx, &mut tab, &mut project, take, Vec::new());
    assert!(tab.editing_xsheet());
    for _ in 0..30 {
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: Vec2::new(0.0, -80.0),
            modifiers: Modifiers::NONE,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        };
        let over = egui::Event::PointerMoved(egui::pos2(200.0, 400.0));
        frame(&ctx, &mut tab, &mut project, take, vec![over, wheel]);
    }
    assert!(tab.xsheet_view.offset > 100.0);
    assert!(!tab.editing_xsheet());
    assert!(!ctx.text_edit_focused());
}

#[test]
fn another_tab_marks_its_playhead_row() {
    let (_dir, mut project, _, take) = shot();
    project.set_active(Some(take)).unwrap();
    let ctx = egui::Context::default();
    let mut tab = AnimationTab::default();
    beside_frame(&ctx, &mut tab, &mut project, 12, Vec::new());
    assert_eq!(tab.xsheet_view.followed, Some(12));
    // Picking nothing moves nothing.
    assert_eq!(
        beside_frame(&ctx, &mut tab, &mut project, 12, Vec::new()),
        None
    );
}

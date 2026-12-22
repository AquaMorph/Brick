use std::time::Duration;

use eframe::egui::Rect;

use super::details::{NOTES_MIN_ROWS, remove_button};
use super::*;

#[test]
fn reviewing_a_script_keeps_footage_on_cancel_and_import() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Film");
    let mut project = Project::create(&root, "Film", brick_project::FrameRate::default()).unwrap();
    let scene = project.add_scene("Opening").unwrap();
    let shot = project.add_shot(scene, "Wide").unwrap();
    let take = project.add_take(shot).unwrap();
    project.set_active(Some(take)).unwrap();
    let capture = crate::camera::Capture::from_rgba(16, 16, vec![128; 16 * 16 * 4]).unwrap();
    project.add_frame_now(take, 0, &capture, None).unwrap();
    let path = dir.path().join("film.fountain");
    let script = b"EXT. GARDEN - DAY\n\nA bird lands.\n";
    std::fs::write(&path, script).unwrap();
    let ctx = egui::Context::default();
    let mut tab = DirectTab::default();
    let mut errors = vec![];
    for confirm in [false, true] {
        tab.read_script(path.clone());
        let start = std::time::Instant::now();
        while matches!(tab.import, Some(Import::Reading { .. })) {
            tab.poll_import(&ctx, &project, &mut errors);
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(
            matches!(tab.import, Some(Import::Review { .. })),
            "{errors:?}"
        );
        let action = if confirm {
            Action::ApplyImport
        } else {
            Action::CancelImport
        };
        tab.apply(&ctx, action, &mut project, &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        assert!(tab.import.is_none());
        assert_eq!(project.scenes().len(), if confirm { 2 } else { 1 });
        assert_eq!(project.has_script("film.fountain", script), confirm);
        let active = project.active().unwrap();
        assert_eq!(project.shot(active.shot_id()).unwrap().name(), "Wide");
        assert_eq!(
            std::fs::read(project.full_path(active, 1).unwrap()).unwrap(),
            capture.full.data
        );
    }
}

#[test]
fn edits_are_saved_to_what_is_selected() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = Project::create(
        &dir.path().join("Film"),
        "Film",
        brick_project::FrameRate::default(),
    )
    .unwrap();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let take = project.add_take(shot).unwrap();
    let mut tab = DirectTab::default();
    let mut errors = Vec::new();
    let mut edit = |tab: &mut DirectTab, selection, name: &str, notes: &str| {
        tab.selection = selection;
        tab.name = name.to_owned();
        tab.notes = notes.to_owned();
        tab.commit_edits(&mut project, &mut errors);
    };

    edit(&mut tab, Selection::Scene(scene), " Opening ", "Dawn");
    edit(&mut tab, Selection::Shot(shot), "Wide", "Dolly in");
    // A take has notes but no name.
    edit(&mut tab, Selection::Take(take), "", "Good");
    // A name the project refuses keeps both as saved, and the fields
    // show them again.
    edit(&mut tab, Selection::Shot(shot), "  ", "Changed");
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(
        (tab.name.as_str(), tab.notes.as_str()),
        ("Wide", "Dolly in")
    );

    let scene = project.scene(scene).unwrap();
    assert_eq!((scene.name(), scene.notes()), ("Opening", "Dawn"));
    let shot = project.shot(shot).unwrap();
    assert_eq!((shot.name(), shot.notes()), ("Wide", "Dolly in"));
    assert_eq!(project.take(take).unwrap().notes(), "Good");
}

#[test]
fn durations() {
    assert_eq!(format_duration(0, 12), "0.0 s");
    assert_eq!(format_duration(24, 12), "2.0 s");
    assert_eq!(format_duration(1000, 12), "1:23.3");
    assert_eq!(format_duration(30 * 125, 30), "2:05.0");
    // Just short of a minute, which is what it rounds to.
    assert_eq!(format_duration(1438, 24), "59.9 s");
    assert_eq!(format_duration(1439, 24), "1:00.0");
    assert_eq!(format_duration(2879, 24), "2:00.0");
}

/// Runs a UI frame of the notes field and the remove button below it in
/// a panel `panel` points tall, and returns how far below the panel's
/// bottom the button ends and the field's height.
fn notes_layout(tab: &mut DirectTab, panel: f32) -> (f32, f32) {
    let ctx = egui::Context::default();
    let mut layout = (0.0, 0.0);
    // Twice, so the scroll area has measured its contents.
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(340.0, panel),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let bottom = ui.max_rect().bottom();
            let top = ui.cursor().top();
            tab.notes_field(ui, "", &mut Vec::new());
            let field = ui.cursor().top() - top;
            remove_button(ui, "", Selection::None, &mut Vec::new());
            layout = (
                ui.cursor().top() - ui.spacing().item_spacing.y - bottom,
                field,
            );
        });
        // No renderer takes the font texture.
        output.textures_delta.clear();
    }
    layout
}

#[test]
fn notes_fill_the_panel_and_scroll_when_longer() {
    let mut tab = DirectTab::default();
    let (overflow, empty) = notes_layout(&mut tab, 600.0);
    assert!(overflow.abs() <= 1.0, "ends {overflow} past the panel");
    // Notes longer than the panel scroll instead of growing the field.
    tab.notes = "A line of notes\n".repeat(200);
    assert_eq!(notes_layout(&mut tab, 600.0), (overflow, empty));
    // A taller panel gives the notes its room.
    let (overflow, taller) = notes_layout(&mut tab, 800.0);
    assert!(overflow.abs() <= 1.0, "ends {overflow} past the panel");
    assert!((taller - empty - 200.0).abs() <= 1.0);
}

#[test]
fn notes_keep_a_few_lines_in_a_short_panel() {
    let mut tab = DirectTab::default();
    let (overflow, field) = notes_layout(&mut tab, 60.0);
    // The panel has no room for them, so the button ends past it.
    assert!(overflow > 0.0);
    let line = egui::Context::default().global_style().text_styles[&egui::TextStyle::Body].size;
    assert!(field >= NOTES_MIN_ROWS as f32 * line, "{field} points");
}

#[test]
fn only_a_name_too_long_for_its_row_is_cut_off() {
    let ctx = egui::Context::default();
    let mut cut = (true, false);
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(800.0, 600.0),
        )),
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        let right = RichText::new("DONE");
        let short = RichText::new("1   EXT. MOON BASE - NIGHT").strong();
        let long = RichText::new("1   EXT. CHECKERBOARD PLAIN - SUNSET AND THEN SOME").strong();
        cut = (
            super::cut_off(ui, &short, &right, 300.0),
            super::cut_off(ui, &long, &right, 300.0),
        );
    });
    output.textures_delta.clear();
    assert_eq!(cut, (false, true));
}

#[test]
fn take_cards_grow_to_fill_the_grid() {
    use super::takes::card_width;
    // A few takes grow to their widest rather than leave the grid empty.
    assert_eq!(card_width(1200.0, 2), 360.0);
    // Many takes fill each row: five of 228 with four gaps of 12 is 1188.
    assert_eq!(card_width(1188.0, 20), 228.0);
    // A grid narrower than a card has one as wide as it is.
    assert_eq!(card_width(180.0, 3), 180.0);
    // A grid for no takes yet lays out as if for one.
    assert_eq!(card_width(1200.0, 0), 360.0);
}

#[test]
fn notes_tutorial_shows_each_kind_of_markdown() {
    for hint in [
        t!("direct-notes-hint-scene"),
        t!("direct-notes-hint-shot"),
        t!("direct-notes-hint-take"),
    ] {
        assert!(hint.starts_with("Click here and type"), "{hint}");
        assert!(!hint.contains('\n'), "{hint}");
    }
    let tutorial = t!("direct-notes-tutorial");
    for mark in ["\n## ", "\n- ", "**", "*", "~~", "`", "\n> "] {
        assert!(tutorial.contains(mark), "no {mark:?}: {tutorial}");
    }
}

//! The Audio tab as it is used, with sounds in the shot.

use super::*;
use brick_project::{Character, Clip, Mouth, MouthMark, Reference};

/// A project whose shot has a sound of a second, shown on the Audio tab.
fn with_sound() -> (TestApp, brick_project::ShotId) {
    let mut t = TestApp::new();
    let shot = t.take.shot_id();
    let staged = t.dir.path().join("staged.wav");
    fs::write(&staged, brick_audio::wav(48_000, 1, &[9_000; 48_000])).unwrap();
    t.edit()
        .add_audio_clip(shot, &staged, "line.wav", 1)
        .unwrap();
    t.tab(Tab::Audio);
    // The shot has no length until its sound is read.
    t.until("the sound", |app| !app.media.mix().sources.is_empty());
    (t, shot)
}

fn clip(t: &TestApp, shot: brick_project::ShotId) -> Clip {
    t.project().shot(shot).unwrap().audio().clips[0].clone()
}

/// Types a volume in the sound's lane, and leaves the field open.
fn type_volume(t: &mut TestApp) {
    // The lowest lane is the sound's, under the reference video's.
    let field = t.button("%").rect.center();
    t.click_at(field);
    assert!(t.app.ctx.text_edit_focused());
    t.shortcut(Key::A, Modifiers::COMMAND);
    t.step(vec![Event::Text("50".into())]);
}

/// AU6: a volume being typed is saved however its field is left.
#[test]
fn a_typed_volume_is_saved_when_the_tab_is_left() {
    let (mut t, shot) = with_sound();
    type_volume(&mut t);
    assert_eq!(clip(&t, shot).volume, 100, "saved while it is typed");
    t.tab(Tab::Direct);
    assert_eq!(clip(&t, shot).volume, 50);
    // It is one change to undo (AU14).
    t.tab(Tab::Audio);
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(clip(&t, shot).volume, 100);

    type_volume(&mut t);
    let root = t.project().root().to_owned();
    t.app.close_project();
    t.ok();
    let project = Project::open(&root).unwrap();
    assert_eq!(project.shot(shot).unwrap().audio().clips[0].volume, 50);
}

/// AU14: a sound removed before its shot is renamed on another tab is
/// brought back to the shot, and its removal can be redone.
#[test]
fn a_removed_sound_is_brought_back_to_a_renamed_shot() {
    let (mut t, shot) = with_sound();
    let sound = t.project().audio_path(shot, "line.wav");
    let sound = fs::read(sound).unwrap();
    let clips = |t: &TestApp| t.project().shot(shot).unwrap().audio().clips.len();
    t.click(&t!("audio-header-hint"));
    t.press(Key::Delete);
    assert_eq!(clips(&t), 0);
    t.tab(Tab::Direct);
    t.edit().rename_shot(shot, "After").unwrap();
    t.step(vec![]);
    t.tab(Tab::Audio);
    t.shortcut(Key::Z, Modifiers::COMMAND);
    t.ok();
    assert_eq!(clips(&t), 1);
    let path = t.project().audio_path(shot, "line.wav");
    assert_eq!(fs::read(&path).unwrap(), sound);
    t.shortcut(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(clips(&t), 0);
    assert!(!path.exists());
    t.shortcut(Key::Z, Modifiers::COMMAND);
    t.ok();
    t.reopen();
    assert_eq!(clips(&t), 1);
    assert_eq!(fs::read(&path).unwrap(), sound);
}

/// AU14: a video replaced by another of the same name is still another, so
/// what was changed before cannot be undone onto it.
#[test]
fn replacing_the_reference_with_one_of_its_name_forgets_the_history() {
    let (mut t, shot) = with_sound();
    let replace = |t: &mut TestApp, name: &str| {
        let staged = t.dir.path().join("staged.mp4");
        fs::write(&staged, b"video").unwrap();
        t.edit().set_reference(shot, &staged, name).unwrap();
        t.step(vec![]);
    };
    for name in ["walk.mp4", "run.mp4"] {
        replace(&mut t, "walk.mp4");
        t.app.errors.clear();
        let before = clip(&t, shot).volume;
        type_volume(&mut t);
        t.press(Key::Enter);
        assert_eq!(clip(&t, shot).volume, 50);
        replace(&mut t, name);
        t.shortcut(Key::Z, Modifiers::COMMAND);
        assert_eq!(clip(&t, shot).volume, 50, "undone after {name}");
        let kept: Option<Reference> = t.project().shot(shot).unwrap().audio().reference.clone();
        assert_eq!(kept.unwrap().file, name);
        let mut sound = clip(&t, shot);
        sound.volume = before;
        t.edit().set_audio_clip(shot, sound).unwrap();
        t.step(vec![]);
    }
}

/// AU6: a volume typed for a reference video is not given to one that
/// replaces it meanwhile, though it has the same name.
#[test]
fn a_volume_typed_for_a_replaced_reference_is_not_the_new_ones() {
    let mut t = TestApp::new();
    let shot = t.take.shot_id();
    let staged = t.dir.path().join("staged.mp4");
    let volume = |t: &TestApp| {
        let audio = t.project().shot(shot).unwrap().audio();
        audio.reference.as_ref().unwrap().volume
    };
    for step_between in [true, false] {
        fs::write(&staged, b"video").unwrap();
        t.edit().set_reference(shot, &staged, "walk.mp4").unwrap();
        t.tab(Tab::Audio);
        type_volume(&mut t);
        fs::write(&staged, b"other").unwrap();
        t.edit().set_reference(shot, &staged, "walk.mp4").unwrap();
        if step_between {
            t.step(vec![]);
        }
        t.tab(Tab::Direct);
        assert_eq!(volume(&t), 100);
    }
}

/// AU15: a sound soloed is heard alone on the Audio tab, whatever is open
/// over it, and every sound is on any other tab.
#[test]
fn solo_lasts_while_a_dialog_is_open_and_ends_with_the_tab() {
    let (mut t, shot) = with_sound();
    let staged = t.dir.path().join("staged.wav");
    fs::write(&staged, brick_audio::wav(48_000, 1, &[9_000; 48_000])).unwrap();
    t.edit()
        .add_audio_clip(shot, &staged, "hum.wav", 1)
        .unwrap();
    let heard = |app: &BrickApp| app.media.mix().sources.len();
    t.until("both sounds", |app| heard(app) == 2);
    t.click(&t!("solo"));
    t.step(vec![]);
    assert_eq!(heard(&t.app), 1);
    t.file(FileAction::ProjectSettings);
    assert!(t.app.project_settings.is_some());
    t.step(vec![]);
    assert_eq!(heard(&t.app), 1, "with a dialog open");
    t.app.project_settings = None;
    t.tab(Tab::Animation);
    t.step(vec![]);
    assert_eq!(heard(&t.app), 2, "on another tab");
    t.tab(Tab::Audio);
    t.step(vec![]);
    assert_eq!(heard(&t.app), 1, "back on the tab");
}

fn characters(t: &TestApp, shot: brick_project::ShotId) -> &[Character] {
    &t.project().shot(shot).unwrap().audio().characters
}

/// The first character's mouths.
fn mouths(t: &TestApp, shot: brick_project::ShotId) -> Vec<(u32, Mouth)> {
    (characters(t, shot).first())
        .map(|c| c.mouths.iter().map(|m| (m.frame, m.mouth)).collect())
        .unwrap_or_default()
}

/// AU18: mouths are marked at the playhead with the keys and the chart,
/// undone with the tab's history (AU14), and kept with the project.
#[test]
fn mouths_are_marked_at_the_playhead() {
    let (mut t, shot) = with_sound();
    t.press(Key::Num8);
    t.press(Key::ArrowRight);
    t.press(Key::ArrowRight);
    t.click(&t!("mouth-o"));
    let both = [(1, Mouth::Mbp), (3, Mouth::O)];
    assert_eq!(mouths(&t, shot), both);
    // The chart takes the mark away where it is.
    t.click(&t!("mouth-o"));
    assert_eq!(mouths(&t, shot), both[..1]);
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(mouths(&t, shot), both);
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(mouths(&t, shot), both[..1]);
    t.shortcut(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
    t.ok();
    t.reopen();
    assert_eq!(mouths(&t, shot), both);
}

fn on_frame(frame: u32, mouth: Mouth) -> String {
    crate::mouths::on_frame(MouthMark { frame, mouth })
}

/// AU18: the X-sheet has a mouth column only while the shot has mouths, on
/// the Animation tab too.
#[test]
fn the_x_sheet_shows_the_mouths() {
    let (mut t, shot) = with_sound();
    t.press(Key::Num6);
    assert_eq!(mouths(&t, shot), [(1, Mouth::Fv)]);
    t.tab(Tab::Animation);
    assert!(!t.says(&on_frame(1, Mouth::Fv)));
    t.press(Key::X);
    t.step(vec![]);
    assert!(t.says(&on_frame(1, Mouth::Fv)));
    // Taken away, so is the column.
    t.tab(Tab::Audio);
    t.press(Key::Num6);
    assert_eq!(mouths(&t, shot), []);
    t.tab(Tab::Animation);
    assert!(!t.says(&on_frame(1, Mouth::Fv)));
}

/// AU18: a mouth is dragged to another frame on the timeline, as one
/// change, and Escape leaves it where it was (AU16).
#[test]
fn a_mouth_is_dragged_along_the_timeline() {
    let (mut t, shot) = with_sound();
    t.press(Key::Num3);
    t.step(vec![]);
    let drag = |t: &mut TestApp, cancel: bool| {
        let from = t.button(&on_frame(1, Mouth::O)).rect.left_center() + egui::vec2(20.0, 0.0);
        let to = from + egui::vec2(4.0 * crate::lane_timeline::DEFAULT_ZOOM, 0.0);
        let button = |pos, pressed| crate::ui_test::button(pos, pressed);
        t.step(vec![Event::PointerMoved(from)]);
        t.step(vec![button(from, true)]);
        t.step(vec![Event::PointerMoved(from + egui::vec2(10.0, 0.0))]);
        t.step(vec![Event::PointerMoved(to)]);
        t.step(vec![]);
        if cancel {
            t.press(Key::Escape);
        }
        assert_eq!(mouths(t, shot), [(1, Mouth::O)], "saved while dragged");
        t.step(vec![button(to, false)]);
        t.step(vec![]);
    };
    drag(&mut t, true);
    assert_eq!(mouths(&t, shot), [(1, Mouth::O)]);
    drag(&mut t, false);
    assert_eq!(mouths(&t, shot), [(5, Mouth::O)]);
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(mouths(&t, shot), [(1, Mouth::O)]);
    t.ok();
}

/// AU18: characters are added, named, picked, and marked apart, and shown
/// apart on the X-sheet.
#[test]
fn each_character_has_mouths_of_their_own() {
    let (mut t, shot) = with_sound();
    t.press(Key::Num3);
    t.click(&t!("audio-add-character"));
    t.step(vec![]);
    // Named straight away, digits and all.
    assert!(t.app.ctx.text_edit_focused());
    t.shortcut(Key::A, Modifiers::COMMAND);
    t.step(vec![Event::Text("Buddy 2".into())]);
    t.press(Key::Enter);
    t.step(vec![]);
    assert_eq!(characters(&t, shot)[1].name, "Buddy 2");
    // The new one is picked, and the keys pick the other and back.
    t.press(Key::Num2);
    t.press(Key::ArrowUp);
    t.press(Key::ArrowRight);
    t.press(Key::Num0);
    assert_eq!(mouths(&t, shot), [(1, Mouth::O), (2, Mouth::Rest)]);
    let theirs = [MouthMark {
        frame: 1,
        mouth: Mouth::E,
    }];
    assert_eq!(characters(&t, shot)[1].mouths, theirs);
    t.press(Key::X);
    t.step(vec![]);
    assert!(t.says("Buddy 2"));
    assert!(t.says(&on_frame(1, Mouth::O)) && t.says(&on_frame(1, Mouth::E)));
    // The name's field leaves the details as wide as they were (AU17).
    let width = crate::audio_tab::Remembered::default().details_width;
    assert_eq!(t.app.settings.audio().details_width, width);
    // Removed with their mouths, and brought back by undo (AU14).
    t.press(Key::ArrowDown);
    t.click(&t!("audio-remove-character"));
    assert_eq!(characters(&t, shot).len(), 1);
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(characters(&t, shot)[1].mouths, theirs);
    t.ok();
}

/// AU6, AU18: a name being typed is saved when a sound's volume is dragged
/// straight from its field.
#[test]
fn a_typed_name_is_saved_when_a_volume_is_dragged() {
    let (mut t, shot) = with_sound();
    t.press(Key::Num3);
    t.click(&t!("audio-add-character"));
    t.step(vec![]);
    t.shortcut(Key::A, Modifiers::COMMAND);
    t.step(vec![Event::Text("Clock".into())]);
    let from = t.button("%").rect.center();
    let to = from - egui::vec2(60.0, 0.0);
    let button = |pos, pressed| crate::ui_test::button(pos, pressed);
    t.step(vec![Event::PointerMoved(from)]);
    t.step(vec![button(from, true)]);
    for x in [10.0, 30.0, 60.0] {
        t.step(vec![Event::PointerMoved(from - egui::vec2(x, 0.0))]);
    }
    assert_eq!(characters(&t, shot)[1].name, "Clock");
    t.step(vec![button(to, false)]);
    // A drag leaves the keyboard in the field, which holds the volume.
    t.press(Key::Enter);
    t.step(vec![]);
    assert!(clip(&t, shot).volume < 100);
    assert_eq!(characters(&t, shot)[1].name, "Clock");
    t.ok();
}

/// AU18: a mouth on the timeline pressed with the keyboard moves the
/// playhead to its frame.
#[test]
fn a_mouth_is_pressed_with_the_keyboard() {
    let (mut t, shot) = with_sound();
    t.press(Key::Num3);
    t.press(Key::ArrowRight);
    t.press(Key::ArrowRight);
    t.step(vec![Event::PointerGone]);
    let mouth = egui::Id::unique(("audio_mouth", 1_u32, 1_u32));
    t.app.ctx.memory_mut(|m| m.request_focus(mouth));
    t.step(vec![]);
    t.press(Key::Enter);
    t.step(vec![]);
    // The playhead is on the mark, so its key takes it away.
    t.press(Key::Num3);
    assert_eq!(mouths(&t, shot), []);
}

/// AU16: the selected sound moved a frame at a time is one change to undo.
#[test]
fn a_sound_moved_frame_by_frame_is_one_change() {
    let (mut t, shot) = with_sound();
    t.click(&t!("audio-header-hint"));
    for (key, frame) in [
        (Key::ArrowRight, 2),
        (Key::ArrowRight, 3),
        (Key::ArrowLeft, 2),
    ] {
        t.shortcut(key, Modifiers::ALT);
        assert_eq!(clip(&t, shot).frame, frame);
    }
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(clip(&t, shot).frame, 1);
    t.ok();
}

/// AU3, AU18: lanes, the reference video's among them, and characters'
/// bands are dragged into another order by their headers, each as one change
/// (AU14), unless Escape cancels it (AU16).
#[test]
fn lanes_and_bands_are_dragged_into_another_order() {
    let (mut t, shot) = with_sound();
    let staged = t.dir.path().join("staged");
    fs::write(&staged, brick_audio::wav(48_000, 1, &[9_000; 4_800])).unwrap();
    t.edit()
        .add_audio_clip(shot, &staged, "hum.wav", 1)
        .unwrap();
    fs::write(&staged, b"video").unwrap();
    t.edit().set_reference(shot, &staged, "walk.mp4").unwrap();
    t.step(vec![]);
    t.step(vec![]);
    // The video cannot be read, which does not matter here.
    t.app.errors.clear();
    let lanes = |t: &TestApp| -> Vec<String> {
        let audio = t.project().shot(shot).unwrap().audio();
        (audio.lanes().into_iter())
            .map(|lane| lane.unwrap_or("video").to_owned())
            .collect()
    };
    let hint = t!("audio-header-hint");
    assert_eq!(lanes(&t), ["video", "line.wav", "hum.wav"]);
    t.drag_header(&hint, (0, 2), true);
    assert_eq!(lanes(&t), ["video", "line.wav", "hum.wav"]);
    t.drag_header(&hint, (0, 2), false);
    assert_eq!(lanes(&t), ["line.wav", "hum.wav", "video"]);
    t.drag_header(&hint, (1, 0), false);
    assert_eq!(lanes(&t), ["hum.wav", "line.wav", "video"]);
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(lanes(&t), ["line.wav", "hum.wav", "video"]);
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(lanes(&t), ["video", "line.wav", "hum.wav"]);

    t.press(Key::Num3);
    t.click(&t!("audio-add-character"));
    t.press(Key::Enter);
    let ids = |t: &TestApp| -> Vec<u32> { characters(t, shot).iter().map(|c| c.id).collect() };
    let before = ids(&t);
    let band = |t: &TestApp, number: usize| {
        let name = t!("audio-character", number = number);
        let header = t.drawn.iter().find(|w| w.name == name && w.on.is_some());
        header.unwrap().rect.center()
    };
    t.step(vec![]);
    let points = (band(&t, 2), band(&t, 1));
    t.drag(points, false);
    assert_eq!(ids(&t), [before[1], before[0]]);
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(ids(&t), before);
}

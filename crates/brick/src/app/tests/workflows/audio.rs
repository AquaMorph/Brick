//! The Audio tab as it is used, with sounds in the shot.

use super::*;
use brick_project::{Clip, Reference};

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

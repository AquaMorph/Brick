use super::*;
use crate::animation::{AnimationTab, Beside};
use crate::notes_panel::NotesPanel;
use brick_project::{Character, Mouth, MouthMark};

fn at(playhead: usize) -> LaneTimeline {
    let mut timeline = LaneTimeline::new(HEADER_WIDTH);
    timeline.playhead = playhead;
    timeline
}

#[test]
fn sounds_cover_whole_frames() {
    // 24 fps: 2000 frames at 48 kHz each.
    assert_eq!(frames_of(2000, 24), 1);
    assert_eq!(frames_of(2001, 24), 2);
    assert_eq!(frames_of(0, 24), 0);
    assert_eq!(frames_of(48_000, 12), 12);
}

fn span(end: usize) -> Span {
    Span {
        end,
        ..Span::default()
    }
}

#[test]
fn playback_runs_from_the_playhead_to_the_end() {
    let mut tab = AudioTab {
        timeline: at(10),
        ..AudioTab::default()
    };
    tab.play_stop(30);
    let cue = tab.cue().unwrap();
    assert_eq!((cue.from, cue.frames, cue.looping), (10, 20, false));
    tab.play_stop(30);
    assert!(tab.cue().is_none());
    // Nothing to play without audio.
    tab.play_stop(0);
    assert!(tab.cue().is_none());
}

#[test]
fn playback_from_the_end_starts_over() {
    for playhead in [29, 30, 45] {
        let mut tab = AudioTab {
            timeline: at(playhead),
            ..AudioTab::default()
        };
        tab.play_stop(30);
        let cue = tab.cue().unwrap();
        assert_eq!((cue.from, cue.frames), (0, 30));
        assert_eq!(tab.timeline.playhead, 0);
    }
}

#[test]
fn stepping_hears_each_frame() {
    let mut tab = AudioTab {
        timeline: at(5),
        ..AudioTab::default()
    };
    tab.run(Command::AudioNext, span(30));
    assert_eq!(tab.timeline.playhead, 6);
    let cue = tab.cue().unwrap();
    assert_eq!((cue.from, cue.frames, cue.looping), (6, 1, false));
    // The frame is heard from its start, however late the output opens.
    assert_eq!(cue.started.elapsed(), Duration::ZERO);
    tab.run(Command::AudioPrevious, span(30));
    tab.run(Command::AudioPrevious, span(30));
    assert_eq!(tab.cue().unwrap().from, 4);
    tab.run(Command::AudioLast, span(30));
    assert_eq!(tab.timeline.playhead, 29);
    // Stepping on stops at the end of what the timeline shows.
    tab.run(Command::AudioNext, span(30));
    assert_eq!(tab.timeline.playhead, 29);
    let longer = Span {
        take: 40,
        ..span(30)
    };
    tab.run(Command::AudioNext, longer);
    assert_eq!(tab.timeline.playhead, 30);
    tab.run(Command::AudioFirst, span(30));
    assert_eq!(tab.timeline.playhead, 0);
    tab.run(Command::AudioPrevious, span(30));
    assert_eq!(tab.timeline.playhead, 0);
}

#[test]
fn stepping_stops_playback_but_going_to_the_start_plays_on() {
    let mut tab = AudioTab {
        timeline: at(10),
        ..AudioTab::default()
    };
    tab.play_stop(30);
    tab.run(Command::AudioFirst, span(30));
    let cue = tab.cue().unwrap();
    assert_eq!((cue.from, cue.frames), (0, 30));
    tab.run(Command::AudioNext, span(30));
    assert!(tab.timeline.playing.is_none());
    assert_eq!(tab.cue().unwrap().frames, 1);
}

#[test]
fn scrubbing_ends_after_a_while() {
    let mut tab = AudioTab::default();
    tab.hear(3);
    assert!(tab.cue().is_some());
    tab.scrub = Some((3, Instant::now().checked_sub(SCRUB_HOLD).unwrap()));
    assert!(tab.cue().is_none());
}

#[test]
fn scrubbing_can_be_kept_silent() {
    let mut tab = AudioTab::default();
    tab.set_scrub_audio(false);
    tab.run(Command::AudioNext, span(30));
    assert_eq!(tab.timeline.playhead, 1);
    assert!(tab.cue().is_none());
    // Playback is still heard.
    tab.play_stop(30);
    assert!(tab.cue().is_some());
}

fn with_clip(volume: u16) -> ShotAudio {
    ShotAudio {
        reference: None,
        clips: vec![Clip {
            file: "line.wav".into(),
            frame: 1,
            volume,
            heard: true,
        }],
        characters: Vec::new(),
    }
}

fn mark(frame: u32, mouth: Mouth) -> MouthMark {
    MouthMark { frame, mouth }
}

/// AU18: a mouth is marked in its place, over another on its frame, and
/// marking it again takes it away.
#[test]
fn marking_a_mouth_again_takes_it_away() {
    let marks = [mark(3, Mouth::Mbp), mark(8, Mouth::O)];
    assert_eq!(
        toggled(&marks, 5, Mouth::E),
        [mark(3, Mouth::Mbp), mark(5, Mouth::E), mark(8, Mouth::O)]
    );
    assert_eq!(
        toggled(&marks, 8, Mouth::Rest),
        [mark(3, Mouth::Mbp), mark(8, Mouth::Rest)]
    );
    assert_eq!(toggled(&marks, 8, Mouth::O), [mark(3, Mouth::Mbp)]);
    // On a frame it is only held on, it is marked anew.
    assert_eq!(toggled(&marks, 9, Mouth::O).len(), 3);
}

#[test]
fn a_dragged_mouth_takes_the_place_of_one_it_lands_on() {
    let marks = [mark(3, Mouth::Mbp), mark(8, Mouth::O)];
    assert_eq!(
        moved(&marks, 3, 12),
        [mark(8, Mouth::O), mark(12, Mouth::Mbp)]
    );
    assert_eq!(moved(&marks, 3, 8), [mark(8, Mouth::Mbp)]);
    assert_eq!(moved(&marks, 3, 3), marks);
    assert_eq!(moved(&marks, 4, 6), marks);
}

/// AU18: each character's mouths are their own.
#[test]
fn characters_are_marked_apart() {
    let mut all: Vec<Character> = Vec::new();
    let marked = |character, frame, mouth| CharacterChange::Mark {
        character,
        frame,
        mouth,
    };
    // The first is added with their first mouth.
    assert_eq!(marked(None, 3, Mouth::O).apply(&mut all), Some(1));
    assert_eq!(CharacterChange::Add.apply(&mut all), Some(2));
    assert_ne!(all[0].name, all[1].name);
    // Another marked before the tab knows of them is theirs too, and one
    // past the last frame adds nobody.
    let mut first = Vec::new();
    let past = brick_project::LAST_MOUTH_FRAME + 1;
    assert_eq!(marked(None, past, Mouth::O).apply(&mut first), None);
    assert!(first.is_empty());
    assert_eq!(marked(None, 1, Mouth::O).apply(&mut first), Some(1));
    assert_eq!(marked(None, 2, Mouth::E).apply(&mut first), None);
    assert_eq!(first[0].mouths, [mark(1, Mouth::O), mark(2, Mouth::E)]);
    assert_eq!(marked(Some(2), 3, Mouth::E).apply(&mut all), None);
    assert_eq!(all[0].mouths, [mark(3, Mouth::O)]);
    assert_eq!(all[1].mouths, [mark(3, Mouth::E)]);
    let before = all.clone();
    let rename = |name: &str| CharacterChange::Rename {
        character: 2,
        name: name.into(),
    };
    rename("  ").apply(&mut all);
    assert_eq!(all, before, "an emptied name is kept");
    rename(" Buddy ").apply(&mut all);
    assert_eq!(all[1].name, "Buddy");
    assert_eq!(changed_character(&before, &all), Some((2, None)));
    CharacterChange::Remove(1).apply(&mut all);
    assert_eq!(all.len(), 1);
    assert_eq!(changed_character(&before[..1], &[]), Some((1, Some(3))));
    assert_eq!(changed_character(&all, &all), None);
}

#[test]
fn a_change_of_mouths_is_found_where_it_is() {
    let marks = [mark(3, Mouth::Mbp), mark(8, Mouth::O)];
    assert_eq!(first_difference(&marks, &marks), None);
    assert_eq!(first_difference(&marks[..1], &marks), Some(8));
    assert_eq!(first_difference(&marks, &moved(&marks, 8, 5)), Some(5));
    assert_eq!(
        first_difference(&marks, &toggled(&marks, 8, Mouth::E)),
        Some(8)
    );
}

#[test]
fn held_settings_show_until_saved() {
    let saved = with_clip(100);
    let mut tab = AudioTab {
        held: Some(Selection::Clip(Clip {
            frame: 9,
            ..with_clip(150).clips[0].clone()
        })),
        ..AudioTab::default()
    };
    let shown = tab.holding(&saved);
    assert_eq!((shown.clips[0].frame, shown.clips[0].volume), (9, 150));
    assert!(tab.held.is_some());
    // Gone from the shot, as by undoing its adding, they are dropped.
    assert_eq!(tab.holding(&ShotAudio::default()), ShotAudio::default());
    assert!(tab.held.is_none());
    let reference = Reference {
        file: "walk.mp4".into(),
        frame: 1,
        audio: true,
        volume: 100,
        lane: 0,
    };
    tab.held = Some(Selection::Reference(Reference {
        file: "run.mp4".into(),
        ..reference.clone()
    }));
    let saved = ShotAudio {
        reference: Some(reference),
        ..ShotAudio::default()
    };
    // A video replaced since is not given the settings.
    assert_eq!(tab.holding(&saved), saved);
    assert!(tab.held.is_none());
}

#[test]
fn undoing_selects_what_changed() {
    let reference = Reference {
        file: "walk.mp4".into(),
        frame: 1,
        audio: true,
        volume: 100,
        lane: 0,
    };
    let mut moved = with_clip(100);
    moved.reference = Some(reference.clone());
    let mut before = moved.clone();
    before.clips[0].frame = 5;
    assert_eq!(
        changed(&moved, &before),
        Some(Item::Clip("line.wav".into()))
    );
    before.reference = Some(Reference {
        audio: false,
        ..reference
    });
    assert_eq!(changed(&moved, &before), Some(Item::Reference));
    // Nothing to select once it is gone.
    assert_eq!(changed(&moved, &ShotAudio::default()), None);
    // A lane moved under the others, and nothing else.
    let mut below = moved.clone();
    below.reference.as_mut().unwrap().lane = 1;
    assert_eq!(changed(&moved, &below), None);
    assert!(moved_lane(&moved, &below).is_some());
    assert_eq!(moved_lane(&moved, &moved), None);
    assert_eq!(moved_lane(&moved, &ShotAudio::default()), None);
}

#[test]
fn a_removed_sound_comes_back_on_undo_and_goes_again_on_redo() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = Project::create(
        &dir.path().join("p"),
        "P",
        brick_project::FrameRate::default(),
    )
    .unwrap();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let take = project.add_take(shot).unwrap();
    project.set_active(Some(take)).unwrap();
    let staged = project.import_dir().join("line.wav");
    std::fs::create_dir_all(project.import_dir()).unwrap();
    std::fs::write(&staged, audio::wav(audio::RATE, 1, &[9000; 4800])).unwrap();
    project
        .add_audio_clip(shot, &staged, "line.wav", 5)
        .unwrap();
    let file = project.audio_path(shot, "line.wav");
    assert!(file.exists());

    let ctx = egui::Context::default();
    let mut media = Media::new(&ctx);
    let mut tab = AudioTab::default();
    // Draws the tab once with `commands` given, as the shortcuts and the
    // transport bar's buttons give them.
    let mut frame = |tab: &mut AudioTab, project: &mut Project, commands: &[Command]| {
        tab.commands.extend_from_slice(commands);
        let mut errors = Vec::new();
        crate::ui_test::run(&ctx, egui::RawInput::default(), |ui| {
            tab.ui(
                ui,
                project,
                &mut media,
                &mut Beside::new(
                    &mut AnimationTab::default(),
                    &mut 400,
                    &mut NotesPanel::default(),
                ),
                &mut errors,
                &mut Remembered::default(),
            );
        });
        assert!(errors.is_empty(), "{errors:?}");
    };
    let clips = |project: &Project| project.shot(shot).unwrap().audio().clips.len();
    frame(&mut tab, &mut project, &[]);
    tab.selected = Some(Item::Clip("line.wav".into()));
    frame(&mut tab, &mut project, &[Command::AudioRemove]);
    assert_eq!(clips(&project), 0);
    // In the trash (P8).
    assert!(!file.exists());

    frame(&mut tab, &mut project, &[Command::AudioUndo]);
    assert_eq!(clips(&project), 1);
    assert!(file.exists());
    // Selected again, on the frame it was on.
    assert_eq!(tab.selected, Some(Item::Clip("line.wav".into())));
    assert_eq!(project.shot(shot).unwrap().audio().clips[0].frame, 5);

    frame(&mut tab, &mut project, &[Command::AudioRedo]);
    assert_eq!(clips(&project), 0);
    assert!(!file.exists());
    // Each undo brings back what the redo before it trashed.
    frame(&mut tab, &mut project, &[Command::AudioUndo]);
    assert_eq!(clips(&project), 1);
    assert!(file.exists());
}

#[test]
fn dropped_files_are_sorted_by_what_they_are() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("takes.wav");
    std::fs::create_dir(&folder).unwrap();
    let paths: Vec<PathBuf> = ["line.WAV", "song.m4a", "walk.MOV", "notes.txt", "readme"]
        .into_iter()
        .map(PathBuf::from)
        .chain([folder.clone()])
        .collect();
    assert_eq!(
        Drops::sort(paths),
        Drops {
            audio: vec!["line.WAV".into(), "song.m4a".into()],
            videos: vec!["walk.MOV".into()],
            // A folder is never added, whatever its name.
            other: vec!["notes.txt".into(), "readme".into(), folder],
        }
    );
}

#[test]
fn the_audio_ends_where_the_furthest_sound_does() {
    let clip = |name: &str| Item::Clip(name.into());
    let lanes = vec![
        (clip("a.wav"), 1, Some(24)),
        // Starting before the shot, only its later part counts.
        (clip("b.wav"), -10, Some(30)),
        // Not read yet.
        (clip("c.wav"), 1, None),
        // Over before the shot starts.
        (clip("d.wav"), -40, Some(10)),
    ];
    assert_eq!(sounds_end(&lanes), 24);
    let mut later = lanes.clone();
    later.push((Item::Reference, 21, Some(12)));
    assert_eq!(sounds_end(&later), 32);
    assert_eq!(sounds_end(&[]), 0);
}

#[test]
fn a_muted_soloed_sound_still_plays_the_whole_audio() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("p");
    let mut project = Project::create(&root, "P", brick_project::FrameRate::default()).unwrap();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let take = project.add_take(shot).unwrap();
    project.set_active(Some(take)).unwrap();
    for (name, seconds, frame) in [("a.wav", 1.0, 1), ("b.wav", 3.0, 1)] {
        let len = (f64::from(audio::RATE) * seconds) as usize;
        let dir = project.import_dir().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let staged = dir.join(name);
        std::fs::write(&staged, audio::wav(audio::RATE, 1, &vec![9000; len])).unwrap();
        project.add_audio_clip(shot, &staged, name, frame).unwrap();
    }
    let ctx = egui::Context::default();
    let mut media = Media::new(&ctx);
    let mut tab = AudioTab::default();
    let mut errors = Vec::new();
    let mut frame = |tab: &mut AudioTab, media: &mut Media, project: &mut Project| {
        for _ in 0..3 {
            media.update(&ctx, project, &mut errors);
            crate::ui_test::run(&ctx, egui::RawInput::default(), |ui| {
                tab.ui(
                    ui,
                    project,
                    media,
                    &mut Beside::new(
                        &mut AnimationTab::default(),
                        &mut 400,
                        &mut NotesPanel::default(),
                    ),
                    &mut errors,
                    &mut Remembered::default(),
                );
            });
        }
    };
    // Only reading the files is waited for: the mix follows the tab at once.
    let started = Instant::now();
    while media.mix().sources.len() < 2 {
        assert!(started.elapsed() < Duration::from_secs(10), "never read");
        std::thread::sleep(Duration::from_millis(5));
        frame(&mut tab, &mut media, &mut project);
    }
    assert_eq!(media.mix().end(), u64::from(audio::RATE) * 3);
    // Soloing the short one mixes only it (AU15).
    tab.solo = vec![Item::Clip("a.wav".into())];
    frame(&mut tab, &mut media, &mut project);
    assert_eq!(media.mix().end(), u64::from(audio::RATE));
    // Muted too, nothing is heard, yet the tab plays to the end of
    // the furthest sound, never stopped by silence (AU12).
    let mut clip = project.shot(shot).unwrap().audio().clips[0].clone();
    clip.heard = false;
    project.set_audio_clip(shot, clip).unwrap();
    frame(&mut tab, &mut media, &mut project);
    assert!(media.mix().is_empty());
    tab.commands.push(Command::PlayAudio);
    frame(&mut tab, &mut media, &mut project);
    let cue = tab.cue().expect("plays");
    assert_eq!(cue.frames, 72);
}

#[test]
fn shortcuts_edit_the_selected_sound() {
    let audio = with_clip(100);
    let clip = || Item::Clip("line.wav".into());
    let mut tab = AudioTab::default();
    let mut changes = Vec::new();
    // Nothing selected, nothing changes.
    tab.edit_selected(Command::AudioLater, &audio, &mut changes);
    assert!(changes.is_empty());
    tab.selected = Some(clip());
    tab.edit_selected(Command::AudioLater, &audio, &mut changes);
    tab.edit_selected(Command::AudioEarlier, &audio, &mut changes);
    tab.edit_selected(Command::AudioRemove, &audio, &mut changes);
    assert!(matches!(&changes[0], Change::Clip(c) if c.frame == 2));
    assert!(matches!(&changes[1], Change::Clip(c) if c.frame == 0));
    assert!(matches!(&changes[2], Change::RemoveClip(f) if f == "line.wav"));
    // Escape cancels a drag first, and deselects after.
    tab.drag = Some(Drag {
        item: clip(),
        from: 1,
        origin: 0.0,
        to: 9,
    });
    tab.edit_selected(Command::AudioDeselect, &audio, &mut changes);
    assert!(tab.drag.is_none());
    assert_eq!(tab.selected, Some(clip()));
    tab.edit_selected(Command::AudioDeselect, &audio, &mut changes);
    assert_eq!(tab.selected, None);
    assert_eq!(changes.len(), 3);
}

#[test]
fn moving_a_sound_takes_alt_with_the_arrow() {
    let keymap = keymap::Keymap::default();
    let audio = |command: Command| command.group() == Group::Audio;
    let left = egui::Key::ArrowLeft;
    assert_eq!(
        keymap.find(keymap::Shortcut::key(left), audio),
        Some(Command::AudioPrevious)
    );
    assert_eq!(
        keymap.find(keymap::Shortcut::key(left).with_alt(), audio),
        Some(Command::AudioEarlier)
    );
    assert!(Command::AudioLater.repeats());
}

#[test]
fn the_preview_takes_the_details_width_and_the_videos_shape() {
    // Wide video: as tall as its shape makes it.
    assert_eq!(
        preview_size(320.0, 16.0 / 9.0, 400.0),
        Vec2::new(320.0, 180.0)
    );
    // Upright video: kept to the share of the height it may take.
    assert_eq!(
        preview_size(320.0, 9.0 / 16.0, 300.0),
        Vec2::new(320.0, 300.0)
    );
    // A picture not read yet is taken as wide.
    assert_eq!(preview_size(320.0, f32::NAN, 400.0).y, 180.0);
}

#[test]
fn typed_volumes_read_back() {
    assert_eq!(lanes::parse_percent("80%"), Some(80.0));
    assert_eq!(lanes::parse_percent(" 150 "), Some(150.0));
    assert_eq!(lanes::parse_percent("-50"), Some(0.0));
    assert_eq!(lanes::parse_percent("-50%"), Some(0.0));
    assert_eq!(lanes::parse_percent("loud"), None);
}

/// EX9: nothing is dropped into the project while an export reads it.
#[test]
fn nothing_is_dropped_on_a_disabled_tab() {
    #[derive(Debug)]
    struct Dropped;

    impl egui::DroppedFile for Dropped {
        fn path(&self) -> &Path {
            Path::new("/a.wav")
        }

        fn bytes(&self) -> Result<Vec<u8>, String> {
            unreachable!()
        }
    }

    let input = egui::RawInput {
        dropped_files: vec![std::sync::Arc::new(Dropped)],
        ..Default::default()
    };
    crate::ui_test::run(&egui::Context::default(), input, |ui| {
        assert_eq!(dropped_files(ui).len(), 1);
        ui.disable();
        assert!(dropped_files(ui).is_empty());
    });
}

/// AU2, AU4: audio dropped on the tab starts where the playhead is, and
/// what cannot be used is said without losing the rest.
#[test]
fn dropped_files_are_added_or_said_not_to_be() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = Project::create(
        &dir.path().join("Film"),
        "Film",
        brick_project::FrameRate::default(),
    )
    .unwrap();
    let scene = project.add_scene("Scene").unwrap();
    let id = project.add_shot(scene, "Shot").unwrap();
    let key = project.shot(id).unwrap().key();
    let file = |name: &str| {
        let path = dir.path().join(name);
        std::fs::write(&path, brick_audio::wav(48_000, 1, &[9_000; 4_800])).unwrap();
        path
    };
    let ctx = egui::Context::default();
    let mut tab = AudioTab {
        timeline: at(11),
        ..AudioTab::default()
    };
    let mut media = Media::new(&ctx);
    let mut errors = Vec::new();
    let dropped = vec![
        file("one.wav"),
        file("two.wav"),
        file("a.mp4"),
        file("b.mov"),
        file("notes.txt"),
    ];
    tab.take_drops(dropped, &project, &mut media, key, &mut errors);
    assert_eq!(
        errors,
        [
            t!("error-drop-not-audio", file = "notes.txt"),
            t!("error-drop-videos")
        ]
    );
    assert_eq!(tab.selected, None);
    assert_eq!(media.importing(key), 2);
    let started = Instant::now();
    while media.importing(key) > 0 {
        assert!(started.elapsed().as_secs() < 10, "{errors:?}");
        media.update(&ctx, &mut project, &mut errors);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let mut added: Vec<_> = (project.shot(id).unwrap().audio().clips.iter())
        .map(|clip| (clip.file.as_str(), clip.frame))
        .collect();
    added.sort_unstable();
    assert_eq!(added, [("one.wav", 12), ("two.wav", 12)]);
    assert_eq!(errors.len(), 2, "{errors:?}");
}

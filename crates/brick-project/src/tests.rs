use std::fs;
use std::sync::atomic::AtomicBool;

use super::*;
use crate::guides::AspectGuide;
use brick_camera::Original;

fn new_project() -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let project = Project::create(&dir.path().join("Film"), "Film", FrameRate::default()).unwrap();
    (dir, project)
}

fn dirs(path: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(path)
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.file_type().unwrap().is_dir())
        .map(|e| e.file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// What a finished change must never leave under `root`: a config file
/// written part way, a directory part way through a rename, or a discarded
/// copy.
fn leftovers(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![root.to_owned()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let name = path.file_name().unwrap().to_string_lossy();
            if name.ends_with(".tmp") || name.ends_with(".moving") || disk::is_discard(&entry) {
                found.push(path.clone());
            }
            if path.is_dir() {
                stack.push(path);
            }
        }
    }
    found
}

/// Makes every write of the config file at `path` fail until the returned
/// directory is removed: it stands where the file is written first.
fn block_writes(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap().to_owned();
    name.push(".tmp");
    let blocker = path.with_file_name(name);
    fs::create_dir(&blocker).unwrap();
    blocker
}

#[test]
fn hierarchy_round_trips_through_disk() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("Scene One").unwrap();
    project.set_scene_notes(scene, "Opening").unwrap();
    let shot = project.add_shot(scene, "Wide").unwrap();
    project.set_shot_notes(shot, "Dolly in").unwrap();
    let take = project.add_take(shot).unwrap();
    project.set_take_notes(take, "Good").unwrap();
    project.set_chosen_take(shot, Some(take.take)).unwrap();
    project.set_active(Some(take)).unwrap();

    let root = project.root().to_owned();
    assert!(
        root.join("0001_SCENE_ONE/0001_WIDE/0001_TAKE/take.conf")
            .is_file()
    );
    assert_eq!(leftovers(&root), Vec::<PathBuf>::new());

    drop(project);
    let reopened = Project::open(&root).unwrap();
    assert_eq!(reopened.name(), "Film");
    assert_eq!(reopened.frame_rate().fps(), 24);
    assert_eq!(reopened.scenes()[0].name(), "Scene One");
    assert_eq!(reopened.scenes()[0].notes(), "Opening");
    let shot = reopened.shot(shot).unwrap();
    assert_eq!(shot.name(), "Wide");
    assert_eq!(shot.notes(), "Dolly in");
    assert_eq!(shot.chosen_take(), Some(1));
    assert_eq!(reopened.take(take).unwrap().notes(), "Good");
    assert_eq!(reopened.active(), Some(take));
}

#[test]
fn frame_rate_change_is_saved_and_leaves_frames_alone() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let take = project.add_take(shot).unwrap();
    let frames = project.take(take).unwrap().frames().to_vec();
    assert_eq!(project.frame_rate().fps(), 24);

    let rate = FrameRate::try_from(12).unwrap();
    project.set_frame_rate(rate).unwrap();
    assert_eq!(project.frame_rate(), rate);
    let root = project.root().to_owned();
    drop(project);

    let reopened = Project::open(&root).unwrap();
    assert_eq!(reopened.frame_rate(), rate);
    assert_eq!(reopened.take(take).unwrap().frames(), frames.as_slice());
}

#[test]
fn guides_are_saved_with_the_project() {
    let (_dir, mut project) = new_project();
    assert_eq!(project.guides(), Guides::default());
    let guides = Guides {
        shown: true,
        aspect: Some(AspectGuide::SixteenNine),
        thirds: false,
        safe: true,
        ..Guides::default()
    };
    project.set_guides(guides).unwrap();
    let root = project.root().to_owned();
    let conf = std::fs::read_to_string(root.join("project.conf")).unwrap();
    assert!(conf.contains("[guides]"), "{conf}");
    assert!(conf.contains("aspect = \"16:9\""), "{conf}");

    drop(project);
    let mut reopened = Project::open(&root).unwrap();
    assert_eq!(reopened.guides(), guides);
    reopened
        .set_guides(Guides {
            aspect: None,
            shade: 1.5,
            ..guides
        })
        .unwrap();
    assert_eq!(reopened.guides().shade, 1.0);
    drop(reopened);
    let reopened = Project::open(&root).unwrap();
    assert_eq!(reopened.guides().aspect, None);
    // The bars keep their shade without a guide, for the next one picked.
    assert_eq!(reopened.guides().shade, 1.0);
    assert!(reopened.guides().safe);
}

#[test]
fn create_refuses_existing_project() {
    let (_dir, project) = new_project();
    assert!(Project::create(project.root(), "Again", FrameRate::default()).is_err());
}

#[test]
fn unsupported_frame_rate_is_rejected() {
    assert!(FrameRate::try_from(25).is_err());
    assert_eq!(FrameRate::try_from(24).unwrap().fps(), 24);
}

#[test]
fn rename_and_reorder_rename_directories() {
    let (_dir, mut project) = new_project();
    project.add_scene("A").unwrap();
    let b = project.add_scene("B").unwrap();
    let shot = project.add_shot(b, "Close").unwrap();
    let take = project.add_take(shot).unwrap();
    project.set_active(Some(take)).unwrap();

    project.move_scene(b, 0).unwrap();
    assert_eq!(dirs(project.root()), ["0001_B", "0002_A"]);
    assert_eq!(project.active().unwrap().scene, 0);

    project.rename_scene(0, "Big b").unwrap();
    assert_eq!(dirs(project.root()), ["0001_BIG_B", "0002_A"]);
    assert!(
        project
            .root()
            .join("0001_BIG_B/0001_CLOSE/0001_TAKE")
            .is_dir()
    );

    let root = project.root().to_owned();
    assert_eq!(leftovers(&root), Vec::<PathBuf>::new());
    drop(project);
    let reopened = Project::open(&root).unwrap();
    assert_eq!(reopened.scenes()[0].name(), "Big b");
    assert_eq!(reopened.active().unwrap().scene, 0);
}

#[test]
fn shots_reorder_within_their_scene() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("S").unwrap();
    project.add_shot(scene, "One").unwrap();
    let two = project.add_shot(scene, "Two").unwrap();
    project.add_shot(scene, "Three").unwrap();

    project.move_shot(two, 2).unwrap();
    let names: Vec<_> = project.scenes()[0].shots().iter().map(Shot::name).collect();
    assert_eq!(names, ["One", "Three", "Two"]);
    assert_eq!(
        dirs(&project.root().join("0001_S")),
        ["0001_ONE", "0002_THREE", "0003_TWO"]
    );
}

#[test]
fn removing_moves_to_trash_and_renumbers() {
    let (_dir, mut project) = new_project();
    let a = project.add_scene("A").unwrap();
    project.add_scene("B").unwrap();
    let shot = project.add_shot(a, "Wide").unwrap();
    let take = project.add_take(shot).unwrap();
    project.set_active(Some(take)).unwrap();

    project.remove_scene(a).unwrap();
    assert_eq!(project.active(), None);
    assert_eq!(dirs(project.root()), [".trash", "0001_B"]);

    let trash = project.root().join(disk::TRASH_DIR);
    let batch = fs::read_dir(&trash)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert!(batch.join("0001_A/0001_WIDE/0001_TAKE/take.conf").is_file());
}

#[test]
fn take_numbers_are_never_reused() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("S").unwrap();
    let shot = project.add_shot(scene, "Wide").unwrap();
    project.add_take(shot).unwrap();
    let second = project.add_take(shot).unwrap();
    project.set_chosen_take(shot, Some(second.take)).unwrap();

    project.remove_take(second).unwrap();
    assert_eq!(project.shot(shot).unwrap().chosen_take(), None);

    let third = project.add_take(shot).unwrap();
    assert_eq!(third.take, 3);

    let root = project.root().to_owned();
    drop(project);
    let reopened = Project::open(&root).unwrap();
    let numbers: Vec<_> = reopened
        .shot(shot)
        .unwrap()
        .takes()
        .iter()
        .map(Take::number)
        .collect();
    assert_eq!(numbers, [1, 3]);
}

#[test]
fn open_repairs_interrupted_rename() {
    let (_dir, mut project) = new_project();
    project.add_scene("A").unwrap();
    project.add_scene("B").unwrap();
    let root = project.root().to_owned();
    // A crash after the first rename of moving B in front of A.
    fs::rename(root.join("0002_B"), root.join("0001_B.moving")).unwrap();
    drop(project);

    let reopened = Project::open(&root).unwrap();
    let names: Vec<_> = reopened.scenes().iter().map(Scene::name).collect();
    assert_eq!(names, ["A", "B"]);
    assert_eq!(dirs(&root), ["0001_A", "0002_B"]);
}

#[test]
fn open_finishes_staged_scene_and_shot_renames() {
    let (_dir, project, take) = new_take();
    let root = project.root().to_owned();
    drop(project);
    let scene = root.join("0001_SCENE");
    fs::rename(scene.join("0001_SHOT"), scene.join("0001_SHOT.moving")).unwrap();
    fs::rename(&scene, root.join("0001_SCENE.moving")).unwrap();

    let reopened = Project::open(&root).unwrap();
    assert!(reopened.take(take).is_some());
    assert!(scene.join("0001_SHOT/0001_TAKE/take.conf").is_file());
    assert!(leftovers(&root).is_empty());
}

#[test]
fn recovery_preserves_both_scenes_when_a_temporary_name_is_taken() {
    let (_dir, mut project) = new_project();
    for name in ["B", "C", "A", "B"] {
        let index = project.add_scene(name).unwrap();
        project.set_scene_notes(index, &index.to_string()).unwrap();
    }
    let root = project.root().to_owned();
    drop(project);
    // The first two steps of moving A and the second B to the front.
    fs::rename(root.join("0003_A"), root.join("0001_A.moving")).unwrap();
    fs::rename(root.join("0004_B"), root.join("0002_B.moving")).unwrap();
    let reopened = Project::open(&root).unwrap();
    let notes: Vec<_> = reopened.scenes().iter().map(Scene::notes).collect();
    assert_eq!(notes, ["2", "0", "3", "1"]);
    assert!(leftovers(&root).is_empty());
}

#[test]
fn a_take_deleted_by_hand_is_no_longer_chosen_or_active() {
    let (_dir, mut project, take) = new_take();
    project
        .set_chosen_take(take.shot_id(), Some(take.take))
        .unwrap();
    project.set_active(Some(take)).unwrap();
    let root = project.root().to_owned();
    drop(project);
    fs::remove_dir_all(root.join("0001_SCENE/0001_SHOT/0001_TAKE")).unwrap();

    let reopened = Project::open(&root).unwrap();
    let shot = reopened.shot(take.shot_id()).unwrap();
    assert!(shot.takes().is_empty());
    assert_eq!(shot.chosen_take(), None);
    assert_eq!(reopened.active(), None);
}

#[test]
fn names_are_validated() {
    let (_dir, mut project) = new_project();
    assert!(project.add_scene("   ").is_err());
    assert!(project.add_scene(&"x".repeat(MAX_NAME_LEN + 1)).is_err());
    assert_eq!(project.scenes().len(), 0);
    // The longest name allowed is kept whole, counted in characters rather
    // than bytes.
    for longest in ["x".repeat(MAX_NAME_LEN), "é".repeat(MAX_NAME_LEN)] {
        let scene = project.add_scene(&longest).unwrap();
        assert_eq!(project.scenes()[scene].name(), longest);
    }
}

#[test]
fn index_helpers() {
    assert_eq!(moved_index(0, 0, 2), 2);
    assert_eq!(moved_index(1, 0, 2), 0);
    assert_eq!(moved_index(2, 0, 2), 1);
    assert_eq!(moved_index(3, 0, 2), 3);
    assert_eq!(moved_index(0, 2, 0), 1);
    assert_eq!(removed_index(1, 1), None);
    assert_eq!(removed_index(2, 1), Some(1));
}

#[test]
fn an_open_project_cannot_be_opened_again() {
    let (_dir, project) = new_project();
    let root = project.root().to_owned();
    assert!(Project::open(&root).is_err());
    drop(project);
    assert!(Project::open(&root).is_ok());
}

#[test]
fn project_dir_names_replace_unsafe_characters() {
    assert_eq!(project_dir_name(" My Film: Part 2 "), "My_Film__Part_2");
    assert_eq!(project_dir_name("clay-test_1"), "clay-test_1");
}

#[test]
fn copy_leaves_out_the_folder_icon() {
    let (dir, project) = new_project();
    let root = project.root().to_owned();
    // Windows cannot name a file `Icon\r`, so a project there never holds
    // macOS's.
    let files: Vec<&str> = crate::folder_icon::FILES
        .into_iter()
        .filter(|file| cfg!(not(windows)) || *file != crate::folder_icon::MACOS_ICON)
        .collect();
    for file in &files {
        fs::write(root.join(file), "x").unwrap();
    }
    fs::write(root.join(".directory"), "[Dolphin]\nViewMode=1\n").unwrap();

    let dest = dir.path().join("Copy");
    copy_project(&root, &dest, "Copy", &AtomicBool::new(false)).unwrap();

    for file in &files {
        assert!(!dest.join(file).exists(), "{file:?} was copied");
        assert!(root.join(file).exists());
    }
    // The file manager's other settings for the folder go with it.
    assert!(dest.join(".directory").exists());
}

#[test]
fn copy_includes_trash_but_not_cache() {
    let (dir, mut project) = new_project();
    let a = project.add_scene("A").unwrap();
    project.add_scene("B").unwrap();
    project.remove_scene(a).unwrap();
    let root = project.root().to_owned();
    fs::create_dir(root.join(CACHE_DIR)).unwrap();
    fs::write(root.join(CACHE_DIR).join("thumb.jpg"), "x").unwrap();

    let dest = dir.path().join("Copy");
    copy_project(&root, &dest, "Copy", &AtomicBool::new(false)).unwrap();

    assert_eq!(dirs(&dest), [".trash", "0001_B"]);
    assert!(!dest.join(LOCK_FILE).exists());
    // The source is unchanged and still open.
    assert_eq!(dirs(&root), [".cache", ".trash", "0001_B"]);
    assert_eq!(project.name(), "Film");

    let copy = Project::open(&dest).unwrap();
    assert_eq!(copy.name(), "Copy");
    assert_eq!(copy.scenes()[0].name(), "B");
    // No temporary directory is left behind.
    assert_eq!(dirs(dir.path()), ["Copy", "Film"]);
}

/// Makes a file read-only, as one off a locked card or a shared drive is.
pub(crate) fn set_read_only(path: &Path) {
    let mut permissions = fs::metadata(path).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(path, permissions).unwrap();
}

#[test]
fn copy_includes_read_only_files() {
    let (dir, project) = new_project();
    let source = project.root().join("walk.mov");
    fs::write(&source, "walk").unwrap();
    set_read_only(&source);
    let before = fs::metadata(&source).unwrap().permissions();

    let dest = dir.path().join("Copy");
    copy_project(project.root(), &dest, "Copy", &AtomicBool::new(false)).unwrap();

    let copy = dest.join("walk.mov");
    assert_eq!(fs::read(&copy).unwrap(), b"walk");
    assert_eq!(fs::metadata(&source).unwrap().permissions(), before);
    let permissions = fs::metadata(&copy).unwrap().permissions();
    assert!(!permissions.readonly());
    // Only its owner can write the copy.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(permissions.mode(), before.mode() | 0o200);
    }
}

#[test]
fn copy_refuses_destinations_inside_the_source_before_creating_anything() {
    let (dir, project) = new_project();
    let root = project.root();
    for dest in [root.join("Copy"), root.join("Backups/Copy")] {
        assert!(matches!(
            copy_project(root, &dest, "Copy", &AtomicBool::new(false)),
            Err(Error::Invalid(_))
        ));
    }
    assert!(dirs(root).is_empty());
    let dest = dir.path().join("Film backups/Copy");
    copy_project(root, &dest, "Copy", &AtomicBool::new(false)).unwrap();
    assert!(Project::exists(&dest));
}

#[cfg(unix)]
#[test]
fn copy_checks_where_a_link_points() {
    let (dir, project) = new_project();
    let alias = dir.path().join("Alias");
    std::os::unix::fs::symlink(project.root(), &alias).unwrap();
    assert!(matches!(
        copy_project(
            project.root(),
            &alias.join("Copy"),
            "Copy",
            &AtomicBool::new(false)
        ),
        Err(Error::Invalid(_))
    ));
    assert!(dirs(project.root()).is_empty());
}

#[test]
fn copy_refuses_existing_destination() {
    let (dir, project) = new_project();
    let dest = dir.path().join("Taken");
    fs::create_dir(&dest).unwrap();
    fs::write(dest.join("keep"), "x").unwrap();

    assert!(copy_project(project.root(), &dest, "Taken", &AtomicBool::new(false)).is_err());
    assert!(dest.join("keep").is_file());
    assert_eq!(dirs(dir.path()), ["Film", "Taken"]);
}

fn capture(byte: u8) -> Capture {
    Capture {
        orientation: Default::default(),
        full: Original {
            extension: "cr3".into(),
            data: vec![byte; 8],
        },
        high_res: vec![byte; 4],
    }
}

/// Every kind of config file a project has, relative to it, for
/// [`project_with_every_config`].
fn every_config() -> [PathBuf; 7] {
    let shot_dir = Path::new("0001_SCENE").join("0001_SHOT");
    [
        PathBuf::from(PROJECT_CONF),
        Path::new("0001_SCENE").join(SCENE_CONF),
        shot_dir.join(SHOT_CONF),
        shot_dir.join(DRAWINGS_CONF),
        shot_dir.join(LIGHTING_CONF),
        shot_dir.join(MOCO_CONF),
        shot_dir.join("0001_TAKE").join(TAKE_CONF),
    ]
}

/// A closed project whose take holds frames 1, 1, 3, 2, and has the notes
/// "Good", as saved last.
fn project_with_every_config() -> (tempfile::TempDir, PathBuf, TakeId) {
    let (dir, mut project, take) = new_take();
    let shot = take.shot_id();
    for byte in 1..=3 {
        project
            .add_frame_now(take, 9, &capture(byte), None)
            .unwrap();
    }
    project.set_frames(take, vec![1, 1, 3, 2]).unwrap();
    project.set_take_notes(take, "Good").unwrap();
    let drawings = Drawings {
        hidden: true,
        items: Vec::new(),
    };
    project.set_drawings(shot, drawings).unwrap();
    let key = project.add_light(dmx_light("Key")).unwrap();
    let mut lighting = ShotLighting::default();
    lighting.set_key(key, lit(1, 100.0));
    project.set_lighting(shot, lighting).unwrap();
    let focus = project
        .add_axis(Axis::new(AxisKind::Focus, "Focus".into()))
        .unwrap();
    let mut moco = ShotMoco::default();
    moco.set_key(focus, moco_key(1, 40.0));
    project.set_moco(shot, moco).unwrap();
    let root = project.root().to_owned();
    (dir, root, take)
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    PathBuf::from(format!("{}{suffix}", path.display()))
}

/// What a disk, a sync service, or a slip of the hand leaves of a file.
const DAMAGE: [&[u8]; 4] = [b"this is = = not toml [", b"", &[0; 64], &[0xff, 0xfe]];

/// A damaged config file is put back as it was last saved, and what was in
/// it is kept (P21).
/// F7: a copy that is canceled leaves nothing behind.
#[test]
fn a_canceled_copy_is_removed() {
    let (dir, project) = new_project();
    let dest = dir.path().join("Copy");
    assert!(copy_project(project.root(), &dest, "Copy", &AtomicBool::new(true)).is_err());
    let left: Vec<_> = (fs::read_dir(dir.path()).unwrap().flatten())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains("Copy"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn a_damaged_config_file_is_restored_from_its_copy() {
    for file in every_config() {
        for damage in DAMAGE {
            let (_dir, root, take) = project_with_every_config();
            let path = root.join(&file);
            let saved = fs::read(&path).unwrap();
            fs::write(&path, damage).unwrap();
            let mut project = Project::open(&root).unwrap();
            let errors: Vec<String> = project.recovery_errors().map(|e| e.to_string()).collect();
            assert_eq!(errors.len(), 1, "{}: {errors:?}", file.display());
            assert!(errors[0].contains(&file.display().to_string()));
            assert_eq!(fs::read(&path).unwrap(), saved);
            assert_eq!(fs::read(with_suffix(&path, ".damaged")).unwrap(), damage);
            assert_eq!(project.take(take).unwrap().frames(), [1, 1, 3, 2]);
            drop(project);
            // Put right for good, not each time it is opened.
            let mut project = Project::open(&root).unwrap();
            assert_eq!(project.recovery_errors().count(), 0);
            assert!(leftovers(&root).is_empty());
        }
    }
}

/// With no copy to restore, the rest of the film still opens, and only what
/// the damaged file held is lost from it (P21).
#[test]
fn a_damaged_config_file_without_a_copy_costs_only_what_it_held() {
    let damage = DAMAGE[0];
    for file in every_config() {
        let (_dir, root, take) = project_with_every_config();
        let path = root.join(&file);
        fs::write(&path, damage).unwrap();
        fs::write(with_suffix(&path, ".bak"), damage).unwrap();
        if file == Path::new(PROJECT_CONF) {
            // Its frame rate cannot be guessed, so it is left as it is.
            let error = Project::open(&root).err().unwrap().to_string();
            assert!(error.contains(PROJECT_CONF), "{error}");
            assert_eq!(fs::read(&path).unwrap(), damage);
            assert!(!with_suffix(&path, ".damaged").exists());
            continue;
        }
        let mut project = Project::open(&root).unwrap();
        assert_eq!(project.recovery_errors().count(), 1, "{}", file.display());
        assert_eq!(fs::read(with_suffix(&path, ".damaged")).unwrap(), damage);
        assert_eq!(project.scenes()[0].dir, "0001_SCENE");
        assert_eq!(project.shot(take.shot_id()).unwrap().dir, "0001_SHOT");
        let frames = project.take(take).unwrap().frames().to_vec();
        if file.ends_with(TAKE_CONF) {
            assert_eq!(frames, [1, 2, 3]);
        } else {
            assert_eq!(frames, [1, 1, 3, 2]);
        }
        // Numbers are still never handed out twice (P5, DT2).
        assert_eq!(project.add_take(take.shot_id()).unwrap().take, 2);
        assert_eq!(
            project.add_frame_now(take, 9, &capture(4), None).unwrap(),
            4
        );
        drop(project);
        assert_eq!(
            Project::open(&root).unwrap().recovery_errors().count(),
            0,
            "{}",
            file.display()
        );
    }
}

/// A level whose config file is gone is not dropped from the film while its
/// copy is there, but what a user deletes to start over stays deleted.
#[test]
fn a_missing_config_file_is_restored_from_its_copy() {
    for file in every_config() {
        let (_dir, root, take) = project_with_every_config();
        let path = root.join(&file);
        fs::remove_file(&path).unwrap();
        let optional = [DRAWINGS_CONF, LIGHTING_CONF, MOCO_CONF]
            .iter()
            .any(|name| file.ends_with(name));
        assert!(Project::exists(&root));
        let mut project = Project::open(&root).unwrap();
        assert_eq!(project.recovery_errors().count(), usize::from(!optional));
        assert_eq!(path.is_file(), !optional, "{}", file.display());
        assert_eq!(project.take(take).unwrap().frames(), [1, 1, 3, 2]);
    }
}

/// A project made before copies were kept is given them when it is opened,
/// and removing what a file held removes its copy.
#[test]
fn copies_are_made_on_opening_and_removed_with_their_file() {
    let (_dir, root, take) = project_with_every_config();
    for file in every_config() {
        fs::remove_file(with_suffix(&root.join(file), ".bak")).unwrap();
    }
    let mut project = Project::open(&root).unwrap();
    for file in every_config() {
        let path = root.join(file);
        assert_eq!(
            fs::read(with_suffix(&path, ".bak")).unwrap(),
            fs::read(&path).unwrap()
        );
    }
    project
        .set_lighting(take.shot_id(), ShotLighting::default())
        .unwrap();
    let path = root.join("0001_SCENE/0001_SHOT").join(LIGHTING_CONF);
    assert!(!path.exists() && !with_suffix(&path, ".bak").exists());
}

/// A second damaged file never takes the place of the first one kept.
#[test]
fn every_damaged_file_is_kept() {
    let (_dir, root, take) = project_with_every_config();
    let path = root.join("0001_SCENE/0001_SHOT/0001_TAKE").join(TAKE_CONF);
    for text in ["first [", "second ["] {
        fs::write(&path, text).unwrap();
        assert!(Project::open(&root).unwrap().take(take).is_some());
    }
    let kept = |suffix| fs::read_to_string(with_suffix(&path, suffix)).unwrap();
    assert_eq!(kept(".damaged"), "first [");
    assert_eq!(kept(".damaged2"), "second [");
}

/// The copy says the format too, so a newer project whose file is damaged is
/// not opened and saved over by an older Brick (P20).
#[test]
fn a_damaged_project_of_a_newer_format_is_refused() {
    let (_dir, root, _) = project_with_every_config();
    let path = root.join(PROJECT_CONF);
    fs::write(&path, "[").unwrap();
    fs::write(
        with_suffix(&path, ".bak"),
        format!("format = {}\n", FORMAT + 1),
    )
    .unwrap();
    let error = Project::open(&root).err().unwrap().to_string();
    assert_eq!(error, t!("project-newer"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "[");
}

/// A take damaged in the trash can still be listed and restored (P19).
#[test]
fn a_damaged_take_comes_back_from_the_trash() {
    let (_dir, root, take) = project_with_every_config();
    let mut project = Project::open(&root).unwrap();
    project.remove_take(take).unwrap();
    let trash = root.join(disk::TRASH_DIR);
    let batch = trash.join(&dirs(&trash)[0]);
    let path = batch.join("0001_SCENE/0001_SHOT/0001_TAKE").join(TAKE_CONF);
    fs::write(&path, "[").unwrap();
    let removed = project.removed().remove(0);
    assert_eq!(removed.preview.frames, 4);
    project.restore(&removed).unwrap();
    assert_eq!(project.recovery_errors().count(), 1);
    assert_eq!(project.take(take).unwrap().frames(), [1, 1, 3, 2]);
}

/// P21, P19: a scene or shot in the trash whose config file and copy are
/// both damaged is still listed as what it is, and comes back.
#[test]
fn a_level_damaged_beyond_its_copy_comes_back_from_the_trash() {
    for scene in [true, false] {
        let (_dir, root, take) = project_with_every_config();
        let mut project = Project::open(&root).unwrap();
        let conf = if scene {
            project.remove_scene(take.scene).unwrap();
            format!("0001_SCENE/{SCENE_CONF}")
        } else {
            project.remove_shot(take.shot_id()).unwrap();
            format!("0001_SCENE/0001_SHOT/{SHOT_CONF}")
        };
        let trash = root.join(disk::TRASH_DIR);
        let conf = trash.join(&dirs(&trash)[0]).join(conf);
        fs::write(&conf, "[").unwrap();
        fs::write(format!("{}.bak", conf.display()), "[").unwrap();
        let removed = project.removed().remove(0);
        assert_eq!(scene, matches!(removed.kind, RemovedKind::Scene { .. }));
        assert_eq!(removed.preview.frames, 4);
        project.restore(&removed).unwrap();
        assert_eq!(project.take(take).unwrap().frames(), [1, 1, 3, 2]);
    }
}

/// P21: footage that cannot be read is an error, not a folder left out.
#[cfg(unix)]
#[test]
fn footage_that_cannot_be_read_is_not_skipped() {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, root, take) = project_with_every_config();
    let project = Project::open(&root).unwrap();
    let path = project.take_path(take);
    drop(project);
    fs::remove_file(path.join(TAKE_CONF)).unwrap();
    fs::remove_file(path.join(format!("{TAKE_CONF}.bak"))).unwrap();
    let images = path.join(HIGH_RES_DIR);
    let allow = |mode| fs::set_permissions(&images, fs::Permissions::from_mode(mode)).unwrap();
    allow(0o000);
    // An administrator reads it all the same.
    let readable = fs::read_dir(&images).is_ok();
    let opened = Project::open(&root);
    allow(0o755);
    assert!(readable || opened.is_err());
    assert_eq!(
        Project::open(&root).unwrap().take(take).unwrap().frames(),
        [1, 2, 3]
    );
}

/// A test shot whose config file was damaged outside Brick still shows,
/// with no settings recorded, as one without a config file does (P15).
#[test]
fn a_test_shot_with_a_damaged_config_file_shows_without_settings() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let mut settings = CameraSettings::default();
    settings.set(brick_camera::Setting::Iso, Some("400".into()));
    for byte in [1, 2] {
        project
            .add_test_shot_now(shot, &capture(byte), &settings)
            .unwrap();
    }
    let root = project.root().to_owned();
    drop(project);

    let conf = root
        .join("0001_SCENE")
        .join("0001_SHOT")
        .join(TESTS_DIR)
        .join(image_name(1, TEST_CONF_EXTENSION));
    let damaged = "this is = = not toml [";
    fs::write(&conf, damaged).unwrap();
    let project = Project::open(&root).unwrap();
    let tests = project.shot(shot).unwrap().tests();
    assert_eq!(tests.len(), 2);
    assert_eq!(tests[0].camera(), &CameraSettings::default());
    assert_eq!(tests[1].camera(), &settings);
    // Left as it is.
    assert_eq!(fs::read_to_string(&conf).unwrap(), damaged);
}

#[test]
fn test_shots_are_numbered_and_never_reused() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();

    assert_eq!(
        project
            .add_test_shot_now(shot, &capture(1), &CameraSettings::default())
            .unwrap(),
        1
    );
    assert_eq!(
        project
            .add_test_shot_now(shot, &capture(2), &CameraSettings::default())
            .unwrap(),
        2
    );
    let tests = project.root().join("0001_SCENE/0001_SHOT/tests");
    assert_eq!(fs::read(tests.join("000002.jpg")).unwrap(), [2; 4]);
    assert_eq!(fs::read(tests.join("full_res/000002.cr3")).unwrap(), [2; 8]);
    assert_eq!(project.test_shot_path(shot, 2), tests.join("000002.jpg"));

    // Removing the newest test by hand must not free its number (P5).
    fs::remove_file(tests.join("000002.jpg")).unwrap();
    let root = project.root().to_owned();
    drop(project);
    let mut project = Project::open(&root).unwrap();
    assert_eq!(test_numbers(&project, shot), [1]);
    assert_eq!(
        project
            .add_test_shot_now(shot, &capture(3), &CameraSettings::default())
            .unwrap(),
        3
    );
    assert_eq!(test_numbers(&project, shot), [1, 3]);
}

fn test_numbers(project: &Project, shot: ShotId) -> Vec<u32> {
    let tests = project.shot(shot).unwrap().tests();
    tests.iter().map(TestShot::number).collect()
}

#[test]
fn test_shots_record_their_camera_settings() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let mut taken = CameraSettings::default();
    taken.set(Setting::ShutterSpeed, Some("1/30".into()));
    taken.set(Setting::Iso, Some("400".into()));
    let number = project
        .add_test_shot_now(shot, &capture(1), &taken)
        .unwrap();
    let conf = project
        .root()
        .join("0001_SCENE/0001_SHOT/tests/000001.conf");
    let saved = fs::read_to_string(&conf).unwrap();
    assert!(saved.contains("[camera]"));
    assert!(!saved.contains("lighting"));
    // Extra metadata written by earlier builds must not hide the camera settings.
    fs::write(
        &conf,
        format!("lighting = [[1, {{ intensity = 74.0, kelvin = 4000 }}]]\n{saved}"),
    )
    .unwrap();

    let root = project.root().to_owned();
    drop(project);
    let mut project = Project::open(&root).unwrap();
    assert_eq!(
        project.shot(shot).unwrap().test(number).unwrap().camera(),
        &taken
    );

    // The shot keeps what the test shot did not record.
    let mut current = CameraSettings::default();
    current.set(Setting::ShutterSpeed, Some("1/60".into()));
    current.set(Setting::Aperture, Some("f/8".into()));
    project.set_shot_camera(shot, &current).unwrap();
    project.use_test_settings(shot, number).unwrap();
    let mut expected = taken.clone();
    expected.set(Setting::Aperture, Some("f/8".into()));
    assert_eq!(project.shot(shot).unwrap().camera(), &expected);
    assert!(project.use_test_settings(shot, 9).is_err());
}

#[test]
fn test_shots_without_settings_still_load() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let tests = project.root().join("0001_SCENE/0001_SHOT/tests");
    fs::create_dir_all(&tests).unwrap();
    fs::write(tests.join("000001.jpg"), [0; 4]).unwrap();
    let root = project.root().to_owned();
    drop(project);
    let project = Project::open(&root).unwrap();
    let test = project.shot(shot).unwrap().test(1).unwrap();
    assert!(test.camera().is_empty());
}

#[test]
fn shot_camera_settings_round_trip() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let mut settings = CameraSettings::default();
    settings.set(Setting::Aperture, Some("f/8".into()));
    project.set_shot_camera(shot, &settings).unwrap();

    let root = project.root().to_owned();
    drop(project);
    let project = Project::open(&root).unwrap();
    assert_eq!(project.shot(shot).unwrap().camera(), &settings);
}

/// C19, P12: a shot keeps how the camera is mounted, and a take records
/// which images it turned, through frame edits, the trash, and reopening.
#[test]
fn orientation_is_kept_by_shots_and_their_images() {
    let (_dir, mut project, take) = new_take();
    let shot = take.shot_id();
    assert_eq!(project.shot(shot).unwrap().orientation(), None);
    let upside_down = Orientation {
        upside_down: true,
        mirrored: false,
    };
    let both = Orientation {
        upside_down: true,
        mirrored: true,
    };
    project.set_shot_orientation(shot, both).unwrap();
    // One that cannot be saved is not taken either (R13).
    let blocker = block_writes(&project.root().join("0001_SCENE/0001_SHOT").join(SHOT_CONF));
    assert!(project.set_shot_orientation(shot, upside_down).is_err());
    assert_eq!(project.shot(shot).unwrap().orientation(), Some(both));
    fs::remove_dir(blocker).unwrap();
    for (byte, orientation) in [(1, Orientation::default()), (2, upside_down), (3, both)] {
        let mut capture = capture(byte);
        capture.orientation = orientation;
        project.add_frame_now(take, 9, &capture, None).unwrap();
    }
    let conf = project
        .root()
        .join("0001_SCENE/0001_SHOT/0001_TAKE")
        .join(TAKE_CONF);
    let saved: TakeConf = disk::read_config(&conf).unwrap();
    assert_eq!((saved.upside_down, saved.mirrored), (vec![2, 3], vec![3]));

    // An image in the trash takes its orientation with it and back.
    let mut trashed = project.set_frames(take, vec![1, 3]).unwrap();
    let saved: TakeConf = disk::read_config(&conf).unwrap();
    assert_eq!((saved.upside_down, saved.mirrored), (vec![3], vec![3]));
    project.restore_images(take, &mut trashed).unwrap();
    project.set_frames(take, vec![1, 2, 3]).unwrap();

    let root = project.root().to_owned();
    drop(project);
    let project = Project::open(&root).unwrap();
    assert_eq!(project.shot(shot).unwrap().orientation(), Some(both));
    let take = project.take(take).unwrap();
    assert!(take.orientation(1).is_upright());
    assert_eq!(take.orientation(2), upside_down);
    assert_eq!(take.orientation(3), both);
}

#[test]
fn shot_keys_follow_moved_shots() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("Scene").unwrap();
    let first = project.add_shot(scene, "A").unwrap();
    project.add_shot(scene, "B").unwrap();
    let key = project.shot(first).unwrap().key();
    project.move_shot(first, 1).unwrap();
    assert_eq!(project.find_shot(key), Some(ShotId { scene, shot: 1 }));
    project.remove_shot(ShotId { scene, shot: 1 }).unwrap();
    assert_eq!(project.find_shot(key), None);
}

fn new_take() -> (tempfile::TempDir, Project, TakeId) {
    let (dir, mut project) = new_project();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let take = project.add_take(shot).unwrap();
    (dir, project, take)
}

fn frames(project: &Project, take: TakeId) -> Vec<u32> {
    project.take(take).unwrap().frames().to_vec()
}

#[test]
fn frames_are_written_where_p4_puts_them() {
    let (_dir, mut project, take) = new_take();
    assert_eq!(
        project
            .add_frame_now(take, 0, &capture(1), Some(&[9]))
            .unwrap(),
        1
    );
    let plain = Capture {
        orientation: Default::default(),
        full: Original {
            extension: "jpg".into(),
            data: vec![2; 6],
        },
        high_res: vec![2; 4],
    };
    assert_eq!(project.add_frame_now(take, 9, &plain, None).unwrap(), 2);
    // Inserted at the capture point, not the end (AT13).
    assert_eq!(
        project
            .add_frame_now(take, 1, &capture(3), Some(&[8]))
            .unwrap(),
        3
    );
    assert_eq!(frames(&project, take), [1, 3, 2]);

    let dir = project.root().join("0001_SCENE/0001_SHOT/0001_TAKE/frames");
    assert_eq!(
        fs::read(dir.join("preview/high_res/000001.jpg")).unwrap(),
        [1; 4]
    );
    assert_eq!(
        fs::read(dir.join("preview/low_res/000001.jpg")).unwrap(),
        [9]
    );
    assert_eq!(fs::read(dir.join("full_res/000001.cr3")).unwrap(), [1; 8]);
    assert_eq!(fs::read(dir.join("full_res/000002.jpg")).unwrap(), [2; 6]);
    assert!(!dir.join("preview/low_res/000002.jpg").exists());
    assert_eq!(
        project.full_path(take, 2),
        Some(dir.join("full_res/000002.jpg"))
    );

    // A frame without a live view preview shows its high resolution one.
    assert_eq!(
        project.frame_path(take, 1, Preview::Low),
        dir.join("preview/low_res/000001.jpg")
    );
    assert_eq!(
        project.frame_path(take, 2, Preview::Low),
        dir.join("preview/high_res/000002.jpg")
    );
    assert_eq!(
        project.take_thumbnail(take),
        Some(dir.join("preview/low_res/000001.jpg"))
    );

    let root = project.root().to_owned();
    drop(project);
    let project = Project::open(&root).unwrap();
    assert_eq!(frames(&project, take), [1, 3, 2]);
    assert_eq!(
        project.frame_path(take, 3, Preview::Low),
        dir.join("preview/low_res/000003.jpg")
    );
    assert_eq!(
        project.full_path(take, 3),
        Some(dir.join("full_res/000003.cr3"))
    );
}

#[test]
fn frame_numbers_are_never_reused() {
    let (_dir, mut project, take) = new_take();
    for byte in 1..=3 {
        project
            .add_frame_now(take, 9, &capture(byte), None)
            .unwrap();
    }
    project.set_frames(take, vec![1, 2]).unwrap();
    assert_eq!(
        project.add_frame_now(take, 9, &capture(4), None).unwrap(),
        4
    );

    // Even when take.conf lost track of the newest image (P5).
    let conf = project
        .root()
        .join("0001_SCENE/0001_SHOT/0001_TAKE/take.conf");
    fs::write(&conf, "frames = [1]\n").unwrap();
    let root = project.root().to_owned();
    drop(project);
    let mut project = Project::open(&root).unwrap();
    assert_eq!(
        project.add_frame_now(take, 9, &capture(5), None).unwrap(),
        5
    );
}

#[test]
fn removed_frames_go_to_the_trash_and_come_back() {
    let (_dir, mut project, take) = new_take();
    for byte in 1..=3 {
        project
            .add_frame_now(take, 9, &capture(byte), Some(&[byte]))
            .unwrap();
    }
    let dir = project.root().join("0001_SCENE/0001_SHOT/0001_TAKE/frames");

    // Holding repeats the image without copying it (AT10).
    assert!(
        project
            .set_frames(take, vec![1, 2, 2, 3])
            .unwrap()
            .is_empty()
    );
    // Removing one of two held frames keeps the image.
    assert!(project.set_frames(take, vec![1, 2, 3]).unwrap().is_empty());
    assert!(dir.join("preview/high_res/000002.jpg").is_file());

    let mut trashed = project.set_frames(take, vec![3, 1]).unwrap();
    assert_eq!(trashed.len(), 1);
    for gone in [
        "preview/high_res/000002.jpg",
        "preview/low_res/000002.jpg",
        "full_res/000002.cr3",
    ] {
        assert!(!dir.join(gone).exists(), "{gone} is still there");
    }
    let trash = project.root().join(".trash");
    assert!(trash.is_dir());
    // The image is gone, so it cannot be put back without restoring it.
    assert!(project.set_frames(take, vec![1, 2, 3]).is_err());
    // Numbers that were never captured are refused.
    assert!(project.set_frames(take, vec![1, 7]).is_err());

    project.restore_images(take, &mut trashed).unwrap();
    assert!(trashed.is_empty());
    project.set_frames(take, vec![1, 2, 3]).unwrap();
    assert_eq!(fs::read(dir.join("full_res/000002.cr3")).unwrap(), [2; 8]);
    assert_eq!(
        fs::read(dir.join("preview/low_res/000002.jpg")).unwrap(),
        [2]
    );
}

#[test]
fn frames_follow_renamed_shots() {
    let (_dir, mut project, take) = new_take();
    project.add_frame_now(take, 0, &capture(1), None).unwrap();
    let mut trashed = project.set_frames(take, Vec::new()).unwrap();
    project.rename_shot(take.shot_id(), "Wide").unwrap();
    project.restore_images(take, &mut trashed).unwrap();
    project.set_frames(take, vec![1]).unwrap();
    assert!(
        project
            .root()
            .join("0001_SCENE/0001_WIDE/0001_TAKE/frames/preview/high_res/000001.jpg")
            .is_file()
    );
}

#[test]
fn rename_is_saved_and_keeps_the_directory() {
    let (_dir, mut project) = new_project();
    let root = project.root().to_owned();
    project.set_name("  Second Film ").unwrap();
    assert_eq!(project.name(), "Second Film");
    assert!(project.set_name("   ").is_err());
    assert!(project.set_name(&"x".repeat(MAX_NAME_LEN + 1)).is_err());
    assert_eq!(project.name(), "Second Film");
    drop(project);

    let reopened = Project::open(&root).unwrap();
    assert_eq!(reopened.name(), "Second Film");
    assert_eq!(reopened.root(), root);
}

/// Waits for the background deletion of a discarded directory (P8, P9).
fn wait_until_gone(root: &Path) {
    let gone = || {
        !fs::read_dir(root)
            .unwrap()
            .flatten()
            .any(|entry| disk::is_discard(&entry))
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !gone() {
        assert!(
            std::time::Instant::now() < deadline,
            "discard never finished"
        );
        std::thread::yield_now();
    }
}

#[test]
fn emptying_the_trash_deletes_only_the_trash() {
    let (_dir, mut project) = new_project();
    assert_eq!(project.trash_usage().unwrap(), Usage::default());
    let a = project.add_scene("A").unwrap();
    project.add_scene("B").unwrap();
    project.remove_scene(a).unwrap();
    let usage = project.trash_usage().unwrap();
    assert!(usage.files > 0 && usage.bytes > 0, "{usage:?}");

    project.empty_trash().unwrap();
    assert_eq!(project.trash_usage().unwrap(), Usage::default());
    wait_until_gone(project.root());
    assert_eq!(dirs(project.root()), ["0001_B"]);
    assert_eq!(project.scenes().len(), 1);

    // An empty trash is nothing to do, and the trash fills again afterward.
    project.empty_trash().unwrap();
    project.remove_scene(0).unwrap();
    assert!(project.trash_usage().unwrap().files > 0);
}

#[test]
fn clearing_the_cache_deletes_only_the_cache() {
    let (_dir, mut project) = new_project();
    let root = project.root().to_owned();
    fs::create_dir_all(root.join(CACHE_DIR).join("thumbs")).unwrap();
    fs::write(root.join(CACHE_DIR).join("thumbs/a.jpg"), "abc").unwrap();
    fs::write(root.join(CACHE_DIR).join("b.jpg"), "de").unwrap();
    assert_eq!(project.cache_usage().unwrap(), Usage { files: 2, bytes: 5 });

    project.clear_cache().unwrap();
    assert_eq!(project.cache_usage().unwrap(), Usage::default());
    wait_until_gone(&root);
    assert!(root.join(PROJECT_CONF).is_file());
}

#[test]
fn an_unfinished_discard_is_deleted_on_open_and_never_copied() {
    let (dir, project) = new_project();
    let root = project.root().to_owned();
    let leftover = root.join(".trash.discard-1");
    fs::create_dir_all(leftover.join("batch")).unwrap();
    fs::write(leftover.join("batch/000001.jpg"), "x").unwrap();

    let dest = dir.path().join("Copy");
    copy_project(&root, &dest, "Copy", &AtomicBool::new(false)).unwrap();
    assert!(dirs(&dest).is_empty(), "{:?}", dirs(&dest));

    drop(project);
    let _reopened = Project::open(&root).unwrap();
    wait_until_gone(&root);
}

#[test]
fn cleanup_and_copy_preserve_other_names_with_the_discard_marker() {
    let (dir, project) = new_project();
    let root = project.root().to_owned();
    let keep = [
        "footage.discard-1",
        ".trash.discard-",
        ".cache.discard-later",
        ".trash.discard-1.old",
    ];
    for name in keep {
        fs::create_dir(root.join(name)).unwrap();
        fs::write(root.join(name).join("notes"), "keep").unwrap();
    }
    fs::write(root.join(".trash.discard-7"), "file").unwrap();
    fs::create_dir(root.join(".cache.discard-2")).unwrap();
    let dest = dir.path().join("Copy");
    copy_project(&root, &dest, "Copy", &AtomicBool::new(false)).unwrap();
    drop(project);
    let _reopened = Project::open(&root).unwrap();
    wait_until_gone(&root);
    for base in [&root, &dest] {
        assert!(!base.join(".cache.discard-2").exists());
        assert!(base.join(".trash.discard-7").is_file());
        for name in keep {
            assert!(base.join(name).join("notes").is_file(), "{name}");
        }
    }
}

#[test]
fn shots_move_to_another_scene_with_their_takes() {
    let (_dir, mut project) = new_project();
    let one = project.add_scene("One").unwrap();
    let two = project.add_scene("Two").unwrap();
    let wide = project.add_shot(one, "Wide").unwrap();
    project.add_shot(one, "Close").unwrap();
    project.add_shot(two, "Insert").unwrap();
    project.add_shot(two, "Over").unwrap();
    let take = project.add_take(wide).unwrap();
    project.set_chosen_take(wide, Some(take.take)).unwrap();
    project.set_active(Some(take)).unwrap();
    let key = project.shot(wide).unwrap().key();

    let moved = project.move_shot_to(wide, two, 1).unwrap();
    assert_eq!(
        moved,
        ShotId {
            scene: two,
            shot: 1
        }
    );
    let shot_names = |project: &Project, scene: usize| -> Vec<String> {
        project.scenes()[scene]
            .shots()
            .iter()
            .map(|s| s.name().to_owned())
            .collect()
    };
    assert_eq!(shot_names(&project, one), ["Close"]);
    assert_eq!(shot_names(&project, two), ["Insert", "Wide", "Over"]);
    assert_eq!(project.find_shot(key), Some(moved));
    assert_eq!(project.active(), Some(moved.take(take.take)));
    let root = project.root().to_owned();
    assert_eq!(dirs(&root.join("0001_ONE")), ["0001_CLOSE"]);
    assert_eq!(
        dirs(&root.join("0002_TWO")),
        ["0001_INSERT", "0002_WIDE", "0003_OVER"]
    );

    // Past the end it goes last; the active take follows the shots it is
    // in, wherever they move.
    let close = ShotId {
        scene: one,
        shot: 0,
    };
    let moved_close = project.move_shot_to(close, two, usize::MAX).unwrap();
    assert_eq!(
        moved_close,
        ShotId {
            scene: two,
            shot: 3
        }
    );
    assert!(project.scenes()[one].shots().is_empty());
    let insert = ShotId {
        scene: two,
        shot: 0,
    };
    project.move_shot_to(insert, one, 0).unwrap();
    assert_eq!(
        project.active(),
        Some(
            ShotId {
                scene: two,
                shot: 0
            }
            .take(take.take)
        )
    );

    drop(project);
    let reopened = Project::open(&root).unwrap();
    let shot = reopened
        .shot(ShotId {
            scene: two,
            shot: 0,
        })
        .unwrap();
    assert_eq!(shot.name(), "Wide");
    assert_eq!(shot.chosen_take(), Some(take.take));
    assert_eq!(
        reopened.active(),
        Some(
            ShotId {
                scene: two,
                shot: 0
            }
            .take(take.take)
        )
    );
    assert_eq!(shot_names(&reopened, one), ["Insert"]);
    assert_eq!(shot_names(&reopened, two), ["Wide", "Over", "Close"]);
}

#[test]
fn moving_a_shot_within_its_scene_reorders_it() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("Scene").unwrap();
    let a = project.add_shot(scene, "A").unwrap();
    project.add_shot(scene, "B").unwrap();
    let moved = project.move_shot_to(a, scene, usize::MAX).unwrap();
    assert_eq!(moved, ShotId { scene, shot: 1 });
    assert_eq!(project.scenes()[scene].shots()[1].name(), "A");
}

#[test]
fn scenes_are_reordered_and_keep_their_script() {
    let (_dir, mut project) = new_project();
    for name in ["A", "B", "C"] {
        project.add_scene(name).unwrap();
    }
    let link = ScriptLink {
        heading: "INT. B - DAY".into(),
        number: Some("2".into()),
    };
    project.set_scene_script(1, Some(link.clone())).unwrap();
    let shot = project.add_shot(0, "Shot").unwrap();
    let take = project.add_take(shot).unwrap();
    project.set_active(Some(take)).unwrap();

    assert!(project.reorder_scenes(&[0, 0, 1]).is_err());
    assert!(project.reorder_scenes(&[0, 1]).is_err());
    project.reorder_scenes(&[2, 0, 1]).unwrap();
    let names: Vec<&str> = project.scenes().iter().map(super::Scene::name).collect();
    assert_eq!(names, ["C", "A", "B"]);
    assert_eq!(project.active().unwrap().scene, 1);
    let root = project.root().to_owned();
    assert_eq!(dirs(&root), ["0001_C", "0002_A", "0003_B"]);

    drop(project);
    let reopened = Project::open(&root).unwrap();
    assert_eq!(reopened.scenes()[2].script(), Some(&link));
    assert_eq!(reopened.scenes()[0].script(), None);
    assert_eq!(
        reopened.active(),
        Some(ShotId { scene: 1, shot: 0 }.take(take.take))
    );
}

#[test]
fn a_copy_of_the_script_is_kept_and_earlier_drafts_go_to_the_trash() {
    let (_dir, mut project) = new_project();
    assert_eq!(project.script_path(), None);
    project.set_script("Film.fountain", b"draft one").unwrap();
    let kept = project.root().join("script/Film.fountain");
    assert_eq!(project.script_path(), Some(kept.clone()));
    assert_eq!(fs::read(&kept).unwrap(), b"draft one");
    assert!(project.has_script("/somewhere/Film.fountain", b"draft one"));
    assert!(!project.has_script("Film.fountain", b"draft two"));

    // The same script again changes nothing.
    project.set_script("Film.fountain", b"draft one").unwrap();
    assert!(!project.root().join(disk::TRASH_DIR).exists());

    // A new draft replaces it, and the old one goes to the trash (P8).
    project.set_script("Film v2.fdx", b"draft two").unwrap();
    assert!(!kept.exists());
    let trash = project.root().join(disk::TRASH_DIR);
    let batch = dirs(&trash).pop().unwrap();
    assert_eq!(
        fs::read(trash.join(batch).join("script/Film.fountain")).unwrap(),
        b"draft one"
    );

    // The copy is saved with the project.
    let root = project.root().to_owned();
    drop(project);
    let project = Project::open(&root).unwrap();
    assert_eq!(project.script_path(), Some(root.join("script/Film v2.fdx")));
    assert!(project.has_script("Film v2.fdx", b"draft two"));

    let mut project = project;
    assert!(project.set_script(".hidden", b"x").is_err());
}

#[test]
fn only_a_scene_with_every_shot_chosen_can_be_done() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("Scene").unwrap();
    // A scene without shots cannot be done.
    assert!(project.set_scene_done(scene, true).is_err());
    let wide = project.add_shot(scene, "Wide").unwrap();
    let close = project.add_shot(scene, "Close").unwrap();
    let wide_take = project.add_take(wide).unwrap();
    let close_take = project.add_take(close).unwrap();
    project
        .add_frame_now(wide_take, 0, &capture(1), None)
        .unwrap();
    project
        .add_frame_now(wide_take, 1, &capture(2), None)
        .unwrap();
    project
        .add_frame_now(close_take, 0, &capture(3), None)
        .unwrap();

    project.set_chosen_take(wide, Some(wide_take.take)).unwrap();
    assert!(!project.scene(scene).unwrap().complete());
    assert!(project.set_scene_done(scene, true).is_err());
    assert_eq!(project.scene(scene).unwrap().chosen_frames(), 2);

    project
        .set_chosen_take(close, Some(close_take.take))
        .unwrap();
    project.set_scene_done(scene, true).unwrap();
    let done = project.scene(scene).unwrap();
    assert!(done.done());
    assert_eq!(done.chosen_frames(), 3);

    // Saved with the scene.
    let root = project.root().to_owned();
    drop(project);
    let mut project = Project::open(&root).unwrap();
    assert!(project.scene(scene).unwrap().done());

    // Clearing a chosen take, removing it, or adding a shot without one
    // makes the scene not done.
    project.set_chosen_take(close, None).unwrap();
    assert!(!project.scene(scene).unwrap().done());
    project
        .set_chosen_take(close, Some(close_take.take))
        .unwrap();
    project.set_scene_done(scene, true).unwrap();
    project.remove_take(close_take).unwrap();
    assert!(!project.scene(scene).unwrap().done());
    project.remove_shot(close).unwrap();
    project.set_scene_done(scene, true).unwrap();
    project.add_shot(scene, "Insert").unwrap();
    assert!(!project.scene(scene).unwrap().done());

    // The scene a chosen shot moves out of stays done; the one it lands in
    // without a chosen take is not.
    let other = project.add_scene("Other").unwrap();
    let insert = ShotId { scene, shot: 1 };
    project.move_shot_to(insert, other, 0).unwrap();
    project.set_scene_done(scene, true).unwrap();
    let pickup = project.add_shot(other, "Pickup").unwrap();
    let pickup_take = project.add_take(pickup).unwrap();
    project
        .set_chosen_take(pickup, Some(pickup_take.take))
        .unwrap();
    project.move_shot_to(pickup, scene, 9).unwrap();
    assert!(project.scene(scene).unwrap().done());
    project.set_scene_done(scene, false).unwrap();
    assert!(!project.scene(scene).unwrap().done());
    let conf = fs::read_to_string(root.join("0001_SCENE/scene.conf")).unwrap();
    assert!(!conf.contains("done"));
}

/// Waits for every capture being written and returns what was saved.
fn saved(project: &mut Project) -> Vec<Saved> {
    project.finish_saving();
    project.poll_saved()
}

#[test]
fn captures_join_the_take_once_written() {
    let (_dir, mut project, take) = new_take();
    project
        .add_frame(take, 0, capture(1), Some(vec![9]))
        .unwrap();
    let saved = saved(&mut project);
    assert!(matches!(
        saved.as_slice(),
        [Saved::Frame {
            at: 0,
            number: 1,
            ..
        }]
    ));
    assert_eq!(frames(&project, take), [1]);
    assert!(project.poll_saved().is_empty());
}

#[test]
fn the_last_capture_files_are_those_of_the_newest_image() {
    let (_dir, mut project, take) = new_take();
    assert!(project.last_capture_files(take).is_empty());
    project
        .add_frame(take, 0, capture(1), Some(vec![9]))
        .unwrap();
    project.add_frame(take, 0, capture(2), None).unwrap();
    saved(&mut project);
    let dir = project.take_path(take);
    let mut files = project.last_capture_files(take);
    files.sort();
    // Inserted before the first, the second capture is still the newest.
    assert_eq!(
        files,
        [
            dir.join("frames/full_res/000002.cr3"),
            dir.join("frames/preview/high_res/000002.jpg"),
        ]
    );
    assert!(files.iter().all(|file| file.is_file()));
}

#[test]
fn writer_publishes_the_order_before_waking_the_ui() {
    let (_dir, mut project, take) = new_take();
    let (send, recv) = std::sync::mpsc::channel();
    project.set_waker(std::sync::Arc::new(move || send.send(()).unwrap()));
    project.add_frame(take, 0, capture(1), None).unwrap();
    recv.recv_timeout(std::time::Duration::from_secs(10))
        .unwrap();
    let conf: TakeConf = disk::read_config(&project.take_path(take).join(TAKE_CONF)).unwrap();
    assert_eq!(conf.frames, [1]);
    assert!(frames(&project, take).is_empty());
    assert!(matches!(
        project.poll_saved().as_slice(),
        [Saved::Frame { number: 1, .. }]
    ));
    assert_eq!(frames(&project, take), [1]);
}

/// The files flushed to disk under `root` since `from`, in order, as they
/// are named once written.
fn written(root: &Path, from: usize) -> Vec<PathBuf> {
    let flushed = disk::flushed::FLUSHED.lock().unwrap();
    flushed[from..]
        .iter()
        .filter(|path| path.starts_with(root))
        .filter_map(|path| Some(PathBuf::from(path.to_str()?.strip_suffix(".tmp")?)))
        .collect()
}

/// A capture's images are on disk before the take lists the frame, and
/// its high resolution preview, which makes it count as captured, is the
/// last of them (P7).
#[test]
fn images_are_flushed_before_the_take_lists_them() {
    let (_dir, mut project, take) = new_take();
    let path = project.take_path(take);
    let from = disk::flushed::FLUSHED.lock().unwrap().len();
    project
        .add_frame(take, 0, capture(1), Some(vec![5]))
        .unwrap();
    saved(&mut project);
    let written = written(&path, from);
    assert_eq!(
        written[..4],
        [
            path.join(FULL_RES_DIR).join(image_name(1, "cr3")),
            path.join(LOW_RES_DIR).join(image_name(1, "jpg")),
            path.join(HIGH_RES_DIR).join(image_name(1, "jpg")),
            path.join(TAKE_CONF),
        ]
    );
    // Each folder's entries too, so the names survive with the contents.
    // Windows sees to that itself.
    #[cfg(unix)]
    {
        let flushed = disk::flushed::FLUSHED.lock().unwrap()[from..].to_vec();
        for file in &written {
            assert!(flushed.contains(&file.parent().unwrap().to_owned()));
        }
    }
}

/// A power failure after any of the files a capture writes, with the next
/// one half written, never costs a frame saved before or shows one that is
/// not whole, and the next capture never takes the number of a file that is
/// there (P5, P7, R13).
#[test]
fn a_crash_between_any_files_of_a_capture_keeps_every_frame() {
    let (dir, mut project, take) = new_take();
    for number in 1..=2 {
        let preview = Some(vec![5]);
        project
            .add_frame(take, number - 1, capture(number as u8), preview)
            .unwrap();
    }
    saved(&mut project);
    let root = project.root().to_owned();
    let before = dir.path().join("Before");
    copy_files(&root, &before);
    let from = disk::flushed::FLUSHED.lock().unwrap().len();
    project
        .add_frame(take, 2, capture(3), Some(vec![5]))
        .unwrap();
    saved(&mut project);
    let written = written(&root, from);
    assert!(written.len() >= 4, "{written:?}");
    drop(project);

    for reached in 0..=written.len() {
        let crashed = dir.path().join(format!("Crashed {reached}"));
        copy_files(&before, &crashed);
        let there = |file: &Path| crashed.join(file.strip_prefix(&root).unwrap());
        for file in &written[..reached] {
            fs::create_dir_all(there(file).parent().unwrap()).unwrap();
            fs::copy(file, there(file)).unwrap();
        }
        if let Some(file) = written.get(reached) {
            let mut half = there(file).into_os_string();
            half.push(".tmp");
            let contents = fs::read(file).unwrap();
            fs::create_dir_all(there(file).parent().unwrap()).unwrap();
            fs::write(half, &contents[..contents.len() / 2]).unwrap();
        }

        let mut project = Project::open(&crashed).unwrap();
        let shown = frames(&project, take);
        assert_eq!(shown[..2], [1, 2], "after {reached} files");
        assert!(shown.len() <= 3, "after {reached} files");
        for number in &shown {
            let full = project.take_path(take).join(FULL_RES_DIR);
            let image = fs::read(full.join(image_name(*number, "cr3"))).unwrap();
            assert_eq!(image, capture(*number as u8).full.data);
        }
        let end = shown.len();
        project
            .add_frame(take, end, capture(9), Some(vec![5]))
            .unwrap();
        assert!(
            matches!(saved(&mut project).as_slice(), [Saved::Frame { .. }]),
            "after {reached} files"
        );
        assert_eq!(frames(&project, take).len(), end + 1);
    }
}

/// Copies the files of a project as they are, but for its lock.
fn copy_files(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        if source.is_dir() {
            copy_files(&source, &target);
        } else {
            fs::copy(source, target).unwrap();
        }
    }
}

#[test]
fn a_failed_frame_is_not_published_by_the_next_capture() {
    let (_dir, mut project, take) = new_take();
    let high = project.take_path(take).join(HIGH_RES_DIR);
    fs::create_dir_all(&high).unwrap();
    fs::write(high.join(image_name(1, "jpg")), [0]).unwrap();
    project.add_frame(take, 0, capture(1), None).unwrap();
    project.add_frame(take, 0, capture(2), None).unwrap();
    assert!(matches!(
        saved(&mut project).as_slice(),
        [
            Saved::FrameFailed(_),
            Saved::Frame {
                number: 2,
                at: 0,
                ..
            }
        ]
    ));
    let root = project.root().to_owned();
    drop(project);
    assert_eq!(frames(&Project::open(&root).unwrap(), take), [2]);
}

#[test]
fn editing_during_a_capture_cannot_overwrite_the_new_order() {
    let (_dir, mut project, take) = new_take();
    let other = project.add_take(take.shot_id()).unwrap();
    project.add_frame_now(take, 0, &capture(1), None).unwrap();
    project.add_frame_now(other, 0, &capture(3), None).unwrap();
    project.add_frame(take, 1, capture(2), None).unwrap();
    project.set_frames(other, vec![1, 1]).unwrap();
    assert!(project.set_frames(take, vec![]).is_err());
    project.set_take_notes(take, "Keep").unwrap();
    assert_eq!(frames(&project, take), [1, 2]);
    project.set_frames(take, vec![2, 1]).unwrap();
    let root = project.root().to_owned();
    drop(project);
    let reopened = Project::open(&root).unwrap();
    assert_eq!(reopened.take(take).unwrap().notes(), "Keep");
    assert_eq!(frames(&reopened, take), [2, 1]);
    assert_eq!(frames(&reopened, other), [1, 1]);
}

/// P13: a disk may store an accent apart from its letter (as HFS+ does).
#[test]
fn accents_stored_apart_do_not_stop_renumbering() {
    let (_dir, mut project) = new_project();
    project.add_scene("Opening").unwrap();
    project.add_scene("Caf\u{e9}").unwrap();
    let root = project.root().to_owned();
    drop(project);
    fs::rename(root.join("0002_CAF\u{c9}"), root.join("moving")).unwrap();
    fs::rename(root.join("moving"), root.join("0002_CAFE\u{301}")).unwrap();

    let mut project = Project::open(&root).unwrap();
    project.add_scene("End").unwrap();
    project.remove_scene(2).unwrap();
    project.remove_scene(0).unwrap();
    let names: Vec<_> = project.scenes().iter().map(Scene::name).collect();
    assert_eq!(names, ["Caf\u{e9}"]);
    assert!(root.join("0001_CAF\u{c9}").is_dir());
}

#[test]
fn captures_queued_together_keep_their_order() {
    // Each capture is placed at the capture point as it was when it was
    // taken, before the ones ahead of it were written (AT13).
    let (_dir, mut project, take) = new_take();
    project.add_frame_now(take, 0, &capture(1), None).unwrap();
    for byte in 2..=4 {
        project.add_frame(take, 1, capture(byte), None).unwrap();
    }
    let ats: Vec<usize> = saved(&mut project)
        .into_iter()
        .map(|s| match s {
            Saved::Frame { at, .. } => at,
            other => panic!("unexpected {other:?}"),
        })
        .collect();
    assert_eq!(ats, [1, 2, 3]);
    assert_eq!(frames(&project, take), [1, 2, 3, 4]);
}

#[test]
fn captures_finish_before_their_shot_moves() {
    let (_dir, mut project, take) = new_take();
    project.add_frame(take, 0, capture(1), None).unwrap();
    project
        .add_test_shot(take.shot_id(), capture(2), CameraSettings::default())
        .unwrap();
    project.rename_shot(take.shot_id(), "Wide").unwrap();
    assert_eq!(project.poll_saved().len(), 2);
    assert_eq!(frames(&project, take), [1]);
    let shot = project.root().join("0001_SCENE/0001_WIDE");
    assert!(
        shot.join("0001_TAKE/frames/preview/high_res/000001.jpg")
            .is_file()
    );
    assert!(shot.join("tests/000001.jpg").is_file());
    assert!(!project.root().join("0001_SCENE/0001_SHOT").exists());
}

#[test]
fn closing_a_project_finishes_its_captures() {
    let (_dir, mut project, take) = new_take();
    project.add_frame(take, 0, capture(1), None).unwrap();
    project.add_frame(take, 0, capture(2), None).unwrap();
    let root = project.root().to_owned();
    drop(project);
    let reopened = Project::open(&root).unwrap();
    assert_eq!(frames(&reopened, take), [1, 2]);
    assert!(
        root.join("0001_SCENE/0001_SHOT/0001_TAKE/frames/preview/high_res/000001.jpg")
            .is_file()
    );
}

#[test]
fn a_capture_cut_off_part_way_keeps_its_number() {
    // A crash after the final image was written, but before its preview,
    // leaves a file under the number. It is never handed out again (P5).
    let (_dir, project, take) = new_take();
    let frames_dir = project
        .root()
        .join("0001_SCENE/0001_SHOT/0001_TAKE/frames/full_res");
    fs::create_dir_all(&frames_dir).unwrap();
    fs::write(frames_dir.join("000001.cr3"), [0]).unwrap();
    let tests_dir = project.root().join("0001_SCENE/0001_SHOT/tests/full_res");
    fs::create_dir_all(&tests_dir).unwrap();
    fs::write(tests_dir.join("000001.cr3"), [0]).unwrap();
    let root = project.root().to_owned();
    drop(project);

    let mut project = Project::open(&root).unwrap();
    assert!(frames(&project, take).is_empty());
    assert_eq!(
        project.add_frame_now(take, 0, &capture(1), None).unwrap(),
        2
    );
    assert_eq!(
        project
            .add_test_shot_now(take.shot_id(), &capture(1), &CameraSettings::default())
            .unwrap(),
        2
    );
}

#[test]
fn a_failed_capture_leaves_the_take_unchanged() {
    // The image's number is already taken by a file, so writing it fails (C7).
    let (_dir, mut project, take) = new_take();
    let high_res = project
        .root()
        .join("0001_SCENE/0001_SHOT/0001_TAKE/frames/preview/high_res");
    fs::create_dir_all(&high_res).unwrap();
    fs::write(high_res.join("000001.jpg"), [0]).unwrap();
    project.add_frame(take, 0, capture(1), None).unwrap();
    let saved = saved(&mut project);
    assert!(
        matches!(saved.as_slice(), [Saved::FrameFailed(_)]),
        "{saved:?}"
    );
    assert!(frames(&project, take).is_empty());
}

#[test]
fn a_shot_change_that_cannot_be_saved_is_undone() {
    let (_dir, mut project, take) = new_take();
    let shot = take.shot_id();
    project.set_shot_notes(shot, "Before").unwrap();
    let root = project.root().to_owned();
    let blocker = block_writes(&root.join("0001_SCENE/0001_SHOT/shot.conf"));

    let mut camera = CameraSettings::default();
    camera.set(Setting::Iso, Some("400".into()));
    assert!(project.set_shot_notes(shot, "After").is_err());
    assert!(project.rename_shot(shot, "Wide").is_err());
    assert!(project.set_chosen_take(shot, Some(take.take)).is_err());
    assert!(project.set_shot_camera(shot, &camera).is_err());
    assert!(project.add_take(shot).is_err());
    let unchanged = project.shot(shot).unwrap();
    assert_eq!(unchanged.notes(), "Before");
    assert_eq!(unchanged.name(), "Shot");
    assert_eq!(unchanged.chosen_take(), None);
    assert_eq!(unchanged.camera(), &CameraSettings::default());
    assert_eq!(unchanged.takes().len(), 1);
    assert_eq!(dirs(&root.join("0001_SCENE")), ["0001_SHOT"]);

    fs::remove_dir(&blocker).unwrap();
    // The number a failed new take reserved was never saved, so it is the
    // next one handed out.
    assert_eq!(project.add_take(shot).unwrap().take, 2);
    drop(project);
    let reopened = Project::open(&root).unwrap();
    let saved = reopened.shot(shot).unwrap();
    assert_eq!(saved.notes(), "Before");
    assert_eq!(saved.chosen_take(), None);
    assert_eq!(saved.takes().len(), 2);
}

#[test]
fn a_take_change_that_cannot_be_saved_is_undone() {
    let (_dir, mut project, take) = new_take();
    for byte in 1..=2 {
        project
            .add_frame_now(take, 9, &capture(byte), None)
            .unwrap();
    }
    project.set_take_notes(take, "Before").unwrap();
    let dir = project.root().join("0001_SCENE/0001_SHOT/0001_TAKE");
    let blocker = block_writes(&dir.join("take.conf"));

    assert!(project.set_take_notes(take, "After").is_err());
    // A frame taken out is put back, with its image.
    assert!(project.set_frames(take, vec![2]).is_err());
    assert!(project.add_frame_now(take, 0, &capture(3), None).is_err());
    assert_eq!(project.take(take).unwrap().notes(), "Before");
    assert_eq!(frames(&project, take), [1, 2]);
    assert_eq!(
        fs::read(dir.join("frames/full_res/000001.cr3")).unwrap(),
        [1; 8]
    );

    fs::remove_dir(&blocker).unwrap();
    // The capture that could not join the take keeps its number (P5).
    assert_eq!(
        project.add_frame_now(take, 9, &capture(4), None).unwrap(),
        4
    );
    let root = project.root().to_owned();
    drop(project);
    let reopened = Project::open(&root).unwrap();
    assert_eq!(reopened.take(take).unwrap().notes(), "Before");
    assert_eq!(frames(&reopened, take), [1, 2, 4]);
}

#[test]
fn a_project_change_that_cannot_be_saved_is_undone() {
    let (_dir, mut project, take) = new_take();
    let root = project.root().to_owned();
    let blocker = block_writes(&root.join("project.conf"));

    assert!(project.set_name("Second Film").is_err());
    assert!(
        project
            .set_frame_rate(FrameRate::try_from(12).unwrap())
            .is_err()
    );
    let guides = Guides {
        shown: true,
        ..Guides::default()
    };
    assert!(project.set_guides(guides).is_err());
    assert!(project.set_active(Some(take)).is_err());
    assert!(project.add_light(dmx_light("Key")).is_err());
    assert_eq!(project.name(), "Film");
    assert_eq!(project.frame_rate(), FrameRate::default());
    assert_eq!(project.guides(), Guides::default());
    assert_eq!(project.active(), None);
    assert!(project.lights().is_empty());

    fs::remove_dir(&blocker).unwrap();
    // The id a failed light reserved was never saved, so it is handed out.
    assert_eq!(project.add_light(dmx_light("Key")).unwrap(), 1);
}

#[test]
fn xsheet_is_the_shots_and_round_trips_through_disk() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let conf = project.root().join("0001_SCENE/0001_SHOT/shot.conf");
    // An empty X-sheet is left out of `shot.conf`.
    assert!(!fs::read_to_string(&conf).unwrap().contains("xsheet"));

    project.set_xsheet_length(shot, 36).unwrap();
    project
        .set_xsheet_cell(shot, 0, Column::Action, "reach for the cup")
        .unwrap();
    project
        .set_xsheet_cell(shot, 11, Column::Audio, " M ")
        .unwrap();
    project
        .set_xsheet_title(shot, Column::Audio, "Sound")
        .unwrap();
    let text = fs::read_to_string(&conf).unwrap();
    assert!(text.contains("[xsheet]\nlength = 36\n"), "{text}");
    assert!(
        text.contains("[xsheet.titles]\naudio = \"Sound\"\n"),
        "{text}"
    );
    assert!(
        text.contains("[[xsheet.rows]]\nframe = 12\naudio = \"M\"\n"),
        "{text}"
    );

    // Every take of the shot shares it.
    project.add_take(shot).unwrap();
    project.add_take(shot).unwrap();

    let root = project.root().to_owned();
    drop(project);
    let reopened = Project::open(&root).unwrap();
    let xsheet = reopened.shot(shot).unwrap().xsheet();
    assert_eq!(xsheet.length(), 36);
    assert_eq!(xsheet.cell(0, Column::Action), "reach for the cup");
    assert_eq!(xsheet.cell(11, Column::Audio), "M");
    assert_eq!(xsheet.written(), 12);
    assert_eq!(xsheet.titles().get(Column::Audio), "Sound");
}

#[test]
fn drawings_are_the_shots_and_round_trip_through_disk() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let conf = project.root().join("0001_SCENE/0001_SHOT/drawings.conf");
    // A shot without drawings has no `drawings.conf`.
    assert!(!conf.exists());

    let drawings = Drawings {
        hidden: false,
        items: vec![Drawing {
            id: 1,
            kind: Kind::Curve,
            color: Rgb([255, 214, 10]),
            width: 3.0,
            hidden: false,
            points: vec![[0.2, 0.7], [0.2, 0.1], [0.8, 0.1], [0.8, 0.7]],
            ticks: Some(Ticks {
                spaces: 11,
                spacing: Ease::SLOW_IN_OUT,
                numbers: true,
                reversed: true,
                first_frame: Some(1),
                style: TickStyle::Chart,
                size: 2.0,
                color: Some(Rgb([255, 255, 255])),
            }),
            follow: vec![Anchor {
                take: 1,
                frame: 4,
                point: [0.5, 0.25],
                shift: [0.0, 0.0],
                keys: vec![drawings::Key {
                    frame: 9,
                    point: [0.6, 0.3],
                }],
            }],
        }],
    };
    project.set_drawings(shot, drawings.clone()).unwrap();
    let text = fs::read_to_string(&conf).unwrap();
    assert!(text.contains("[[drawing]]"), "{text}");
    assert!(text.contains("[drawing.ticks]"), "{text}");
    assert!(text.contains("[[drawing.follow]]"), "{text}");
    assert!(text.contains("[[drawing.follow.key]]"), "{text}");
    // `shot.conf` is left as it was.
    let shot_conf = project.root().join("0001_SCENE/0001_SHOT/shot.conf");
    assert!(!fs::read_to_string(shot_conf).unwrap().contains("drawing"));

    let root = project.root().to_owned();
    drop(project);
    let mut reopened = Project::open(&root).unwrap();
    assert_eq!(reopened.shot(shot).unwrap().drawings(), &drawings);

    // Without drawings the file goes.
    reopened.set_drawings(shot, Drawings::default()).unwrap();
    assert!(!conf.exists());
    assert!(reopened.shot(shot).unwrap().drawings().is_empty());
}

#[test]
fn xsheet_moves_with_its_shot() {
    let (_dir, mut project) = new_project();
    let one = project.add_scene("One").unwrap();
    let two = project.add_scene("Two").unwrap();
    let shot = project.add_shot(one, "Shot").unwrap();
    project
        .set_xsheet_cell(shot, 4, Column::Camera, "push in")
        .unwrap();
    let moved = project.move_shot_to(shot, two, 0).unwrap();
    assert_eq!(
        project
            .shot(moved)
            .unwrap()
            .xsheet()
            .cell(4, Column::Camera),
        "push in"
    );
    let root = project.root().to_owned();
    drop(project);
    let reopened = Project::open(&root).unwrap();
    assert_eq!(
        reopened
            .shot(moved)
            .unwrap()
            .xsheet()
            .cell(4, Column::Camera),
        "push in"
    );
}

/// Stages a file to import, as importing an audio file or video does.
fn stage(project: &Project, name: &str, contents: &[u8]) -> PathBuf {
    let dir = project.import_dir().join(name);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    fs::write(&path, contents).unwrap();
    path
}

/// Files in the project trash, by name.
fn trashed(project: &Project) -> Vec<String> {
    let mut names = Vec::new();
    let mut dirs = vec![project.root().join(disk::TRASH_DIR)];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            if entry.file_type().unwrap().is_dir() {
                dirs.push(entry.path());
            } else {
                names.push(entry.file_name().into_string().unwrap());
            }
        }
    }
    names.sort();
    names
}

#[test]
fn audio_clips_are_kept_in_the_shot_and_round_trip_through_disk() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let conf = project.root().join("0001_SCENE/0001_SHOT/shot.conf");
    assert!(!fs::read_to_string(&conf).unwrap().contains("audio"));

    let staged = stage(&project, "line.wav", b"one");
    let first = project
        .add_audio_clip(shot, &staged, "line.wav", 1)
        .unwrap();
    assert_eq!(first, "line.wav");
    assert!(!staged.exists());
    // A second file with the same name is numbered.
    let staged = stage(&project, "line.wav", b"two");
    let second = project
        .add_audio_clip(shot, &staged, "line.wav", 13)
        .unwrap();
    assert_eq!(second, "line (2).wav");
    let path = project.audio_path(shot, &second);
    assert!(path.ends_with("0001_SCENE/0001_SHOT/audio/line (2).wav"));
    assert_eq!(fs::read(&path).unwrap(), b"two");

    // Moved before the shot and turned down, kept within the volumes
    // offered.
    project
        .set_audio_clip(
            shot,
            Clip {
                file: second.clone(),
                frame: -24,
                volume: 500,
                heard: false,
            },
        )
        .unwrap();
    let text = fs::read_to_string(&conf).unwrap();
    assert!(text.contains("[[audio.clips]]"), "{text}");

    let root = project.root().to_owned();
    drop(project);
    let mut project = Project::open(&root).unwrap();
    let audio = project.shot(shot).unwrap().audio().clone();
    assert_eq!(audio.clips.len(), 2);
    assert_eq!(
        audio.clip(&second),
        Some(&Clip {
            file: second.clone(),
            frame: -24,
            volume: MAX_VOLUME,
            heard: false,
        })
    );

    // Removing a clip puts its file in the trash (P8).
    project.remove_audio_clip(shot, &first).unwrap();
    assert!(!project.audio_path(shot, &first).exists());
    assert_eq!(trashed(&project), ["line.wav"]);
    assert_eq!(project.shot(shot).unwrap().audio().clips.len(), 1);
    assert!(project.remove_audio_clip(shot, &first).is_err());
    // Hidden or empty names are refused.
    let staged = stage(&project, "x", b"x");
    assert!(project.add_audio_clip(shot, &staged, ".hidden", 1).is_err());
}

#[test]
fn a_failed_reference_replacement_keeps_the_previous_files_and_settings() {
    let (_dir, mut project, take) = new_take();
    let shot = take.shot_id();
    let staged = stage(&project, "walk.mp4", b"original");
    project.set_reference(shot, &staged, "walk.mp4").unwrap();
    let mut reference = project.shot_audio(shot).unwrap().reference.unwrap();
    reference.frame = 9;
    project
        .set_reference_settings(shot, reference.clone())
        .unwrap();
    let original = project.reference_path(shot, "walk.mp4");
    let notes = project.reference_path(shot, "notes");
    fs::write(&notes, "keep").unwrap();

    // Even a missing staged file must leave the previous import intact.
    assert!(project.set_reference(shot, &staged, "missing.mov").is_err());
    assert_eq!(fs::read(&original).unwrap(), b"original");
    let root = project.root().to_owned();
    let blocker = block_writes(&root.join(project.shot_relative(shot)).join(SHOT_CONF));
    for name in ["run.mov", "walk.mp4"] {
        let staged = stage(&project, name, b"replacement");
        assert!(project.set_reference(shot, &staged, name).is_err());
        assert_eq!(fs::read(staged).unwrap(), b"replacement");
        assert_eq!(fs::read(&original).unwrap(), b"original");
        assert_eq!(fs::read(&notes).unwrap(), b"keep");
        assert!(!project.reference_path(shot, "run.mov").exists());
        assert!(trashed(&project).is_empty());
        assert_eq!(
            project.shot_audio(shot).unwrap().reference.as_ref(),
            Some(&reference)
        );
    }
    fs::remove_dir(blocker).unwrap();
    drop(project);
    let reopened = Project::open(&root).unwrap();
    assert_eq!(
        reopened.shot_audio(shot).unwrap().reference,
        Some(reference)
    );
}

#[test]
fn reference_video_is_replaced_and_removed_through_the_trash() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let staged = stage(&project, "walk.mp4", b"walk");
    project.set_reference(shot, &staged, "walk.mp4").unwrap();
    let reference = project.shot(shot).unwrap().audio().reference.clone();
    assert_eq!(
        reference,
        Some(Reference {
            file: "walk.mp4".into(),
            frame: 1,
            audio: true,
            volume: DEFAULT_VOLUME,
        })
    );
    project
        .set_reference_settings(
            shot,
            Reference {
                file: "ignored.mp4".into(),
                frame: 5,
                audio: false,
                volume: 50,
            },
        )
        .unwrap();
    let reference = project
        .shot(shot)
        .unwrap()
        .audio()
        .reference
        .clone()
        .unwrap();
    assert_eq!(reference.file, "walk.mp4");
    assert_eq!((reference.frame, reference.audio), (5, false));

    // A new video replaces it, and the old one goes to the trash.
    let staged = stage(&project, "run.mov", b"run");
    project.set_reference(shot, &staged, "run.mov").unwrap();
    assert!(project.reference_path(shot, "run.mov").is_file());
    assert!(!project.reference_path(shot, "walk.mp4").exists());
    assert_eq!(trashed(&project), ["walk.mp4"]);
    let reference = project
        .shot(shot)
        .unwrap()
        .audio()
        .reference
        .clone()
        .unwrap();
    assert_eq!((reference.frame, reference.audio), (1, true));

    project.remove_reference(shot).unwrap();
    assert!(project.shot(shot).unwrap().audio().is_empty());
    assert_eq!(trashed(&project), ["run.mov", "walk.mp4"]);
    assert!(project.remove_reference(shot).is_err());
}

#[test]
fn audio_changes_are_undone_through_the_trash() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let staged = stage(&project, "line.wav", b"line");
    let file = project
        .add_audio_clip(shot, &staged, "line.wav", 1)
        .unwrap();
    let staged = stage(&project, "walk.mp4", b"walk");
    project.set_reference(shot, &staged, "walk.mp4").unwrap();
    let before = project.shot(shot).unwrap().audio().clone();
    let path = project.audio_path(shot, &file);

    // Undoing a removal brings the file back from the trash (AU14).
    let mut moved = project.remove_audio_clip(shot, &file).unwrap();
    assert_eq!(moved.len(), 1);
    assert!(!path.exists());
    let after = project.shot(shot).unwrap().audio().clone();
    let again = project
        .restore_audio(shot, before.clone(), &mut moved)
        .unwrap();
    assert!(moved.is_empty() && again.is_empty());
    assert_eq!(fs::read(&path).unwrap(), b"line");
    assert_eq!(project.shot(shot).unwrap().audio(), &before);
    assert!(trashed(&project).is_empty());

    // Redoing it trashes the file again, to be brought back again.
    let mut again = project.restore_audio(shot, after, &mut Vec::new()).unwrap();
    assert!(!path.exists());
    assert_eq!(trashed(&project), ["line.wav"]);

    // Undoing an addition, here the reference video, trashes its file,
    // while the file brought back stays.
    let empty = ShotAudio {
        clips: before.clips.clone(),
        ..ShotAudio::default()
    };
    let mut gone = project.restore_audio(shot, empty, &mut again).unwrap();
    assert!(path.is_file());
    assert!(!project.reference_path(shot, "walk.mp4").exists());
    assert_eq!(trashed(&project), ["walk.mp4"]);
    project
        .restore_audio(shot, before.clone(), &mut gone)
        .unwrap();
    assert!(project.reference_path(shot, "walk.mp4").is_file());
    assert_eq!(project.shot(shot).unwrap().audio(), &before);

    // A file in the way of one coming back is never replaced.
    let mut moved = project.remove_audio_clip(shot, &file).unwrap();
    fs::write(&path, b"other").unwrap();
    assert!(
        project
            .restore_audio(shot, before.clone(), &mut moved)
            .is_err()
    );
    assert_eq!(moved.len(), 1);
    assert_eq!(fs::read(&path).unwrap(), b"other");
}

/// AU14: a shot's sounds come back to where the shot is, not to where it
/// was when they were removed.
#[test]
fn removed_audio_comes_back_to_a_renamed_shot() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Before").unwrap();
    let staged = stage(&project, "line.wav", b"line");
    project
        .add_audio_clip(shot, &staged, "line.wav", 1)
        .unwrap();
    let staged = stage(&project, "walk.mp4", b"walk");
    project.set_reference(shot, &staged, "walk.mp4").unwrap();
    let both = project.shot_audio(shot).unwrap();
    let mut clip = project.remove_audio_clip(shot, "line.wav").unwrap();
    let without_clip = project.shot_audio(shot).unwrap();
    let mut reference = project.remove_reference(shot).unwrap();
    let old = project.root().join(project.shot_relative(shot));

    project.rename_shot(shot, "After").unwrap();
    project.rename_scene(scene, "Other").unwrap();
    project
        .restore_audio(shot, without_clip, &mut reference)
        .unwrap();

    // One that cannot come back yet stays in the trash, to be tried again.
    let line = project.audio_path(shot, "line.wav");
    fs::create_dir_all(line.parent().unwrap()).unwrap();
    fs::write(&line, b"other").unwrap();
    assert!(
        project
            .restore_audio(shot, both.clone(), &mut clip)
            .is_err()
    );
    assert_eq!(clip.len(), 1);
    assert_eq!(fs::read(&line).unwrap(), b"other");
    fs::remove_file(&line).unwrap();
    project
        .restore_audio(shot, both.clone(), &mut clip)
        .unwrap();

    assert!(!old.exists());
    assert!(trashed(&project).is_empty());
    let root = project.root().to_owned();
    drop(project);
    let project = Project::open(&root).unwrap();
    assert_eq!(project.shot_audio(shot).unwrap(), both);
    let read = |path| fs::read(path).unwrap();
    assert_eq!(read(project.audio_path(shot, "line.wav")), b"line");
    assert_eq!(read(project.reference_path(shot, "walk.mp4")), b"walk");
}

/// AU14: files an undone import moved to the trash follow their shot when
/// it is reordered or moved, and never land in another of the same name
/// that has taken its place.
#[test]
fn audio_of_a_moved_shot_is_not_given_to_its_neighbor() {
    let (_dir, mut project) = new_project();
    let one = project.add_scene("Scene").unwrap();
    let two = project.add_scene("Scene").unwrap();
    let mut shot = project.add_shot(one, "Shot").unwrap();
    let mut neighbor = project.add_shot(one, "Shot").unwrap();
    let staged = stage(&project, "line.wav", b"line");
    project
        .add_audio_clip(shot, &staged, "line.wav", 1)
        .unwrap();
    let staged = stage(&project, "walk.mp4", b"walk");
    project.set_reference(shot, &staged, "walk.mp4").unwrap();
    let imported = project.shot_audio(shot).unwrap();

    for (scene, to) in [(one, 1), (two, 0)] {
        let mut undone = project
            .restore_audio(shot, ShotAudio::default(), &mut Vec::new())
            .unwrap();
        assert_eq!(undone.len(), 2);
        let old = project.shot_relative(shot);
        shot = project.move_shot_to(shot, scene, to).unwrap();
        neighbor.shot = 0;
        // The neighbor is now in the very folder the files were in.
        assert_eq!(
            project.shot_relative(neighbor) == old,
            scene == one,
            "{old:?}"
        );
        project
            .restore_audio(shot, imported.clone(), &mut undone)
            .unwrap();
        for path in [
            project.audio_path(shot, "line.wav"),
            project.reference_path(shot, "walk.mp4"),
        ] {
            assert!(path.is_file(), "{path:?}");
        }
        assert!(!project.audio_path(neighbor, "line.wav").exists());
        assert!(!project.reference_path(neighbor, "walk.mp4").exists());
        assert!(scene == one || !project.root().join(old).exists());
    }
}

#[test]
fn audio_moves_with_its_shot() {
    let (_dir, mut project) = new_project();
    let one = project.add_scene("One").unwrap();
    let two = project.add_scene("Two").unwrap();
    let shot = project.add_shot(one, "Shot").unwrap();
    let staged = stage(&project, "line.wav", b"line");
    project
        .add_audio_clip(shot, &staged, "line.wav", 3)
        .unwrap();
    let moved = project.move_shot_to(shot, two, 0).unwrap();
    assert_eq!(project.shot(moved).unwrap().audio().clips[0].frame, 3);
    assert!(project.audio_path(moved, "line.wav").is_file());
}

fn dmx_light(name: &str) -> Light {
    Light {
        id: 0,
        name: name.to_owned(),
        rest: None,
        output: Output::Dmx(Fixture::default()),
    }
}

fn lit(frame: u32, intensity: f32) -> Key {
    Key {
        frame,
        look: Look {
            intensity,
            color: None,
        },
        fade: Fade::Linear,
    }
}

#[test]
fn lights_are_the_projects_and_never_reuse_an_id() {
    let (_dir, mut project) = new_project();
    let key = project.add_light(dmx_light("Key")).unwrap();
    let fill = project.add_light(dmx_light("  Fill ")).unwrap();
    assert_eq!((key, fill), (1, 2));
    assert_eq!(project.light(fill).unwrap().name, "Fill");
    assert!(project.add_light(dmx_light("  ")).is_err());

    let mut renamed = project.light(key).unwrap().clone();
    renamed.name = "Key light".into();
    renamed.output = Output::HomeAssistant(Entity {
        entity: "light.key".into(),
        dims: true,
        ..Entity::default()
    });
    project.set_light(renamed.clone()).unwrap();
    project.remove_light(fill).unwrap();

    let root = project.root().to_owned();
    drop(project);
    let mut reopened = Project::open(&root).unwrap();
    assert_eq!(reopened.lights(), &[renamed]);
    // The removed light's id is not given again.
    assert_eq!(reopened.add_light(dmx_light("Back")).unwrap(), 3);
}

#[test]
fn a_project_that_gave_out_the_last_light_id_opens_and_adds_no_more() {
    // Found by fuzzing (B12): opening it overflowed the next id.
    let (_dir, mut project) = new_project();
    project.add_light(dmx_light("Key")).unwrap();
    project.conf.lights[0].id = u32::MAX;
    project.save_project_conf().unwrap();
    let root = project.root().to_owned();
    drop(project);

    let mut reopened = Project::open(&root).unwrap();
    assert!(reopened.add_light(dmx_light("Fill")).is_err());
    assert_eq!(reopened.lights().len(), 1);
}

#[test]
fn a_take_that_holds_the_last_image_number_opens_and_captures_no_more() {
    // Found by fuzzing (B12): opening it overflowed the next frame number.
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let take = project.add_take(shot).unwrap();
    let conf = project.take_path(take).join(TAKE_CONF);
    let root = project.root().to_owned();
    drop(project);
    fs::write(conf, "next_frame = 5\nframes = [1, 4294967295]\n").unwrap();

    let mut reopened = Project::open(&root).unwrap();
    assert_eq!(reopened.take(take).unwrap().frames(), [1, u32::MAX]);
    assert!(reopened.add_frame(take, 9, capture(1), None).is_err());
    assert_eq!(reopened.take(take).unwrap().next_frame(), u32::MAX);
}

#[test]
fn a_shot_that_gave_out_the_last_numbers_opens_and_adds_no_more() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let conf = project.root().join("0001_SCENE/0001_SHOT/shot.conf");
    let root = project.root().to_owned();
    drop(project);
    fs::write(
        conf,
        "name = \"Shot\"\nnext_take = 4294967295\nnext_test = 4294967295\n",
    )
    .unwrap();

    let mut reopened = Project::open(&root).unwrap();
    assert!(reopened.add_take(shot).is_err());
    assert!(
        reopened
            .add_test_shot(shot, capture(1), CameraSettings::default())
            .is_err()
    );
    assert!(reopened.shot(shot).unwrap().takes().is_empty());
}

#[test]
fn the_last_numbers_a_name_can_hold_are_found_again() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    project
        .update_shot(shot, |conf| conf.next_take = LAST_TAKE)
        .unwrap();
    let take = project.add_take(shot).unwrap();
    assert!(project.add_take(shot).is_err());
    project.take_mut(take).unwrap().next_frame = LAST_IMAGE;
    project.add_frame_now(take, 0, &capture(1), None).unwrap();
    assert!(project.add_frame(take, 1, capture(1), None).is_err());
    let root = project.root().to_owned();
    drop(project);

    let reopened = Project::open(&root).unwrap();
    assert_eq!(reopened.take(take).unwrap().frames(), [LAST_IMAGE]);
}

#[test]
fn lighting_is_the_shots_and_goes_with_its_lights() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let other = project.add_shot(scene, "Other").unwrap();
    let key = project.add_light(dmx_light("Key")).unwrap();
    let fill = project.add_light(dmx_light("Fill")).unwrap();
    let conf = project.root().join("0001_SCENE/0001_SHOT/lighting.conf");
    assert!(!conf.exists());

    let mut lighting = ShotLighting::default();
    lighting.set_key(key, lit(1, 100.0));
    lighting.set_key(key, lit(13, 0.0));
    lighting.set_key(fill, lit(5, 40.0));
    project.set_lighting(shot, lighting.clone()).unwrap();
    project.set_lighting(other, lighting.clone()).unwrap();
    assert!(conf.is_file());
    assert_eq!(
        project
            .shot(shot)
            .unwrap()
            .lighting()
            .look(key, 7)
            .unwrap()
            .intensity,
        50.0
    );

    // Removing a light takes its keys from every shot.
    project.remove_light(fill).unwrap();
    for id in [shot, other] {
        assert!(project.shot(id).unwrap().lighting().keys(fill).is_empty());
        assert_eq!(project.shot(id).unwrap().lighting().keys(key).len(), 2);
    }

    let root = project.root().to_owned();
    drop(project);
    let mut reopened = Project::open(&root).unwrap();
    assert_eq!(reopened.shot(shot).unwrap().lighting().keys(key).len(), 2);

    // Without keys the file goes.
    reopened
        .set_lighting(shot, ShotLighting::default())
        .unwrap();
    assert!(!conf.exists());
}

fn moco_key(frame: u32, value: f32) -> MocoKey {
    MocoKey {
        frame,
        value,
        fade: Fade::Linear,
    }
}

/// The rig's axes are the project's, saved in `project.conf`; a shot's keys
/// are its own, saved in `moco.conf` beside `shot.conf`, which goes once
/// they are all removed, and move with the shot (MC1, MC2, P12).
#[test]
fn moco_keys_are_the_shots_and_go_with_their_axes() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let other = project.add_shot(scene, "Other").unwrap();
    assert!(project.axes().is_empty(), "nothing is on the rig at first");
    let focus = project
        .add_axis(Axis::new(AxisKind::Focus, "Focus".into()))
        .unwrap();
    // A camera has one focus.
    assert!(
        project
            .add_axis(Axis::new(AxisKind::Focus, "Again".into()))
            .is_err()
    );
    let conf = project.root().join("0001_SCENE/0001_SHOT/moco.conf");
    assert!(!conf.exists());

    let mut moco = ShotMoco::default();
    moco.set_key(focus, moco_key(1, 20.0));
    moco.set_key(focus, moco_key(11, 70.0));
    // Keys of an axis the project lacks are left out.
    moco.set_key(99, moco_key(1, 20.0));
    project.set_moco(shot, moco.clone()).unwrap();
    project.set_moco(other, moco).unwrap();
    assert!(conf.is_file());
    assert_eq!(project.shot(shot).unwrap().moco().tracks.len(), 1);
    assert_eq!(
        project.shot(shot).unwrap().moco().value(focus, 6),
        Some(45.0)
    );

    // The keys go with the shot when it moves.
    project.move_shot(shot, 1).unwrap();
    let moved = ShotId { scene, shot: 1 };
    assert_eq!(project.shot(moved).unwrap().moco().keys(focus).len(), 2);

    let mut axis = project.axis(focus).unwrap().clone();
    axis.settle = 2.5;
    axis.name = "Lens".into();
    project.set_axis(axis).unwrap();
    let root = project.root().to_owned();
    drop(project);
    let mut reopened = Project::open(&root).unwrap();
    assert_eq!(reopened.axis(focus).unwrap().settle, 2.5);
    assert_eq!(reopened.axis(focus).unwrap().name, "Lens");
    assert_eq!(
        reopened.shot(moved).unwrap().moco().value(focus, 6),
        Some(45.0)
    );

    // Removing the axis takes its keys from every shot, and its files go.
    reopened.remove_axis(focus).unwrap();
    assert!(reopened.axes().is_empty());
    for id in [moved, ShotId { scene, shot: 0 }] {
        assert!(reopened.shot(id).unwrap().moco().is_empty());
        let dir = reopened.root().join(reopened.shot_relative(id));
        assert!(!dir.join(MOCO_CONF).exists());
    }
    // Its id is never given out again.
    let again = reopened
        .add_axis(Axis::new(AxisKind::Focus, "Focus".into()))
        .unwrap();
    assert_ne!(again, focus);
}

/// A motor is an axis of a named controller; motors of two controllers may
/// share a number, and renaming a controller takes its motors with it
/// (MC10, MC11).
#[test]
fn motors_go_with_their_controllers_name() {
    let (_dir, mut project) = new_project();
    let motor = |controller: &str, axis| Axis {
        motor: Some(Motor::new(controller, axis)),
        ..Axis::new(AxisKind::Motor, "Motor".into())
    };
    let slider = project.add_axis(motor("slider", 1)).unwrap();
    let pan = project.add_axis(motor("pan", 1)).unwrap();
    assert!(project.add_axis(motor("pan", 1)).is_err());
    // Two motors cannot become one.
    assert!(project.rename_controller("pan", "slider").is_err());
    assert_eq!(
        project
            .axis(pan)
            .unwrap()
            .motor
            .as_ref()
            .unwrap()
            .controller,
        "pan"
    );
    project.rename_controller("slider", "dolly").unwrap();
    let root = project.root().to_owned();
    drop(project);
    let reopened = Project::open(&root).unwrap();
    let controller = |id| reopened.axis(id).unwrap().motor.clone().unwrap().controller;
    assert_eq!(controller(slider), "dolly");
    assert_eq!(controller(pan), "pan");
}

#[test]
fn keys_of_lights_the_project_lacks_are_left_out() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let key = project.add_light(dmx_light("Key")).unwrap();
    let conf = project.root().join("0001_SCENE/0001_SHOT/lighting.conf");
    fs::write(
        &conf,
        "[[tracks]]\nlight = 1\n[[tracks.keys]]\nframe = 2\nintensity = 50\n\
         [[tracks]]\nlight = 9\n[[tracks.keys]]\nframe = 1\nintensity = 50\n",
    )
    .unwrap();
    let root = project.root().to_owned();
    drop(project);
    let reopened = Project::open(&root).unwrap();
    let lighting = reopened.shot(shot).unwrap().lighting();
    assert_eq!(lighting.keys(key).len(), 1);
    assert!(lighting.keys(9).is_empty());
}

#[test]
fn conflicting_names_do_not_block_reopening_or_overwrite_files() {
    let (_dir, mut p, take) = new_take();
    let root = p.root().to_owned();
    for path in ["0001_OTHER", "0001_SCENE/0001_WIDE"] {
        fs::create_dir(root.join(path)).unwrap();
    }
    assert!(p.rename_scene(0, "Other").is_err());
    assert!(p.rename_shot(take.shot_id(), "Wide").is_err());
    drop(p);
    let mut p = Project::open(&root).unwrap();
    assert_eq!(p.shot(take.shot_id()).unwrap().name(), "Shot");
    assert!(p.recovery_errors().next().is_none());
    // A previous version already wrote the config before the rename failed.
    p.update_shot(take.shot_id(), |shot| shot.name = "Wide".into())
        .unwrap();
    drop(p);
    let mut p = Project::open(&root).unwrap();
    assert_eq!(p.recovery_errors().count(), 1);
    assert!(p.take_path(take).join(TAKE_CONF).is_file());
    assert!(
        fs::read_dir(root.join("0001_SCENE/0001_WIDE"))
            .unwrap()
            .next()
            .is_none()
    );
    p.rename_shot(take.shot_id(), "Close").unwrap();
    drop(p);
    assert!(Project::open(&root).unwrap().take(take).is_some());
}

#[test]
fn long_unicode_directory_names_leave_room_for_staging() {
    let (_dir, mut p, take) = new_take();
    let root = p.root().to_owned();
    let long = "𐐀".repeat(62);
    p.rename_shot(take.shot_id(), &long).unwrap();
    p.add_shot(0, "Other").unwrap();
    p.move_shot(take.shot_id(), 1).unwrap();
    drop(p);
    let p = Project::open(&root).unwrap();
    assert_eq!(p.scenes()[0].shots()[1].name(), long);
    assert!(leftovers(&root).is_empty());
}

#[test]
fn blocked_reorders_keep_the_active_take_and_the_disk_order() {
    let (_dir, mut project, take) = new_take();
    let first = take.shot_id();
    project.add_shot(first.scene, "Close").unwrap();
    let second = project.add_scene("Other").unwrap();
    project.add_shot(second, "Insert").unwrap();
    project.set_active(Some(take)).unwrap();
    let root = project.root().to_owned();
    let blockers = [
        "0001_OTHER",
        "0001_SCENE/0001_CLOSE",
        "0002_OTHER/0001_SHOT",
    ];
    for path in blockers {
        fs::write(root.join(path), b"keep").unwrap();
    }

    assert!(project.move_scene(0, 1).is_err());
    assert_eq!(project.active(), Some(take));
    assert_eq!(project.scenes()[0].name(), "Scene");
    assert!(project.move_shot(first, 1).is_err());
    assert_eq!(project.active(), Some(take));
    assert_eq!(project.shot(first).unwrap().name(), "Shot");
    assert!(project.move_shot_to(first, second, 0).is_err());
    assert_eq!(project.active(), Some(take));
    assert!(project.take_path(take).join(TAKE_CONF).is_file());
    drop(project);

    let reopened = Project::open(&root).unwrap();
    assert_eq!(reopened.active(), Some(take));
    assert_eq!(reopened.shot(first).unwrap().name(), "Shot");
    assert_eq!(reopened.scenes()[second].shots().len(), 1);
    assert!(leftovers(&root).is_empty());
    for path in blockers {
        assert_eq!(fs::read(root.join(path)).unwrap(), b"keep");
    }
}

#[test]
fn reorders_roll_back_when_the_active_position_cannot_be_saved() {
    let (_dir, mut project, take) = new_take();
    let first = take.shot_id();
    project.add_shot(first.scene, "Shot").unwrap();
    let other = project.add_scene("Other").unwrap();
    project.set_active(Some(take)).unwrap();
    let root = project.root().to_owned();
    let original = project.take_path(take);
    let blocker = block_writes(&root.join(PROJECT_CONF));
    assert!(project.reorder_scenes(&[1, 0]).is_err());
    assert_eq!(project.active(), Some(take));
    assert!(project.move_shot(first, 1).is_err());
    assert_eq!(project.active(), Some(take));
    assert!(project.move_shot_to(first, other, 0).is_err());
    assert_eq!(project.active(), Some(take));
    assert_eq!(project.take_path(take), original);
    assert!(original.join(TAKE_CONF).is_file());
    fs::remove_dir(blocker).unwrap();
    assert!(leftovers(&root).is_empty());
    drop(project);
    let reopened = Project::open(&root).unwrap();
    assert_eq!(reopened.active(), Some(take));
    assert!(reopened.take(take).is_some());
}

/// A scene "S1" and a scene "S2", each with shots "A" and "B", each with a
/// take holding one captured frame.
fn filmed() -> (tempfile::TempDir, Project) {
    let (dir, mut project) = new_project();
    for scene_name in ["S1", "S2"] {
        let scene = project.add_scene(scene_name).unwrap();
        for shot_name in ["A", "B"] {
            let shot = project.add_shot(scene, shot_name).unwrap();
            let take = project.add_take(shot).unwrap();
            project.add_frame_now(take, 0, &capture(1), None).unwrap();
        }
    }
    (dir, project)
}

/// The scene and shot names in order, as "S1/A".
fn outline(project: &Project) -> Vec<String> {
    project
        .scenes()
        .iter()
        .flat_map(|scene| {
            scene
                .shots()
                .iter()
                .map(move |shot| format!("{}/{}", scene.name(), shot.name()))
        })
        .collect()
}

#[test]
fn a_removed_scene_is_put_back_in_its_place() {
    let (_dir, mut project) = filmed();
    let before = outline(&project);
    project.remove_scene(0).unwrap();
    let removed = project.removed();
    assert_eq!(removed.len(), 1);
    assert_eq!(
        removed[0].kind,
        RemovedKind::Scene {
            name: "S1".to_owned()
        }
    );
    assert_eq!(removed[0].blocked, None);

    project.restore(&removed[0]).unwrap();
    assert_eq!(outline(&project), before);
    assert_eq!(dirs(project.root()), [".trash", "0001_S1", "0002_S2"]);
    let take = ShotId { scene: 0, shot: 1 }.take(1);
    assert_eq!(frames(&project, take), [1]);
    // Nothing is left in the trash for it, and nothing half moved.
    assert!(project.removed().is_empty());
    assert!(trashed(&project).is_empty());
    assert!(leftovers(project.root()).is_empty());
    let root = project.root().to_owned();
    drop(project);
    let reopened = Project::open(&root).unwrap();
    assert_eq!(outline(&reopened), before);
}

#[test]
fn a_removed_shot_is_put_back_and_the_active_take_follows_it() {
    let (_dir, mut project) = filmed();
    let before = outline(&project);
    let b = ShotId { scene: 1, shot: 1 };
    project.set_active(Some(b.take(1))).unwrap();
    project.remove_shot(ShotId { scene: 1, shot: 0 }).unwrap();
    assert_eq!(project.active(), Some(ShotId { scene: 1, shot: 0 }.take(1)));

    let removed = project.removed();
    assert_eq!(
        removed[0].kind,
        RemovedKind::Shot {
            scene: "S2".to_owned(),
            name: "A".to_owned()
        }
    );
    project.restore(&removed[0]).unwrap();
    assert_eq!(outline(&project), before);
    // The take that was active is still the active one.
    assert_eq!(project.active(), Some(b.take(1)));
    let scene = project.root().join("0002_S2");
    assert_eq!(dirs(&scene), ["0001_A", "0002_B"]);
    assert!(leftovers(project.root()).is_empty());
}

#[test]
fn a_removed_take_is_put_back_in_number_order() {
    let (_dir, mut project) = filmed();
    let shot = ShotId { scene: 0, shot: 0 };
    let second = project.add_take(shot).unwrap();
    project.add_frame_now(second, 0, &capture(2), None).unwrap();
    project.remove_take(shot.take(1)).unwrap();

    let removed = project.removed();
    assert_eq!(
        removed[0].kind,
        RemovedKind::Take {
            scene: "S1".to_owned(),
            shot: "A".to_owned(),
            number: 1
        }
    );
    project.restore(&removed[0]).unwrap();
    let numbers: Vec<u32> = project
        .shot(shot)
        .unwrap()
        .takes()
        .iter()
        .map(Take::number)
        .collect();
    assert_eq!(numbers, [1, 2]);
    assert_eq!(frames(&project, shot.take(1)), [1]);
    // A take put back gets no new number, and new takes still never reuse
    // one.
    assert_eq!(project.add_take(shot).unwrap().take, 3);
}

/// A shot whose take `number`, of three frames in an order of their own and
/// with notes, is in the trash, and which was then removed and made again
/// under the same name.
fn remade_shot(number: u32) -> (tempfile::TempDir, Project, TakeId) {
    let (dir, mut project, first) = new_take();
    let shot = first.shot_id();
    let mut take = first;
    while take.take < number {
        take = project.add_take(shot).unwrap();
    }
    for byte in 1..=3 {
        project
            .add_frame_now(take, 9, &capture(byte), None)
            .unwrap();
    }
    project.set_frames(take, vec![3, 1, 2]).unwrap();
    project.set_take_notes(take, "Good").unwrap();
    project.remove_take(take).unwrap();
    project.remove_shot(shot).unwrap();
    assert_eq!(project.add_shot(shot.scene, "Shot").unwrap(), shot);
    (dir, project, take)
}

/// The one take in the project trash.
fn removed_take(project: &Project) -> Removed {
    let mut takes = project.removed();
    takes.retain(|r| matches!(r.kind, RemovedKind::Take { .. }));
    assert_eq!(takes.len(), 1);
    takes.remove(0)
}

/// P19, DT2: a take put back into a shot that never gave out its number is
/// not written over by the next one.
#[test]
fn a_take_put_back_into_a_shot_made_again_keeps_its_number() {
    for number in [1, 3] {
        let (_dir, mut project, take) = remade_shot(number);
        project.restore(&removed_take(&project)).unwrap();
        let next = project.add_take(take.shot_id()).unwrap();
        assert_eq!(next.take, number + 1);
        let root = project.root().to_owned();
        drop(project);

        let project = Project::open(&root).unwrap();
        assert_eq!(project.take(take).unwrap().notes(), "Good");
        assert_eq!(frames(&project, take), [3, 1, 2]);
        assert_eq!(frames(&project, next), Vec::<u32>::new());
        assert_eq!(project.shot(take.shot_id()).unwrap().takes().len(), 2);
    }
}

/// R13: a take whose number cannot be reserved stays in the trash, whole.
#[test]
fn a_take_stays_in_the_trash_while_its_number_cannot_be_saved() {
    let (_dir, mut project, take) = remade_shot(3);
    let shot = take.shot_id();
    let conf = project
        .root()
        .join(project.shot_relative(shot))
        .join(SHOT_CONF);
    let removed = removed_take(&project);
    let blocker = block_writes(&conf);
    assert!(project.restore(&removed).is_err());
    assert!(project.take(take).is_none());
    assert!(!project.take_path(take).exists());
    assert_eq!(removed_take(&project), removed);
    fs::remove_dir(&blocker).unwrap();

    project.restore(&removed).unwrap();
    assert_eq!(frames(&project, take), [3, 1, 2]);
    let next = project.add_take(shot).unwrap();
    assert_eq!(next.take, 4);

    // A number the shot is already past needs nothing saved, and does not
    // turn it back.
    project.remove_take(take).unwrap();
    let removed = removed_take(&project);
    let blocker = block_writes(&conf);
    project.restore(&removed).unwrap();
    fs::remove_dir(blocker).unwrap();
    assert_eq!(project.add_take(shot).unwrap().take, 5);
    let root = project.root().to_owned();
    drop(project);

    let project = Project::open(&root).unwrap();
    assert_eq!(project.take(take).unwrap().notes(), "Good");
    assert_eq!(frames(&project, take), [3, 1, 2]);
}

#[test]
fn a_take_cannot_be_put_back_while_its_shot_is_gone() {
    let (_dir, mut project) = filmed();
    project
        .remove_take(ShotId { scene: 0, shot: 1 }.take(1))
        .unwrap();
    project.remove_shot(ShotId { scene: 0, shot: 1 }).unwrap();

    let removed = project.removed();
    assert_eq!(removed.len(), 2);
    // Most recent first: the shot, then its take.
    assert!(matches!(removed[0].kind, RemovedKind::Shot { .. }));
    let take = &removed[1];
    assert_eq!(take.blocked, Some(t!("project-restore-no-shot")));
    assert!(project.restore(take).is_err());
    assert!(project.removed().contains(take));

    // With its shot back, the take can follow.
    project.restore(&removed[0]).unwrap();
    let take = project.removed().remove(0);
    assert_eq!(take.blocked, None);
    project.restore(&take).unwrap();
    assert_eq!(frames(&project, ShotId { scene: 0, shot: 1 }.take(1)), [1]);
}

#[test]
fn frames_removed_by_a_frame_edit_are_not_listed() {
    let (_dir, mut project) = filmed();
    let take = ShotId { scene: 0, shot: 0 }.take(1);
    project.set_frames(take, Vec::new()).unwrap();
    assert!(!trashed(&project).is_empty());
    assert!(project.removed().is_empty());
}

#[test]
fn a_scene_put_back_beyond_the_end_goes_last() {
    let (_dir, mut project) = filmed();
    project.remove_scene(1).unwrap();
    project.remove_scene(0).unwrap();
    let removed = project.removed();
    // S2 was second, but with S1 still gone it can only be first.
    let s2 = removed
        .iter()
        .find(|r| matches!(&r.kind, RemovedKind::Scene { name } if name == "S2"))
        .unwrap();
    project.restore(s2).unwrap();
    assert_eq!(outline(&project), ["S2/A", "S2/B"]);
    assert_eq!(dirs(project.root()), [".trash", "0001_S2"]);
}

#[test]
fn a_removed_scene_shows_its_frames_and_the_last_of_them() {
    let (_dir, mut project) = filmed();
    let shot = ShotId { scene: 0, shot: 1 };
    let take = project.add_take(shot).unwrap();
    project.add_frame_now(take, 0, &capture(2), None).unwrap();
    project.add_frame_now(take, 1, &capture(3), None).unwrap();
    project.remove_scene(0).unwrap();
    let preview = &project.removed()[0].preview;
    // A's take, and B's two takes.
    assert_eq!(preview.frames, 4);
    // The last frame of B's second take, which has no low resolution
    // preview, so its high resolution one.
    let cover = preview.cover.as_ref().unwrap();
    assert!(cover.is_file());
    assert_eq!(std::fs::read(cover).unwrap(), vec![3; 4]);
}

#[test]
fn a_removed_take_without_frames_has_no_cover() {
    let (_dir, mut project) = filmed();
    let take = project.add_take(ShotId { scene: 0, shot: 0 }).unwrap();
    project.remove_take(take).unwrap();
    assert_eq!(project.removed()[0].preview, RemovedPreview::default());
}

#[test]
fn projects_of_a_newer_format_are_refused_unchanged() {
    let (_dir, project, _) = new_take();
    let root = project.root().to_owned();
    drop(project);
    let conf = root.join(PROJECT_CONF);
    let saved = fs::read_to_string(&conf).unwrap();
    assert!(saved.starts_with(&format!("format = {FORMAT}\n")));
    // Even one whose other fields this version cannot read (P20).
    let newer = format!("format = {}\nname = [\"Film\"]\n", FORMAT + 1);
    fs::write(&conf, &newer).unwrap();
    let error = Project::open(&root).err().unwrap().to_string();
    assert_eq!(error, t!("project-newer"));
    assert_eq!(fs::read_to_string(&conf).unwrap(), newer);
}

#[test]
fn projects_of_an_older_format_are_marked_when_opened() {
    let (_dir, project, _) = new_take();
    let root = project.root().to_owned();
    drop(project);
    let conf = root.join(PROJECT_CONF);
    let saved = fs::read_to_string(&conf).unwrap();
    // Before formats were numbered.
    let unmarked = saved.replacen(&format!("format = {FORMAT}\n"), "", 1);
    fs::write(&conf, unmarked).unwrap();
    assert_eq!(Project::open(&root).unwrap().name(), "Film");
    fs::write(
        &conf,
        saved.replacen(&format!("format = {FORMAT}"), "format = 0", 1),
    )
    .unwrap();
    let mut project = Project::open(&root).unwrap();
    assert!(project.recovery_errors().next().is_none());
    assert_eq!(fs::read_to_string(&conf).unwrap(), saved);
}

/// P21: with its config file and the copy both gone, a scene, shot, or take
/// opens as one whose file is damaged does, rather than vanish with its
/// footage and leave its number to another.
#[test]
fn a_level_without_any_config_file_keeps_its_footage() {
    let levels = [
        ("0001_SCENE", SCENE_CONF, "project-config-gone"),
        ("0001_SCENE/0001_SHOT", SHOT_CONF, "project-config-gone"),
        (
            "0001_SCENE/0001_SHOT/0001_TAKE",
            TAKE_CONF,
            "project-take-gone",
        ),
    ];
    // Each alone, and then all of them at once.
    for gone in [&levels[..1], &levels[1..2], &levels[2..], &levels[..]] {
        let (_dir, root, take) = project_with_every_config();
        for (dir, conf, _) in gone {
            let path = root.join(dir).join(conf);
            fs::remove_file(with_suffix(&path, ".bak")).unwrap();
            fs::remove_file(path).unwrap();
        }
        let mut project = Project::open(&root).unwrap();
        let mut said: Vec<String> = project.recovery_errors().map(|e| e.to_string()).collect();
        said.sort();
        let mut expected: Vec<String> = gone
            .iter()
            .map(|(dir, conf, message)| {
                // With the separators of the system it runs on.
                let path: PathBuf = root.join(dir).join(conf).components().collect();
                let path = path.display().to_string();
                match *message {
                    "project-take-gone" => t!("project-take-gone", path = path),
                    _ => t!("project-config-gone", path = path),
                }
            })
            .collect();
        expected.sort();
        assert_eq!(said, expected);
        let unnamed = gone.iter().any(|(_, conf, _)| *conf == SCENE_CONF);
        let name = if unnamed { "SCENE" } else { "Scene" };
        assert_eq!(project.scenes()[0].name(), name);
        let frames = project.take(take).unwrap().frames();
        let lost_order = gone.iter().any(|(_, conf, _)| *conf == TAKE_CONF);
        let order: &[u32] = if lost_order {
            &[1, 2, 3]
        } else {
            &[1, 1, 3, 2]
        };
        assert_eq!(frames, order);
        assert_eq!(project.add_take(take.shot_id()).unwrap().take, 2);
        drop(project);
        let mut project = Project::open(&root).unwrap();
        assert_eq!(project.recovery_errors().count(), 0);
    }
}

/// A folder of the user's own is never taken for part of the film, however
/// it is named, nor is one cut off while it was being made (R13).
#[test]
fn folders_without_footage_are_not_levels() {
    let (_dir, root, _) = project_with_every_config();
    fs::create_dir_all(root.join("0002_REFERENCES/pictures")).unwrap();
    fs::write(root.join("0002_REFERENCES/pictures/000001.jpg"), "").unwrap();
    fs::create_dir_all(root.join("Sketches").join(HIGH_RES_DIR)).unwrap();
    fs::create_dir(root.join("0001_SCENE/0002_NEW")).unwrap();
    let mut project = Project::open(&root).unwrap();
    assert_eq!(project.recovery_errors().count(), 0);
    assert_eq!(project.scenes().len(), 1);
    assert_eq!(project.scenes()[0].shots().len(), 1);
    assert!(root.join("0002_REFERENCES/pictures/000001.jpg").is_file());
}

/// P7, R13: a take lists a capture only once all its images are on disk, so
/// one that fails is not in its file even for a moment.
#[test]
fn a_failed_capture_is_never_listed_on_disk() {
    for in_the_way in [
        "frames/full_res/000002.cr3",
        "frames/preview/high_res/000002.jpg",
        "frames/preview/low_res/000002.jpg",
    ] {
        let (_dir, mut project, take) = new_take();
        project
            .add_frame_now(take, 0, &capture(1), Some(&[1]))
            .unwrap();
        let folder = project.root().join("0001_SCENE/0001_SHOT/0001_TAKE");
        let blocker = folder.join(in_the_way);
        assert!(blocker.parent().unwrap().is_dir(), "{in_the_way}");
        fs::write(&blocker, [0]).unwrap();
        project
            .add_frame(take, 1, capture(2), Some(vec![2]))
            .unwrap();
        let saved = saved(&mut project);
        assert!(
            matches!(saved.as_slice(), [Saved::FrameFailed(_)]),
            "{in_the_way}: {saved:?}"
        );
        let root = project.root().to_owned();
        drop(project);
        let conf: TakeConf = disk::read_config(&folder.join(TAKE_CONF)).unwrap();
        assert_eq!(conf.frames, [1], "{in_the_way}");

        // What was in the way is left as it was, and the next capture goes
        // past it (P5).
        let mut project = Project::open(&root).unwrap();
        assert_eq!(frames(&project, take), [1]);
        let next = project.add_frame_now(take, 1, &capture(3), None).unwrap();
        assert_eq!(next, 3, "{in_the_way}");
        assert_eq!(fs::read(&blocker).unwrap(), [0]);
    }
}

/// P5, P12: numbers given to what is now in the trash are not given out
/// again, also by a project opened since.
#[test]
fn numbers_in_the_trash_are_not_reused_after_reopening() {
    let (_dir, mut project, take) = new_take();
    for byte in 1..=3 {
        project
            .add_frame_now(take, 9, &capture(byte), None)
            .unwrap();
    }
    project.set_frames(take, vec![1, 2]).unwrap();
    let second = project.add_take(take.shot_id()).unwrap();
    assert_eq!(second.take, 2);
    project.remove_take(second).unwrap();
    let root = project.root().to_owned();
    drop(project);

    let mut project = Project::open(&root).unwrap();
    let frame = project.add_frame_now(take, 9, &capture(4), None).unwrap();
    assert_eq!(frame, 4);
    assert_eq!(project.add_take(take.shot_id()).unwrap().take, 3);
}

/// P21: a config file that cannot be read just now, as on a drive that is
/// failing, is not a damaged one. Putting an older copy in its place would
/// lose what it holds.
#[test]
fn a_config_file_out_of_reach_is_an_error_and_left_alone() {
    let (_dir, root, take) = project_with_every_config();
    let copies = || every_config().map(|path| fs::read(with_suffix(&root.join(path), ".bak")).ok());
    for path in every_config() {
        let path = root.join(path);
        let copy = with_suffix(&path, ".bak");
        assert!(copy.is_file(), "{}", path.display());
        let before = copies();
        // A folder by its name cannot be read, whoever runs the test.
        let aside = with_suffix(&path, ".aside");
        fs::rename(&path, &aside).unwrap();
        fs::create_dir(&path).unwrap();
        let opened = Project::open(&root);
        assert!(
            matches!(opened, Err(Error::Io { .. })),
            "{}: {:?}",
            path.display(),
            opened.err()
        );
        assert!(!with_suffix(&path, ".damaged").exists());
        assert_eq!(copies(), before);
        fs::remove_dir(&path).unwrap();
        fs::rename(&aside, &path).unwrap();
    }
    let mut project = Project::open(&root).unwrap();
    assert_eq!(project.recovery_errors().count(), 0);
    assert_eq!(frames(&project, take), [1, 1, 3, 2]);
}

/// F7: a copy that fails after its files were copied leaves nothing beside
/// the project, and the project as it was.
#[test]
fn a_copy_that_fails_part_way_leaves_nothing() {
    let (dir, mut project, take) = new_take();
    project.add_frame_now(take, 0, &capture(1), None).unwrap();
    let conf = project.root().join(PROJECT_CONF);
    fs::write(&conf, "[").unwrap();
    let dest = dir.path().join("Copy");
    assert!(copy_project(project.root(), &dest, "Copy", &AtomicBool::new(false)).is_err());
    assert_eq!(dirs(dir.path()), ["Film"]);
    assert_eq!(fs::read(&conf).unwrap(), b"[");
    assert_eq!(
        fs::read(project.full_path(take, 1).unwrap()).unwrap(),
        capture(1).full.data
    );
}

/// The name of the shot the active take is in, as W7 and DT9 keep it.
fn active_shot(project: &Project) -> String {
    let active = project.active().unwrap();
    let scene = project.scene(active.scene).unwrap().name();
    let shot = project.shot(active.shot_id()).unwrap().name();
    format!("{scene}/{shot} {}", active.take)
}

/// DT9, W7: captures go to the active take, so it stays the same one when
/// a shot or a scene comes in ahead of it.
#[test]
fn what_comes_in_ahead_of_the_active_take_leaves_it_active() {
    let (_dir, mut project) = filmed();
    let second = 1;
    let active = ShotId {
        scene: second,
        shot: 1,
    }
    .take(1);
    project.set_active(Some(active)).unwrap();
    let still = |project: &Project, what: &str| {
        assert_eq!(active_shot(project), "S2/B 1", "after {what}");
    };
    project
        .move_shot_to(ShotId { scene: 0, shot: 0 }, second, 0)
        .unwrap();
    assert_eq!(outline(&project), ["S1/B", "S2/A", "S2/A", "S2/B"]);
    still(&project, "a shot moved in ahead");
    project
        .move_shot_to(ShotId { scene: 0, shot: 0 }, second, usize::MAX)
        .unwrap();
    still(&project, "a shot moved in after");
    project.remove_scene(0).unwrap();
    still(&project, "a scene ahead was removed");
    let removed = project.removed();
    project.restore(&removed[0]).unwrap();
    still(&project, "a scene ahead was put back");
    let root = project.root().to_owned();
    drop(project);
    still(&Project::open(&root).unwrap(), "reopening");
}

/// DT12: a script that cannot be kept leaves the one before it.
#[cfg(unix)]
#[test]
fn a_script_that_cannot_be_kept_leaves_the_earlier_one() {
    let (_dir, mut project) = new_project();
    project.set_script("Film.fountain", b"draft one").unwrap();
    // A name too long for the disk.
    let long = format!("{}.fountain", "x".repeat(300));
    assert!(project.set_script(&long, b"draft two").is_err());
    assert!(project.has_script("Film.fountain", b"draft one"));
    let dir = project.script_path().unwrap();
    assert_eq!(fs::read_dir(dir.parent().unwrap()).unwrap().count(), 1);

    project.set_script("Film.fountain", b"draft two").unwrap();
    // One file on most Macs and on Windows.
    project.set_script("FILM.fountain", b"draft two").unwrap();
    assert!(project.has_script("FILM.fountain", b"draft two"));
    project
        .set_script("Final.fountain", b"draft three")
        .unwrap();
    assert!(project.has_script("Final.fountain", b"draft three"));
    assert_eq!(fs::read_dir(dir.parent().unwrap()).unwrap().count(), 1);
}

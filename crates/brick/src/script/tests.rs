use super::*;
use crate::project::{FrameRate, Project, ScriptLink};

fn new_project() -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let project = Project::create(&dir.path().join("Film"), "Film", FrameRate::default()).unwrap();
    (dir, project)
}

fn scene(number: Option<&str>, heading: &str) -> ScriptScene {
    ScriptScene::new(number.map(str::to_owned), heading.to_owned())
}

fn names(project: &Project) -> Vec<&str> {
    project
        .scenes()
        .iter()
        .map(crate::project::Scene::name)
        .collect()
}

fn import(project: &mut Project, script: &[ScriptScene]) -> Plan {
    let plan = plan(project, script);
    apply(project, &plan).unwrap();
    plan
}

#[test]
fn import_builds_the_scene_list() {
    let (_dir, mut project) = new_project();
    let mut kitchen = scene(Some("1"), "INT. KITCHEN - NIGHT");
    kitchen.synopsis = "Ana finds the brick.".into();
    let script = [kitchen, scene(Some("2"), "EXT. GARDEN - DAY")];
    let plan = import(&mut project, &script);
    assert!(plan.scenes.iter().all(|s| s.change == Change::New));
    assert_eq!(
        names(&project),
        ["INT. KITCHEN - NIGHT", "EXT. GARDEN - DAY"]
    );
    assert_eq!(project.scenes()[0].notes(), "Ana finds the brick.");
    assert_eq!(
        project.scenes()[1].script(),
        Some(&ScriptLink {
            heading: "EXT. GARDEN - DAY".into(),
            number: Some("2".into()),
        })
    );
    assert!(
        project
            .root()
            .join("0001_INT__KITCHEN___NIGHT/scene.conf")
            .is_file()
    );

    // The link to the script is saved.
    let root = project.root().to_owned();
    drop(project);
    let project = Project::open(&root).unwrap();
    assert_eq!(
        project.scenes()[0].script().unwrap().number.as_deref(),
        Some("1")
    );

    // Importing the same script again changes nothing.
    assert!(plan_is_empty(&project, &script));
}

fn plan_is_empty(project: &Project, script: &[ScriptScene]) -> bool {
    plan(project, script).is_empty(project)
}

#[test]
fn import_updates_a_revised_script() {
    let (_dir, mut project) = new_project();
    import(
        &mut project,
        &[
            scene(Some("1"), "INT. KITCHEN - NIGHT"),
            scene(Some("2"), "EXT. GARDEN - DAY"),
            scene(Some("3"), "INT. ATTIC - NIGHT"),
            scene(Some("4"), "INT. KITCHEN - NIGHT"),
        ],
    );
    // The user works on the project: shots in the garden, a renamed attic,
    // and a scene of their own after the garden.
    let garden = project.add_shot(1, "Wide").unwrap();
    project.add_take(garden).unwrap();
    project.rename_scene(2, "Attic").unwrap();
    project.add_scene("Pickup").unwrap();
    project.move_scene(4, 2).unwrap();
    assert_eq!(
        names(&project),
        [
            "INT. KITCHEN - NIGHT",
            "EXT. GARDEN - DAY",
            "Pickup",
            "Attic",
            "INT. KITCHEN - NIGHT"
        ]
    );

    // The revision renumbers, changes the garden's time of day, moves the
    // attic first, cuts the second kitchen scene, and adds a new scene. The
    // cut scene stays after the attic it followed.
    let revision = [
        scene(Some("1"), "INT. ATTIC - NIGHT"),
        scene(Some("2"), "INT. KITCHEN - NIGHT"),
        scene(Some("3"), "EXT. GARDEN - DUSK"),
        scene(Some("4"), "EXT. STREET - NIGHT"),
    ];
    let plan = import(&mut project, &revision);
    let changes: Vec<(&str, &Change)> = plan
        .scenes
        .iter()
        .map(|s| (s.name.as_str(), &s.change))
        .collect();
    assert_eq!(
        changes,
        [
            ("Attic", &Change::Unchanged),
            ("INT. KITCHEN - NIGHT", &Change::NotInScript),
            ("INT. KITCHEN - NIGHT", &Change::Unchanged),
            (
                "EXT. GARDEN - DUSK",
                &Change::Renamed {
                    from: "EXT. GARDEN - DAY".into()
                }
            ),
            ("Pickup", &Change::NotInScript),
            ("EXT. STREET - NIGHT", &Change::New),
        ]
    );
    assert_eq!(
        names(&project),
        [
            "Attic",
            "INT. KITCHEN - NIGHT",
            "INT. KITCHEN - NIGHT",
            "EXT. GARDEN - DUSK",
            "Pickup",
            "EXT. STREET - NIGHT"
        ]
    );
    // The garden kept its shot and take through the rename and move.
    let shot = &project.scenes()[3].shots()[0];
    assert_eq!(shot.name(), "Wide");
    assert_eq!(shot.takes().len(), 1);
    assert_eq!(
        project.scenes()[2].script().unwrap().number.as_deref(),
        Some("2")
    );
    assert!(plan_is_empty(&project, &revision));
}

#[test]
fn import_adopts_scenes_named_like_the_script_and_keeps_the_active_take() {
    let (_dir, mut project) = new_project();
    project.add_scene("Opening").unwrap();
    let barn = project.add_scene("INT. BARN - DAY").unwrap();
    let shot = project.add_shot(barn, "Close").unwrap();
    let take = project.add_take(shot).unwrap();
    project.set_active(Some(take)).unwrap();

    import(
        &mut project,
        &[
            scene(None, "EXT. FIELD - DAY"),
            scene(None, "int. barn - day"),
        ],
    );
    // Opening came before the barn, which is now matched, so it stays
    // first.
    assert_eq!(
        names(&project),
        ["Opening", "EXT. FIELD - DAY", "INT. BARN - DAY"]
    );
    let active = project.active().unwrap();
    assert_eq!(active.scene, 2);
    assert_eq!(project.shot(active.shot_id()).unwrap().name(), "Close");
}

#[test]
fn long_headings_are_shortened_at_a_word() {
    let heading =
        "INT. THE VERY LONG AND WINDING CORRIDOR OF THE OLD ABANDONED BRICK FACTORY - CONTINUOUS";
    let name = import::scene_name(heading);
    assert!(name.chars().count() <= crate::project::MAX_NAME_LEN);
    assert_eq!(
        name,
        "INT. THE VERY LONG AND WINDING CORRIDOR OF THE OLD ABANDONED"
    );
    let (_dir, mut project) = new_project();
    import(&mut project, &[scene(None, heading)]);
    assert_eq!(names(&project), [name.as_str()]);
    assert_eq!(project.scenes()[0].script().unwrap().heading, heading);
    assert!(plan_is_empty(&project, &[scene(None, heading)]));
}

#[test]
fn imported_scenes_are_found_in_the_script() {
    let (_dir, mut project) = new_project();
    let script = [
        scene(Some("1"), "INT. KITCHEN - NIGHT"),
        scene(Some("2"), "EXT. GARDEN - DAY"),
        scene(Some("3"), "INT. KITCHEN - NIGHT"),
    ];
    import(&mut project, &script);
    project.add_scene("EXT. GARDEN - DAY").unwrap();
    assert_eq!(locate(&project, &script), [Some(0), Some(1), Some(2), None]);

    // A scene cut from a later draft is no longer found.
    let revision = [
        scene(Some("1"), "INT. KITCHEN - NIGHT"),
        scene(Some("2"), "EXT. GARDEN - DAY"),
    ];
    import(&mut project, &revision);
    assert_eq!(locate(&project, &revision), [Some(0), Some(1), None, None]);
}

//! Turning a script's scenes into the project's scene list (DT10, DT11).

use crate::ScriptScene;
use brick_project::{self as project, MAX_NAME_LEN, Project, ScriptLink};

/// What importing does to one scene.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// A scene of the script the project does not have yet.
    New,
    /// A scene the project has, renamed after its heading changed in the
    /// script.
    Renamed { from: String },
    /// A scene the project has, left as it is.
    Unchanged,
    /// A scene of the project that is not in the script. It is kept.
    NotInScript,
}

/// One scene of the scene list after importing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedScene {
    /// The scene's current position, for scenes the project has.
    pub existing: Option<usize>,
    /// The script scene it is, for scenes in the script.
    pub script: Option<ScriptScene>,
    /// Its name after importing.
    pub name: String,
    pub change: Change,
}

/// The scene list importing a script gives, in its new order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Plan {
    pub scenes: Vec<PlannedScene>,
}

impl Plan {
    /// How many scenes have each change.
    pub fn count(&self, change: fn(&Change) -> bool) -> usize {
        self.scenes.iter().filter(|s| change(&s.change)).count()
    }

    /// Whether importing changes nothing at all, not even the order.
    pub fn is_empty(&self, project: &Project) -> bool {
        self.scenes.iter().enumerate().all(|(i, planned)| {
            planned.existing == Some(i)
                && matches!(planned.change, Change::Unchanged | Change::NotInScript)
                && planned.script.as_ref().is_none_or(|script| {
                    project.scene(i).and_then(|s| s.script()) == Some(&link(script))
                })
        })
    }
}

/// Whether a script scene is a scene of the project.
type Matcher = dyn Fn(&ScriptScene, &project::Scene) -> bool;

/// Works out how importing `script` changes the project's scenes (DT11).
///
/// Script scenes are matched to the project's scenes imported from an
/// earlier draft: first by heading and scene number together, then by
/// heading, then by location (the heading without its time of day) and scene
/// number, then by location, so scenes keep their shots when the script is
/// renumbered or a scene's time of day changes. A script scene with no match is
/// matched to a scene not yet imported whose name is the heading, then
/// added. A matched scene takes the new heading as its name unless the user
/// renamed it. The scenes follow the script's order, and scenes not in the
/// script stay after the scene they followed.
pub fn plan(project: &Project, script: &[ScriptScene]) -> Plan {
    let scenes = project.scenes();
    let matched = match_scenes(project, script, true);
    let mut used = vec![false; scenes.len()];
    for &j in matched.iter().flatten() {
        used[j] = true;
    }

    // Scenes not in the script follow the scene they followed before.
    let mut leading = Vec::new();
    let mut following: Vec<Vec<usize>> = vec![Vec::new(); scenes.len()];
    let mut last_used = None;
    for (j, used) in used.iter().enumerate() {
        if *used {
            last_used = Some(j);
        } else {
            match last_used {
                Some(after) => following[after].push(j),
                None => leading.push(j),
            }
        }
    }

    let kept = |j: usize| PlannedScene {
        existing: Some(j),
        script: None,
        name: scenes[j].name().to_owned(),
        change: Change::NotInScript,
    };
    let mut planned: Vec<PlannedScene> = leading.iter().map(|&j| kept(j)).collect();
    for (script_scene, existing) in script.iter().zip(matched) {
        let name = scene_name(&script_scene.heading);
        match existing {
            Some(j) => {
                let scene = &scenes[j];
                let renamed_by_user = scene
                    .script()
                    .is_none_or(|l| scene.name() != scene_name(&l.heading));
                let (name, change) = if renamed_by_user || scene.name() == name {
                    (scene.name().to_owned(), Change::Unchanged)
                } else {
                    let from = scene.name().to_owned();
                    (name, Change::Renamed { from })
                };
                planned.push(PlannedScene {
                    existing: Some(j),
                    script: Some(script_scene.clone()),
                    name,
                    change,
                });
                planned.extend(following[j].iter().map(|&k| kept(k)));
            }
            None => planned.push(PlannedScene {
                existing: None,
                script: Some(script_scene.clone()),
                name,
                change: Change::New,
            }),
        }
    }
    Plan { scenes: planned }
}

/// Which scene of the script each of the project's scenes is, for scenes
/// imported from it (DT12). Scenes are matched as [`plan`] matches them, so
/// after a script is imported each of its scenes is found again.
pub fn locate(project: &Project, script: &[ScriptScene]) -> Vec<Option<usize>> {
    let mut located = vec![None; project.scenes().len()];
    for (i, matched) in match_scenes(project, script, false).into_iter().enumerate() {
        if let Some(j) = matched {
            located[j] = Some(i);
        }
    }
    located
}

/// The project scene each script scene is, if any. Scenes not imported from
/// a script are matched by name only when `by_name` is set.
fn match_scenes(project: &Project, script: &[ScriptScene], by_name: bool) -> Vec<Option<usize>> {
    let scenes = project.scenes();
    let mut used = vec![false; scenes.len()];
    let mut matched: Vec<Option<usize>> = vec![None; script.len()];

    let passes: [&Matcher; 5] = [
        &|s, scene| {
            scene
                .script()
                .is_some_and(|l| same(&l.heading, &s.heading) && numbered(s, l))
        },
        &|s, scene| scene.script().is_some_and(|l| same(&l.heading, &s.heading)),
        &|s, scene| {
            scene
                .script()
                .is_some_and(|l| same(location(&l.heading), location(&s.heading)) && numbered(s, l))
        },
        &|s, scene| {
            scene
                .script()
                .is_some_and(|l| same(location(&l.heading), location(&s.heading)))
        },
        &|s, scene| scene.script().is_none() && same(scene.name(), &scene_name(&s.heading)),
    ];
    let passes = if by_name { &passes[..] } else { &passes[..4] };
    for pass in passes {
        for (i, script_scene) in script.iter().enumerate() {
            if matched[i].is_some() {
                continue;
            }
            let found = scenes
                .iter()
                .enumerate()
                .position(|(j, scene)| !used[j] && pass(script_scene, scene));
            if let Some(j) = found {
                used[j] = true;
                matched[i] = Some(j);
            }
        }
    }
    matched
}

/// Imports the scenes as planned. Each step is saved as it is made, so a
/// failure part way leaves a project that opens, and importing again
/// finishes the job.
pub fn apply(project: &mut Project, plan: &Plan) -> project::Result<()> {
    let mut order = Vec::with_capacity(plan.scenes.len());
    for planned in &plan.scenes {
        let index = match (planned.existing, &planned.script) {
            (Some(j), script) => {
                if let Some(script) = script {
                    project.set_scene_script(j, Some(link(script)))?;
                }
                if matches!(planned.change, Change::Renamed { .. }) {
                    project.rename_scene(j, &planned.name)?;
                }
                j
            }
            (None, Some(script)) => {
                project.add_script_scene(&planned.name, &script.synopsis, link(script))?
            }
            (None, None) => continue,
        };
        order.push(index);
    }
    // Scenes added since the plan was made stay at the end.
    for j in 0..project.scenes().len() {
        if !order.contains(&j) {
            order.push(j);
        }
    }
    project.reorder_scenes(&order)
}

fn link(scene: &ScriptScene) -> ScriptLink {
    ScriptLink {
        heading: scene.heading.clone(),
        number: scene.number.clone(),
    }
}

/// A heading without its time of day: `INT. KITCHEN - NIGHT` is at
/// `INT. KITCHEN`.
fn location(heading: &str) -> &str {
    [" - ", " – ", " — "]
        .iter()
        .filter_map(|dash| heading.rfind(dash))
        .max()
        .map_or(heading, |at| &heading[..at])
}

/// Whether a script scene has the scene number it had in an earlier draft.
fn numbered(scene: &ScriptScene, link: &ScriptLink) -> bool {
    scene.number.is_some() && link.number == scene.number
}

fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// A scene's name from its heading, shortened at a word to fit
/// [`MAX_NAME_LEN`].
pub fn scene_name(heading: &str) -> String {
    let heading = heading.trim();
    if heading.chars().count() <= MAX_NAME_LEN {
        return heading.to_owned();
    }
    let cut: String = heading.chars().take(MAX_NAME_LEN).collect();
    let at_word = cut
        .rfind(' ')
        .filter(|&at| at > MAX_NAME_LEN / 2)
        .map_or(cut.as_str(), |at| &cut[..at]);
    at_word.trim_end_matches([' ', '-', ',', '.']).to_owned()
}

#[cfg(test)]
mod tests;

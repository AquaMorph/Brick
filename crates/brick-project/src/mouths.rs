//! The mouths each character speaks a shot's dialogue with, marked on its
//! frames so they can be matched to it (AU18). They are part of the shot's
//! audio, saved in `shot.conf` (P12).

use serde::{Deserialize, Serialize};

use super::*;

/// The last frame a mouth can be marked on.
pub const LAST_MOUTH_FRAME: u32 = 99_999;

/// A mouth shape of the chart animators use, each for the sounds made with
/// it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mouth {
    /// A and I.
    Ai,
    E,
    O,
    U,
    /// C, D, G, K, N, R, S, Th, Y, and Z.
    Consonant,
    /// F and V.
    Fv,
    L,
    /// M, B, and P.
    Mbp,
    /// W and Q.
    Wq,
    /// Closed, not speaking.
    Rest,
}

impl Mouth {
    /// Every mouth, in the order the chart shows them.
    pub const ALL: [Mouth; 10] = [
        Mouth::Ai,
        Mouth::E,
        Mouth::O,
        Mouth::U,
        Mouth::Consonant,
        Mouth::Fv,
        Mouth::L,
        Mouth::Mbp,
        Mouth::Wq,
        Mouth::Rest,
    ];
}

/// A mouth marked on a frame, held until the next one marked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MouthMark {
    /// One based, like the X-sheet's rows (AT23).
    pub frame: u32,
    pub mouth: Mouth,
}

/// A character who speaks in a shot, and the mouths they do it with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Character {
    /// Tells the shot's characters apart, whatever they are called.
    #[serde(default)]
    pub id: u32,
    pub name: String,
    /// In frame order, one to a frame. A TOML array of tables.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mouths: Vec<MouthMark>,
}

impl Character {
    /// The mark whose mouth is held on `frame`: the last one on or before
    /// it.
    pub fn mouth_at(&self, frame: u32) -> Option<MouthMark> {
        let after = self.mouths.partition_point(|mark| mark.frame <= frame);
        self.mouths.get(after.checked_sub(1)?).copied()
    }
}

/// An id none of `characters` has.
pub fn next_character_id(characters: &[Character]) -> u32 {
    let used = |id: u32| characters.iter().any(|c| c.id == id);
    (1..).find(|&id| !used(id)).unwrap_or(0)
}

/// `characters` with ids of their own and their marks in frame order, one
/// to a frame, the last given of those that share one, leaving out frames
/// there are none of.
pub(super) fn tidy(characters: &mut [Character]) {
    let mut taken: BTreeSet<u32> = characters.iter().map(|c| c.id).collect();
    let mut free = 1;
    let mut seen = BTreeSet::from([0]);
    for character in characters {
        if !seen.insert(character.id) {
            // Counted on from the last one given, so a long list of them is
            // no slower to open.
            while !taken.insert(free) {
                free += 1;
            }
            character.id = free;
            seen.insert(free);
        }
        let marks = &mut character.mouths;
        marks.retain(|mark| (1..=LAST_MOUTH_FRAME).contains(&mark.frame));
        // Reversed, so the last of a frame's marks is the one kept.
        marks.reverse();
        marks.sort_by_key(|mark| mark.frame);
        marks.dedup_by_key(|mark| mark.frame);
    }
}

impl ShotAudio {
    pub fn character(&self, id: u32) -> Option<&Character> {
        self.characters.iter().find(|c| c.id == id)
    }

    /// The last frame a mouth is marked on, 0 with none.
    pub fn last_mouth(&self) -> usize {
        self.characters
            .iter()
            .filter_map(|c| c.mouths.last())
            .map(|mark| mark.frame as usize)
            .max()
            .unwrap_or(0)
    }
}

impl Project {
    /// Sets the characters who speak in a shot and their mouths (AU18).
    pub fn set_characters(&mut self, id: ShotId, mut characters: Vec<Character>) -> Result<()> {
        let mut audio = self.shot_audio(id)?;
        tidy(&mut characters);
        audio.characters = characters;
        self.set_audio(id, audio)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(frame: u32, mouth: Mouth) -> MouthMark {
        MouthMark { frame, mouth }
    }

    fn character(id: u32, mouths: Vec<MouthMark>) -> Character {
        Character {
            id,
            name: format!("Character {id}"),
            mouths,
        }
    }

    #[test]
    fn marks_are_in_order_and_one_to_a_frame() {
        let mut characters = [character(
            1,
            vec![
                mark(9, Mouth::O),
                mark(0, Mouth::E),
                mark(4, Mouth::Mbp),
                mark(9, Mouth::Rest),
                mark(LAST_MOUTH_FRAME + 1, Mouth::L),
            ],
        )];
        tidy(&mut characters);
        assert_eq!(
            characters[0].mouths,
            [mark(4, Mouth::Mbp), mark(9, Mouth::Rest)]
        );
    }

    #[test]
    fn characters_are_told_apart() {
        let mut characters = [0, 2, 2, 1].map(|id| character(id, Vec::new()));
        tidy(&mut characters);
        let mut ids = characters.map(|c| c.id);
        assert_eq!(ids[1], 2, "the first with an id keeps it");
        ids.sort_unstable();
        assert_eq!(ids, [1, 2, 3, 4]);
        // However many a file edited by hand leaves without one.
        let mut many = vec![character(0, Vec::new()); 20_000];
        tidy(&mut many);
        assert!((1..).zip(&many).all(|(id, c)| c.id == id));
    }

    #[test]
    fn a_mouth_is_held_until_the_next() {
        let speaker = character(1, vec![mark(4, Mouth::Mbp), mark(9, Mouth::Rest)]);
        assert_eq!(speaker.mouth_at(3), None);
        assert_eq!(speaker.mouth_at(4), Some(mark(4, Mouth::Mbp)));
        assert_eq!(speaker.mouth_at(8), Some(mark(4, Mouth::Mbp)));
        assert_eq!(speaker.mouth_at(500), Some(mark(9, Mouth::Rest)));
        assert_eq!(character(1, Vec::new()).mouth_at(1), None);
        let audio = ShotAudio {
            characters: vec![speaker, character(2, vec![mark(7, Mouth::E)])],
            ..ShotAudio::default()
        };
        assert_eq!(audio.last_mouth(), 9);
    }

    /// AU18, P12: characters are kept with the shot, whatever sounds it
    /// has.
    #[test]
    fn characters_are_saved_with_the_shot() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Film");
        let mut project = Project::create(&root, "Film", FrameRate::default()).unwrap();
        let scene = project.add_scene("Scene").unwrap();
        let shot = project.add_shot(scene, "Shot").unwrap();
        let marks: Vec<MouthMark> = (1..).zip(Mouth::ALL).map(|(f, m)| mark(f, m)).collect();
        let characters = vec![
            character(1, marks),
            character(2, Vec::new()),
            character(3, vec![mark(5, Mouth::O)]),
        ];
        project.set_characters(shot, characters.clone()).unwrap();
        drop(project);
        let project = Project::open(&root).unwrap();
        assert_eq!(project.shot(shot).unwrap().audio().characters, characters);
    }
}

//! Changing the Lighting tab's keys: shortcuts on the selected keys, going
//! from key to key, new keys, fades, and copying and pasting keys as text
//! (LT7, LT13-LT15).

use super::*;

pub(super) const FRAMES: RangeInclusive<u32> = 1..=99_999;

/// The first line of keys copied as text, so only keys are pasted (LT15).
pub(super) const CLIPBOARD_HEADER: &str = "# Brick lighting keys";

/// `keys` moved `by` frames and given `lift` more intensity, each light's
/// on and off where `dims` says it does not dim, or `None` where one would
/// leave the frames a key can be on or land on a key of its light not
/// moving with them (LT14).
pub(super) fn shifted(
    lighting: &ShotLighting,
    keys: &[(u32, Key)],
    by: i64,
    lift: f32,
    dims: impl Fn(u32) -> bool,
) -> Option<Vec<(u32, Key)>> {
    let moving: BTreeSet<KeyId> = keys.iter().map(|(l, k)| (*l, k.frame)).collect();
    keys.iter()
        .map(|&(light, key)| {
            let frame = u32::try_from(i64::from(key.frame) + by)
                .ok()
                .filter(|frame| FRAMES.contains(frame))?;
            if !moving.contains(&(light, frame)) && lighting.key(light, frame).is_some() {
                return None;
            }
            let mut look = key.look;
            if lift != 0.0 {
                look.intensity = (look.intensity + lift).clamp(0.0, MAX_INTENSITY).round();
                if !dims(light) {
                    look.intensity = if look.intensity >= MAX_INTENSITY / 2.0 {
                        MAX_INTENSITY
                    } else {
                        0.0
                    };
                }
            }
            Some((light, Key { frame, look, ..key }))
        })
        .collect()
}

/// `keys` as text for the clipboard: a TOML table of tracks as
/// `lighting.conf` has them, their frames counted from the first key on
/// frame 1, under a line saying they are lighting keys (LT15).
pub(super) fn keys_to_text(keys: &[(u32, Key)]) -> String {
    let first = keys.iter().map(|(_, k)| k.frame).min().unwrap_or(1);
    let mut clip = ShotLighting::default();
    for (light, key) in keys {
        clip.set_key(
            *light,
            Key {
                frame: key.frame - first + 1,
                ..*key
            },
        );
    }
    format!(
        "{CLIPBOARD_HEADER}\n{}",
        toml::to_string(&clip).unwrap_or_default()
    )
}

/// The keys in text copied by [`keys_to_text`], if it is that (LT15).
pub(super) fn keys_from_text(text: &str) -> Option<ShotLighting> {
    let body = text.trim_start().strip_prefix(CLIPBOARD_HEADER)?;
    let mut clip: ShotLighting = toml::from_str(body).ok()?;
    clip.tidy();
    (!clip.is_empty()).then_some(clip)
}

impl LightingTab {
    /// Runs a shortcut on the selection: adding a key for the selected
    /// light at the playhead, selecting every key, going to a key, or on
    /// the selected keys: removing them, moving them a frame earlier or
    /// later, or deselecting them, which first cancels a drag or a box
    /// (LT7, LT13, LT14).
    pub(super) fn edit_selected(
        &mut self,
        command: Command,
        project: &Project,
        lighting: &ShotLighting,
        changes: &mut Vec<Change>,
    ) {
        match command {
            Command::LightingDeselect => {
                if self.drag.take().is_some() || self.lane_drag.take().is_some() {
                    return;
                }
                if let Some(marquee) = self.marquee.take() {
                    (self.picked, self.selected, self.key) = marquee.prior;
                    return;
                }
                if self.picked.is_empty() && self.key.is_none() {
                    self.selected = None;
                } else {
                    self.deselect_keys();
                }
            }
            Command::LightingSelectAll => {
                let all = lighting
                    .tracks
                    .iter()
                    .flat_map(|track| track.keys.iter().map(|key| (track.light, key.frame)))
                    .collect();
                self.select_keys(all);
            }
            Command::LightingPreviousKey => self.go_to_key(lighting, false),
            Command::LightingNextKey => self.go_to_key(lighting, true),
            Command::LightingLaneAbove => self.select_beside(project, lighting, false),
            Command::LightingLaneBelow => self.select_beside(project, lighting, true),
            Command::LightingAddKey => {
                if let Some(light) = self.selected.and_then(|id| project.light(id))
                    && !self.locked.contains(&light.id)
                {
                    changes.push(self.new_key(light, lighting));
                }
            }
            Command::LightingRemove => {
                let remove: Vec<KeyId> = (self.picked_keys(lighting).iter())
                    .map(|(l, k)| (*l, k.frame))
                    .collect();
                if !remove.is_empty() {
                    changes.push(Change::Keys {
                        remove,
                        put: Vec::new(),
                    });
                }
            }
            Command::LightingEarlier => self.move_picked(-1, project, lighting, changes),
            Command::LightingLater => self.move_picked(1, project, lighting, changes),
            _ => {}
        }
    }

    /// Moves the selected keys `steps` frames later, or earlier, passing
    /// over other keys of their lights as a drag does, and the playhead with
    /// the key whose details show when it is on it (LT14).
    pub(super) fn move_picked(
        &mut self,
        steps: i64,
        project: &Project,
        lighting: &ShotLighting,
        changes: &mut Vec<Change>,
    ) {
        let keys = self.picked_keys(lighting);
        let frames = || keys.iter().map(|(_, key)| i64::from(key.frame));
        let (Some(first), Some(last)) = (frames().min(), frames().max()) else {
            return;
        };
        if self.drag.is_some() {
            return;
        }
        let dims = |light| project.light(light).is_none_or(|l| l.abilities().dims);
        // How far each can go with every key still on a frame there is.
        let room = i64::from(*FRAMES.start()) - first..=i64::from(*FRAMES.end()) - last;
        let (mut by, mut moved) = (0, None);
        for _ in 0..steps.abs() {
            let mut to = by + steps.signum();
            while room.contains(&to) {
                if let Some(keys) = shifted(lighting, &keys, to, 0.0, dims) {
                    (by, moved) = (to, Some(keys));
                    break;
                }
                to += steps.signum();
            }
        }
        let Some(moved) = moved else {
            return;
        };
        let ids: Vec<KeyId> = keys.iter().map(|(l, k)| (*l, k.frame)).collect();
        let along = |frame: u32| (i64::from(frame) + by).max(1) as u32;
        if self.key == Some(self.playhead_frame()) && self.timeline.playing.is_none() {
            self.timeline
                .go_to(along(self.playhead_frame()) as usize - 1);
        }
        self.key = self.key.map(along);
        self.nudging = true;
        self.picked = moved.iter().map(|(l, k)| (*l, k.frame)).collect();
        changes.push(Change::Keys {
            remove: ids,
            put: moved,
        });
    }

    /// Moves the playhead to the selected light's previous or next key, or
    /// any light's without one selected, and selects that key alone
    /// (LT13).
    pub(super) fn go_to_key(&mut self, lighting: &ShotLighting, next: bool) {
        let Some(to) = self.key_beyond(lighting, next) else {
            return;
        };
        self.timeline.go_to(to as usize - 1);
        if let Some(light) = self.selected
            && !self.locked.contains(&light)
            && lighting.key(light, to).is_some()
        {
            self.select_only(light, to);
        }
    }

    /// The frame of the selected light's previous or next key from the
    /// playhead, or any light's without one selected.
    pub(super) fn key_beyond(&self, lighting: &ShotLighting, next: bool) -> Option<u32> {
        let frames: BTreeSet<u32> = match self.selected {
            Some(light) => lighting.keys(light).iter().map(|k| k.frame).collect(),
            None => lighting
                .tracks
                .iter()
                .flat_map(|track| track.keys.iter().map(|k| k.frame))
                .collect(),
        };
        let at = self.playhead_frame();
        if next {
            frames.range(at + 1..).next().copied()
        } else {
            frames.range(..at).next_back().copied()
        }
    }

    /// Carries out copying, cutting, and pasting keys (LT15). Keys are
    /// copied as text, so they can be pasted into another shot, onto
    /// another light, or into another project.
    pub(super) fn clipboard(
        &mut self,
        ctx: &egui::Context,
        project: &Project,
        lighting: &ShotLighting,
        changes: &mut Vec<Change>,
    ) {
        for clip in std::mem::take(&mut self.clips) {
            match clip {
                Clip::Copy | Clip::Cut => {
                    let keys = self.picked_keys(lighting);
                    if keys.is_empty() {
                        continue;
                    }
                    let text = keys_to_text(&keys);
                    ctx.copy_text(text.clone());
                    self.copied = Some(text);
                    if clip == Clip::Cut {
                        changes.push(Change::Keys {
                            remove: keys.iter().map(|(l, k)| (*l, k.frame)).collect(),
                            put: Vec::new(),
                        });
                    }
                }
                Clip::Paste(text) => self.paste(&text, project, changes),
            }
        }
    }

    /// Pastes keys copied as text at the playhead (LT15): onto the
    /// selected light when they are one light's, or else onto the lights
    /// they were copied from, as each light can show them, in place of any
    /// keys on their frames. The keys pasted are selected.
    pub(super) fn paste(&mut self, text: &str, project: &Project, changes: &mut Vec<Change>) {
        let Some(clip) = keys_from_text(text) else {
            return;
        };
        let offset = self.playhead_frame() - 1;
        let onto = (clip.tracks.len() == 1)
            .then(|| self.selected.and_then(|id| project.light(id)))
            .flatten();
        let mut put = Vec::new();
        for track in &clip.tracks {
            let Some(light) = onto.or_else(|| project.light(track.light)) else {
                continue;
            };
            if self.locked.contains(&light.id) {
                continue;
            }
            let abilities = light.abilities();
            for key in &track.keys {
                let Some(frame) = key
                    .frame
                    .checked_add(offset)
                    .filter(|frame| FRAMES.contains(frame))
                else {
                    continue;
                };
                put.push((
                    light.id,
                    Key {
                        frame,
                        look: key.look.fitted(abilities),
                        ..*key
                    },
                ));
            }
        }
        if put.is_empty() {
            return;
        }
        self.select_keys(put.iter().map(|(l, k)| (*l, k.frame)).collect());
        changes.push(Change::Keys {
            remove: Vec::new(),
            put,
        });
    }

    /// Changes the fades the Fade menus set with `fade` (LT14).
    pub(super) fn set_fades(
        &self,
        lighting: &ShotLighting,
        fade: impl Fn(Fade) -> Fade,
        changes: &mut Vec<Change>,
    ) {
        let put: Vec<(u32, Key)> = self
            .fade_targets(lighting)
            .into_iter()
            .map(|(light, key)| {
                (
                    light,
                    Key {
                        fade: fade(key.fade),
                        ..key
                    },
                )
            })
            .collect();
        if !put.is_empty() {
            changes.push(Change::Keys {
                remove: Vec::new(),
                put,
            });
        }
    }

    /// A key for `light` at the playhead, looking as the light does there,
    /// so adding it changes nothing until it is changed (LT7).
    pub(super) fn new_key(&self, light: &Light, lighting: &ShotLighting) -> Change {
        let frame = u32::try_from(self.timeline.playhead + 1).unwrap_or(1);
        let look = lighting
            .look(light.id, frame)
            .unwrap_or_else(|| light.first_look());
        Change::Key {
            light: light.id,
            key: Key {
                frame,
                look,
                fade: lighting
                    .key(light.id, frame)
                    .map_or(Fade::default(), |k| k.fade),
            },
        }
    }

    /// The fades offered by name, and reversing the fade, in the toolbar's
    /// Fade menu and a key's menu, for the fade the editor shows, or every
    /// selected key's when there are several (LT14).
    pub(super) fn fade_menu(
        &self,
        ui: &mut egui::Ui,
        lighting: &ShotLighting,
        changes: &mut Vec<Change>,
    ) {
        let current = match self.fade_targets(lighting).as_slice() {
            [(_, key)] => Some(key.fade),
            _ => None,
        };
        if let Some(pick) = fade_picks(ui, current) {
            self.set_fades(lighting, |fade| pick.apply(fade), changes);
        }
    }
}

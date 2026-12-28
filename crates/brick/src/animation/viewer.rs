//! The viewer: the frame playing, a captured frame, or live view (AT9, U6).

use std::collections::HashSet;

use eframe::egui::{self, Color32, FontId, Rect, Sense, Vec2};

use crate::camera::Cameras;
use crate::cinematography::{placeholder, spinner};
use crate::guides;
use crate::theme;
use brick_project::{Preview, Project, TakeId};

use super::frame_cache::{FrameKey, Slot};
use super::playback::{End, frames_to_start, play_range};
use super::{AnimationTab, PANEL_MARGIN, View};

/// How many frames on each side of the one in the viewer are decoded ahead,
/// so stepping through the timeline shows each frame at once (AT9).
const DECODE_AROUND: usize = 8;

/// The positions decoded while the frame at `index` of `len` is in view: it
/// first, then the others up to `reach` away, nearest first, the next frame
/// before the previous one.
pub(crate) fn around(index: usize, len: usize, reach: usize) -> impl Iterator<Item = usize> {
    (0..=reach)
        .flat_map(move |d| {
            [
                index.checked_add(d),
                (d > 0).then(|| index.checked_sub(d)).flatten(),
            ]
        })
        .flatten()
        .filter(move |i| *i < len)
}

/// The viewer, and each panel beside it, framed on every side but the bottom,
/// where the transport bar sits against it.
pub(super) fn viewer_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::background())
        .inner_margin(egui::Margin {
            left: PANEL_MARGIN,
            right: PANEL_MARGIN,
            top: PANEL_MARGIN,
            bottom: 0,
        })
}

/// A label in the top left corner of the viewer.
pub(crate) fn tag(painter: &egui::Painter, area: Rect, text: &str, fill: Color32) {
    let galley =
        painter.layout_no_wrap(text.to_owned(), FontId::proportional(11.0), theme::ON_IMAGE);
    let rect = Rect::from_min_size(
        area.min + Vec2::splat(8.0),
        galley.size() + Vec2::new(12.0, 6.0),
    );
    painter.rect_filled(rect, 0.0, fill);
    painter.galley(rect.min + Vec2::new(6.0, 3.0), galley, theme::ON_IMAGE);
}

impl AnimationTab {
    pub(super) fn viewer(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        take: TakeId,
        cameras: &mut Cameras,
        playing: Option<usize>,
    ) {
        let area = ui.available_rect_before_wrap();
        ui.allocate_rect(area, Sense::hover());
        ui.painter().rect_filled(area, 0.0, theme::surface());
        self.picture(ui, area, project, take, cameras, playing);
    }

    /// Draws what the viewer shows, in `area` of a monitor of its own
    /// (U15): the picture, with the guides and drawings over it, but not
    /// what a drawing is changed with. Returns whether there is a picture
    /// rather than a message, or `None` without a take to show.
    pub fn full_screen(
        &mut self,
        ui: &mut egui::Ui,
        area: Rect,
        project: &Project,
        cameras: &mut Cameras,
    ) -> Option<bool> {
        let take = project.active()?;
        if super::take_key(project, take) != self.editor.take() {
            // The tab has not been drawn since the take became active.
            return None;
        }
        let playing = self.playback.as_ref().and_then(|p| p.shown);
        let shown = self.shown(playing, super::frame_count(project, take));
        let picture = self.picture(ui, area, project, take, cameras, playing);
        self.paint_drawings(ui, project, take, shown);
        Some(picture)
    }

    /// Draws the frame playing, a captured frame, or live view in `area`.
    /// Returns whether there is a picture rather than a message.
    fn picture(
        &mut self,
        ui: &mut egui::Ui,
        area: Rect,
        project: &Project,
        take: TakeId,
        cameras: &mut Cameras,
        playing: Option<usize>,
    ) -> bool {
        let ctx = ui.ctx().clone();
        let frames = project.take(take).map_or(&[][..], |t| t.frames());

        if let Some(index) = playing
            && let Some(playback) = &self.playback
        {
            let texture = match (playback.frames.get(index), playback.end) {
                (Some(_), _) => self
                    .frames
                    .ready(&playback.shown_key(&self.frames, index))
                    .cloned(),
                (None, End::Black) => {
                    let last = playback
                        .frames
                        .last()
                        .map(|n| FrameKey::play(*n, playback.preview));
                    self.paint_black(ui, area, last, project);
                    return true;
                }
                // The newest live view frame, each time it is drawn (AT4).
                (None, End::Live | End::Nothing) => cameras.live_texture(&ctx).cloned(),
            };
            let Some(texture) = texture else {
                placeholder(
                    ui,
                    area,
                    &t!("anim-missing-frame"),
                    &t!("anim-missing-frame-detail"),
                );
                return false;
            };
            self.paint_frame(ui, area, &texture, project);
            return true;
        }

        if let Some(black) = self.black {
            self.paint_black(ui, area, black.last, project);
            return true;
        }

        if let Some(playback) = &self.playback {
            // The frame shown before the limit changed stays until the
            // frames to play are decoded (AT7).
            let held = playback.held.and_then(|key| self.frames.ready(&key));
            if let Some(texture) = held.cloned() {
                self.paint_frame(ui, area, &texture, project);
                return true;
            }
            // Decoding the first frames before playback starts (AT6).
            let (done, total) = playback.waiting_for(&self.frames, self.looping);
            let rect = Rect::from_center_size(area.center(), Vec2::new(320.0, 60.0));
            ui.painter().rect_filled(rect, 0.0, theme::background());
            ui.put(
                rect.shrink(12.0),
                egui::ProgressBar::new(done as f32 / total.max(1) as f32).text(t!(
                    "anim-preparing",
                    done = done,
                    total = total
                )),
            );
            return false;
        }

        match self.view {
            View::Live => {
                self.decode_start(project, take, frames);
                self.live(ui, area, project, take, frames, cameras)
            }
            View::Frame(index) => {
                let Some(&number) = frames.get(index) else {
                    return false;
                };
                // The frame is shown as playback shows it, from the same
                // decoded frames, so stepping never swaps one preview for
                // another (AT9).
                let preview = self.preview();
                self.decode_around(project, take, frames, index, preview);
                let key = FrameKey::play(number, preview);
                let picture = match self.frames.slot(&key) {
                    Some(Slot::Ready(texture)) => {
                        let texture = texture.clone();
                        self.paint_frame(ui, area, &texture, project);
                        self.viewed = Some(key);
                        true
                    }
                    Some(Slot::Failed(e)) => {
                        placeholder(ui, area, &t!("anim-frame-unreadable", frame = index + 1), e);
                        false
                    }
                    Some(Slot::Loading) | None => {
                        // The frame shown before stays until this one is
                        // decoded, as a late frame does in playback.
                        let before = self.viewed.and_then(|k| self.frames.ready(&k)).cloned();
                        match &before {
                            Some(texture) => self.paint_frame(ui, area, texture, project),
                            None => spinner(ui, area),
                        }
                        before.is_some()
                    }
                };
                if index > 0 && frames[index - 1] == number {
                    tag(
                        ui.painter(),
                        area,
                        &t!("anim-tag-hold"),
                        Color32::from_black_alpha(200),
                    );
                }
                picture
            }
        }
    }

    /// Decodes the frame at `index` and the frames around it, nearest first,
    /// so stepping through the timeline keeps up (AT9). Frames decoded for
    /// earlier positions are freed once the view moves on.
    fn decode_around(
        &mut self,
        project: &Project,
        take: TakeId,
        frames: &[u32],
        index: usize,
        preview: Preview,
    ) {
        let wanted: Vec<u32> = around(index, frames.len(), DECODE_AROUND)
            .map(|i| frames[i])
            .collect();
        self.decode_kept(project, take, frames, &wanted, preview);
    }

    /// Decodes the first frames playback would play from live view, so it
    /// starts at once when asked to (AT6).
    fn decode_start(&mut self, project: &Project, take: TakeId, frames: &[u32]) {
        let (first, end, _) = play_range(
            frames.len(),
            self.capture_point(frames.len()),
            None,
            self.last_frames(),
        );
        let count = frames_to_start(project.frame_rate().fps());
        let wanted: Vec<u32> = frames[first..end].iter().take(count).copied().collect();
        let preview = self.preview();
        self.decode_kept(project, take, frames, &wanted, preview);
    }

    /// Compare the actual keys. A new capture can change the onion skins
    /// without changing where playback starts.
    fn decode_kept(
        &mut self,
        project: &Project,
        take: TakeId,
        frames: &[u32],
        wanted: &[u32],
        preview: Preview,
    ) {
        self.frames.request_all(wanted.iter().map(|number| {
            (
                FrameKey::play(*number, preview),
                project.frame_path(take, *number, preview),
            )
        }));
        let keep: HashSet<FrameKey> = wanted
            .iter()
            .map(|n| FrameKey::play(*n, preview))
            .chain(
                self.onion_skins(frames)
                    .iter()
                    .filter(|_| self.overlay_on && self.overlay == super::Overlay::Onion)
                    .map(|n| FrameKey::play(*n, Preview::Low)),
            )
            .chain(self.viewed)
            .chain(self.landing_key())
            .chain(self.black.and_then(|b| b.last))
            .collect();
        if self.kept != keep {
            self.frames.retain_playback(&keep);
            self.kept = keep;
        }
    }

    /// Draws a frame in `area` with the guides over it.
    fn paint_frame(
        &self,
        ui: &egui::Ui,
        area: Rect,
        texture: &egui::TextureHandle,
        project: &Project,
    ) {
        let (frame, uv) = self.place(area, texture, project);
        ui.painter().image(texture.id(), frame, uv, Color32::WHITE);
        self.paint_guides(ui.painter(), frame, uv, Some(texture.id()), project);
    }

    /// The black frame playback ends on, in the place of the frame `last`
    /// played before it (AT7).
    fn paint_black(&self, ui: &egui::Ui, area: Rect, last: Option<FrameKey>, project: &Project) {
        let (frame, uv) = match last.and_then(|key| self.frames.ready(&key)) {
            Some(texture) => self.place(area, texture, project),
            None => (area, super::full_uv()),
        };
        ui.painter().rect_filled(frame, 0.0, Color32::BLACK);
        self.paint_guides(ui.painter(), frame, uv, None, project);
    }

    /// The guides over an image drawn in `frame`, while they are on (AT20),
    /// with a place kept above them for the drawings, which are drawn over
    /// the part `uv` of the picture `texture` shown there (AT29).
    pub(super) fn paint_guides(
        &self,
        painter: &egui::Painter,
        frame: Rect,
        uv: Rect,
        texture: Option<egui::TextureId>,
        project: &Project,
    ) {
        guides::paint(painter, frame, &self.guides.current(project.guides()));
        let placement = super::drawing::Placement { frame, uv, texture };
        self.drawing.mark_placed(painter, placement);
    }

    /// Where an image goes in `area` and the part of it shown there:
    /// cropped to the aspect ratio guide while the guides are on and its
    /// bars are opaque (AT20).
    pub(super) fn place(
        &self,
        area: Rect,
        texture: &egui::TextureHandle,
        project: &Project,
    ) -> (Rect, Rect) {
        let guides = self.guides.current(project.guides());
        guides::place_guided(&guides, area, texture.aspect_ratio())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_the_viewed_frame_first_then_its_neighbors() {
        let order: Vec<usize> = around(5, 100, DECODE_AROUND).take(5).collect();
        assert_eq!(order, vec![5, 6, 4, 7, 3]);
        assert_eq!(
            around(50, 100, DECODE_AROUND).count(),
            2 * DECODE_AROUND + 1
        );
        // Clipped to the take.
        assert_eq!(
            around(0, 3, DECODE_AROUND).collect::<Vec<_>>(),
            vec![0, 1, 2]
        );
        assert_eq!(
            around(2, 3, DECODE_AROUND).collect::<Vec<_>>(),
            vec![2, 1, 0]
        );
    }

    #[test]
    fn live_view_decodes_the_frames_playback_starts_with() {
        use crate::camera::{Capture, Original};
        use brick_project::FrameRate;
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Film"), "Film", FrameRate::default()).unwrap();
        let scene = project.add_scene("Scene").unwrap();
        let shot = project.add_shot(scene, "Shot").unwrap();
        let take = project.add_take(shot).unwrap();
        let capture = Capture {
            orientation: Default::default(),
            full: Original {
                extension: "cr3".into(),
                data: vec![1; 8],
            },
            high_res: vec![1; 4],
        };
        for at in 0..20 {
            project.add_frame_now(take, at, &capture, None).unwrap();
        }
        let frames = project.take(take).unwrap().frames().to_vec();
        let ctx = egui::Context::default();
        let mut tab = AnimationTab::default();
        tab.frames.receive(&ctx);
        let count = frames_to_start(project.frame_rate().fps());
        let asked = |tab: &AnimationTab, i: usize| {
            tab.frames
                .slot(&FrameKey::play(frames[i], Preview::Low))
                .is_some()
        };

        // From the start of the take.
        tab.decode_start(&project, take, &frames);
        assert!((0..count).all(|i| asked(&tab, i)));
        assert!(!asked(&tab, count));

        // From its last frames, the earlier ones freed (AT7).
        tab.limit = true;
        tab.limit_frames = 6;
        tab.decode_start(&project, take, &frames);
        assert!((14..14 + count).all(|i| asked(&tab, i)));
        assert!(!asked(&tab, 0));
    }
}

#[cfg(test)]
#[test]
fn live_onion_skin_cache_tracks_the_capture_point() {
    let dir = tempfile::tempdir().unwrap();
    let mut project =
        Project::create(&dir.path().join("Film"), "Film", Default::default()).unwrap();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let take = project.add_take(shot).unwrap();
    let mut tab = AnimationTab {
        overlay_on: true,
        overlay: super::Overlay::Onion,
        onion_frames: 2,
        ..Default::default()
    };
    let ctx = egui::Context::default();
    tab.frames.receive(&ctx);
    let frames: Vec<_> = (1..=200).collect();
    let key = |n| FrameKey::play(n, Preview::Low);
    for end in 1..=frames.len() {
        tab.decode_start(&project, take, &frames[..end]);
        tab.frames
            .request(key(end as u32), std::path::PathBuf::new(), 0);
        assert!(tab.kept.len() <= 8);
        if end > 8 {
            assert!(tab.frames.slot(&key(end as u32 - 2)).is_none());
        }
    }
    tab.editor.set_capture_at(Some(50));
    tab.onion_frames = 1;
    tab.decode_start(&project, take, &frames);
    assert!(tab.frames.slot(&key(200)).is_none());
    assert!(tab.kept.contains(&key(50)));
    tab.overlay_on = false;
    tab.decode_start(&project, take, &frames);
    assert!(!tab.kept.contains(&key(50)));
}

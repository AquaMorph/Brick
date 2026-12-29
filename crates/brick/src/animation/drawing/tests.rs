use std::sync::LazyLock;
use std::time::{Duration, Instant};

use eframe::egui::{Event, RawInput, Rect};

use super::*;
use crate::camera::{Capture, Original};
use brick_project::{FrameRate, Kind, Ticks};

/// The viewer's picture in these tests: 640 by 360 points, at the top
/// left, so a point of the picture is as many points across as pixels.
fn placement() -> Placement {
    Placement {
        frame: Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 360.0)),
        uv: Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        texture: None,
    }
}

/// Where the ball is on the frame at timeline position `i`, in pixels.
fn ball(i: usize) -> [f32; 2] {
    [200.0 + 6.5 * i as f32, 180.0 + 2.5 * i as f32]
}

fn gray(value: f32) -> image::Rgb<u8> {
    image::Rgb([value.clamp(0.0, 255.0) as u8; 3])
}

/// The still marked backdrop, with a plain card in its bottom right corner
/// that has nothing to follow. Worked out once, as every picture has it.
static BACKDROP: LazyLock<image::RgbImage> = LazyLock::new(|| {
    image::RgbImage::from_fn(640, 360, |x, y| {
        let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
        gray(if fx > 560.0 && fy > 290.0 {
            128.0
        } else {
            110.0
                + 45.0 * (fx * 0.043).sin() * (fy * 0.061).cos()
                + 30.0 * ((fx + fy) * 0.029).sin()
        })
    })
});

/// A live view image as a JPEG: a marked ball at `at` over the backdrop,
/// clear of its card.
fn picture(at: [f32; 2]) -> Vec<u8> {
    let mut image = BACKDROP.clone();
    let across = |center: f32| (center - 46.0) as u32..(center + 46.0) as u32;
    for y in across(at[1]) {
        for x in across(at[0]) {
            let (dx, dy) = (x as f32 + 0.5 - at[0], y as f32 + 0.5 - at[1]);
            if dx * dx + dy * dy < 45.0 * 45.0 {
                let mark = 60.0 * (dx * 0.31).sin() * (dy * 0.23).cos();
                let value = 140.0 + mark + 40.0 * ((dx - dy) * 0.17).sin();
                image.put_pixel(x, y, gray(value));
            }
        }
    }
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 95)
        .encode_image(&image)
        .unwrap();
    jpeg
}

fn live(at: [f32; 2]) -> Arc<Frame> {
    let image = image::load_from_memory(&picture(at)).unwrap().to_rgba8();
    Arc::new(Frame {
        width: image.width(),
        height: image.height(),
        rgba: image.into_raw(),
    })
}

fn capture_of(picture: Vec<u8>) -> Capture {
    Capture {
        orientation: Default::default(),
        full: Original {
            extension: "cr3".into(),
            data: vec![1; 8],
        },
        high_res: picture,
    }
}

struct Viewer {
    _dir: tempfile::TempDir,
    project: Project,
    take: TakeId,
    tab: AnimationTab,
    ctx: egui::Context,
    time: f64,
    /// The live view frame, while live view is shown.
    live: Option<Arc<Frame>>,
}

impl Viewer {
    /// A take of eight frames of the ball moving, and a line that
    /// follows the ball from the first frame, selected, with the frame
    /// at `shown` in the viewer.
    fn new(shown: usize) -> Viewer {
        let mut viewer = Viewer::with(8, true);
        viewer.tab.view = View::Frame(shown);
        viewer
    }

    /// A take of `frames` frames of the ball moving, and a line,
    /// selected, that follows the ball from the first frame while
    /// `follows`, with live view in the viewer.
    fn with(frames: usize, follows: bool) -> Viewer {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Film"), "Film", FrameRate::default()).unwrap();
        let scene = project.add_scene("Scene").unwrap();
        let shot = project.add_shot(scene, "Shot").unwrap();
        let take = project.add_take(shot).unwrap();
        let mut first = 0;
        for i in 0..frames {
            let shown = picture(ball(i));
            let number = project
                .add_frame_now(take, i, &capture_of(shown.clone()), Some(&shown))
                .unwrap();
            if i == 0 {
                first = number;
            }
        }
        let start = ball(0);
        let follow = follows
            .then(|| Anchor {
                take: take.take,
                frame: first,
                point: [start[0] / 640.0, start[1] / 360.0],
                shift: [0.0, 0.0],
                keys: Vec::new(),
            })
            .into_iter()
            .collect();
        let line = Drawing {
            id: 1,
            kind: Kind::Line,
            color: SWATCHES[0],
            width: 3.0,
            hidden: false,
            points: vec![[0.1, 0.1], [0.3, 0.2]],
            ticks: None,
            follow,
        };
        let drawings = Drawings {
            hidden: false,
            items: vec![line],
        };
        project.set_drawings(shot, drawings).unwrap();
        let mut tab = AnimationTab::default();
        tab.drawing.selected = Some(1);
        tab.view = View::Live;
        Viewer {
            _dir: dir,
            project,
            take,
            tab,
            ctx: egui::Context::default(),
            time: 0.0,
            live: Some(live(ball(frames))),
        }
    }

    /// Draws frames until `done` says to stop.
    fn wait(&mut self, mut done: impl FnMut(&Viewer) -> bool) {
        let started = Instant::now();
        loop {
            self.frame(Vec::new());
            if done(self) {
                return;
            }
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "live {:?} follows {:?} quality {:?}",
                self.in_live_view(),
                self.drawings().get(1).map(|d| d.follow.clone()),
                self.tab.drawing.follow.probed()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Where the point is in live view, in pixels.
    fn in_live_view(&self) -> Option<[f32; 2]> {
        let at = self.tab.drawing.follow.in_live_view(1)?;
        Some([at.point[0] * 640.0, at.point[1] * 360.0])
    }

    /// Draws the viewer's drawings once, with these pointer events.
    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let input = RawInput {
            time: Some(self.time),
            ..crate::ui_test::input(Vec2::new(800.0, 500.0), events)
        };
        let (project, take, tab) = (&self.project, self.take, &mut self.tab);
        let len = project.take(take).unwrap().frames().len();
        let shown = tab.shown(None, len);
        let ctx = self.ctx.clone();
        let live = self
            .live
            .as_ref()
            .filter(|_| matches!(shown, Shown::Live(_)));
        crate::ui_test::run(&ctx, input, |ui| {
            tab.follow_drawings(&ctx, project, take, live);
            tab.drawing.mark_placed(ui.painter(), placement());
            tab.drawing_overlay(ui, project, take, shown, live, true);
        });
        let mut errors = Vec::new();
        self.tab
            .save_drawings(&self.ctx, &mut self.project, self.take, &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
    }

    /// Draws frames until the point is followed through every frame.
    fn settle(&mut self) {
        let started = Instant::now();
        loop {
            self.frame(Vec::new());
            let progress = self.tab.drawing.follow.progress(1);
            if !progress.working && progress.total > 0 && progress.done == progress.total {
                return;
            }
            assert!(started.elapsed() < Duration::from_secs(60), "{progress:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn frames(&self) -> Vec<u32> {
        self.project.take(self.take).unwrap().frames().to_vec()
    }

    /// Where the point is on the frame at timeline position `i`, in
    /// pixels.
    fn on(&self, i: usize) -> Followed {
        let number = self.frames()[i];
        self.tab.drawing.follow.on_frame(1, number).unwrap()
    }

    fn drag(&mut self, from: Pos2, to: Pos2) {
        let button = |pos, pressed| crate::ui_test::button(pos, pressed);
        self.frame(vec![Event::PointerMoved(from)]);
        self.frame(vec![button(from, true)]);
        let mid = from + (to - from) / 2.0;
        self.frame(vec![Event::PointerMoved(mid)]);
        self.frame(vec![Event::PointerMoved(to)]);
        self.frame(vec![Event::PointerMoved(to)]);
        self.frame(vec![button(to, false)]);
        self.frame(Vec::new());
    }

    fn click(&mut self, at: Pos2) {
        let button = |pressed| crate::ui_test::button(at, pressed);
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![button(true)]);
        self.frame(vec![button(false)]);
        self.frame(Vec::new());
    }

    fn drawings(&self) -> Drawings {
        let shot = self.take.shot_id();
        self.project.shot(shot).unwrap().drawings().clone()
    }

    fn anchor(&self) -> Anchor {
        let drawings = self.drawings();
        drawings
            .get(1)
            .unwrap()
            .anchor(self.take.take)
            .unwrap()
            .clone()
    }
}

#[test]
fn a_point_followed_through_the_take_stays_on_the_ball() {
    let mut viewer = Viewer::new(3);
    viewer.settle();
    for i in 0..8 {
        let at = viewer.on(i);
        assert!(!at.lost, "{i}: {at:?}");
        let off = [
            at.point[0] * 640.0 - ball(i)[0],
            at.point[1] * 360.0 - ball(i)[1],
        ];
        assert!(off[0].abs() < 0.3 && off[1].abs() < 0.3, "{i}: {off:?}");
    }
}

#[test]
fn dragging_the_target_places_the_point_by_hand() {
    let mut viewer = Viewer::new(3);
    viewer.settle();
    let target = placement().to_screen(viewer.on(3).point);
    let moved = target + Vec2::new(14.0, -8.0);
    viewer.drag(target + Vec2::new(2.0, 1.0), moved + Vec2::new(2.0, 1.0));
    // Placed on the frame shown, where the target was let go, as one
    // change to undo.
    let anchor = viewer.anchor();
    assert_eq!(anchor.keys.len(), 1, "{anchor:?}");
    assert_eq!(anchor.keys[0].frame, viewer.frames()[3]);
    let placed = placement().to_screen(anchor.keys[0].point);
    assert!(placed.distance(moved) < 0.01, "{placed:?} {moved:?}");
    // Followed from there too, the frame itself kept where it was put.
    viewer.settle();
    let at = viewer.on(3);
    assert!(at.placed);
    assert_eq!(at.point, anchor.keys[0].point);
    // One change to undo, and to redo (AT36, AT38).
    assert_eq!(viewer.tab.editor.undo_steps(), 1);
    let mut errors = Vec::new();
    viewer
        .tab
        .undo(&mut viewer.project, viewer.take, &mut errors);
    assert!(viewer.anchor().keys.is_empty());
    viewer
        .tab
        .redo(&mut viewer.project, viewer.take, &mut errors);
    assert_eq!(viewer.anchor().keys, anchor.keys);
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn a_tick_under_the_pointer_shows_it_can_be_dragged() {
    let mut viewer = Viewer::with(0, false);
    // The selected line, marked with ticks.
    let shot = viewer.take.shot_id();
    let mut drawings = viewer.drawings();
    drawings.items[0].ticks = Some(Ticks::default());
    viewer.project.set_drawings(shot, drawings.clone()).unwrap();
    let (_, ticks) = screen_ticks(placement(), &drawings.items[0], [0.0, 0.0]).unwrap();
    let tick = ticks.iter().find(|t| !t.key).unwrap();
    viewer.frame(vec![Event::PointerMoved(tick.at)]);
    viewer.frame(vec![Event::PointerMoved(tick.at)]);
    // It is shown held, under a hand that can grab it.
    assert_eq!(viewer.tab.drawing.hovered_tick, Some(tick.index));
    // Away from it, nothing is.
    viewer.frame(vec![Event::PointerMoved(Pos2::new(600.0, 40.0))]);
    assert_eq!(viewer.tab.drawing.hovered_tick, None);
}

#[test]
fn clicking_a_dot_of_the_path_shows_its_frame() {
    let mut viewer = Viewer::new(3);
    viewer.settle();
    let dot = placement().to_screen(viewer.on(6).point);
    viewer.click(dot);
    assert_eq!(viewer.tab.view, View::Frame(6));
    // The drawing stays selected.
    assert_eq!(viewer.tab.drawing.selected, Some(1));
}

#[test]
fn picking_says_how_well_a_point_can_be_followed() {
    let mut viewer = Viewer::new(3);
    viewer.settle();
    viewer.tab.drawing.picking = true;
    let hover = |viewer: &mut Viewer, at: Pos2| -> Quality {
        let started = Instant::now();
        loop {
            viewer.frame(vec![Event::PointerMoved(at)]);
            if let Some(quality) = viewer.tab.pick_quality(placement(), at) {
                return quality;
            }
            assert!(started.elapsed() < Duration::from_secs(30));
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let card = Pos2::new(600.0, 325.0);
    assert_eq!(hover(&mut viewer, card), Quality::Plain);
    // A click there is not taken.
    viewer.click(card);
    assert!(viewer.tab.drawing.picking);
    assert_eq!(viewer.anchor().frame, viewer.frames()[0]);
    // On the ball, it is, and the point is followed from the frame shown.
    let on_ball = Pos2::new(ball(3)[0] + 10.0, ball(3)[1] - 5.0);
    assert_eq!(hover(&mut viewer, on_ball), Quality::Good);
    viewer.click(on_ball);
    assert!(!viewer.tab.drawing.picking);
    let anchor = viewer.anchor();
    assert_eq!(anchor.frame, viewer.frames()[3]);
    assert!(placement().to_screen(anchor.point).distance(on_ball) < 0.01);
}

fn near(a: [f32; 2], b: [f32; 2], within: f32) -> bool {
    (a[0] - b[0]).abs() < within && (a[1] - b[1]).abs() < within
}

#[test]
fn a_point_picked_in_live_view_before_any_capture_is_followed() {
    let mut viewer = Viewer::with(0, false);
    let start = ball(0);
    viewer.tab.drawing.picking = true;
    let on_ball = Pos2::new(start[0], start[1]);
    viewer.frame(vec![Event::PointerMoved(on_ball)]);
    viewer.wait(|v| v.tab.pick_quality(placement(), on_ball) == Some(Quality::Good));
    viewer.click(on_ball);
    // Picked on the frame the next capture takes, without moving the
    // drawing.
    let next = viewer.project.take(viewer.take).unwrap().next_frame();
    let anchor = viewer.anchor();
    assert_eq!(anchor.frame, next);
    assert_eq!(anchor.shift, [0.0, 0.0]);
    assert!(placement().to_screen(anchor.point).distance(on_ball) < 0.01);
    // Live view follows the ball as it is moved, before any capture.
    let moved = [start[0] + 21.0, start[1] + 9.0];
    viewer.live = Some(live(moved));
    viewer.wait(|v| v.in_live_view().is_some_and(|at| near(at, moved, 0.5)));
    // Captured there: the point is found on the frame captured, and the
    // drawing moved with it.
    let (project, take) = (&mut viewer.project, viewer.take);
    let captured = picture(moved);
    let number = project
        .add_frame_now(take, 0, &capture_of(captured.clone()), Some(&captured))
        .unwrap();
    assert_eq!(number, next);
    viewer.wait(|v| v.anchor().shift != [0.0, 0.0]);
    let anchor = viewer.anchor();
    let point = [anchor.point[0] * 640.0, anchor.point[1] * 360.0];
    assert!(near(point, moved, 0.5), "{point:?}");
    let shift = [anchor.shift[0] * 640.0, anchor.shift[1] * 360.0];
    assert!(near(shift, [21.0, 9.0], 0.5), "{shift:?}");
    viewer.wait(|v| v.tab.drawing.follow.on_frame(1, number).is_some());
}

#[test]
fn dragging_the_target_in_live_view_places_the_point() {
    let mut viewer = Viewer::with(8, true);
    viewer.wait(|v| v.in_live_view().is_some_and(|at| near(at, ball(8), 0.5)));
    let target = placement().to_screen(viewer.tab.drawing.follow.in_live_view(1).unwrap().point);
    let moved = target + Vec2::new(12.0, -6.0);
    viewer.drag(target, moved);
    // Found on the frame before the capture point, and placed there by
    // hand.
    viewer.wait(|v| !v.anchor().keys.is_empty());
    let anchor = viewer.anchor();
    assert_eq!(anchor.keys[0].frame, viewer.frames()[7]);
    let placed = [
        anchor.keys[0].point[0] * 640.0,
        anchor.keys[0].point[1] * 360.0,
    ];
    let expected = [ball(7)[0] + 12.0, ball(7)[1] - 6.0];
    assert!(near(placed, expected, 0.5), "{placed:?} {expected:?}");
    // Live view shows it where it was let go.
    let shown = viewer.in_live_view().unwrap();
    assert!(near(shown, [moved.x, moved.y], 0.5), "{shown:?}");
}

#[test]
fn a_point_placed_in_live_view_that_is_not_found_waits_for_the_next_capture() {
    let mut viewer = Viewer::with(4, true);
    viewer.wait(|v| v.in_live_view().is_some());
    // The ball is gone from where it was, and the point set on a plain
    // card where nothing on the frame before looks like it.
    viewer.tab.drawing.picking = true;
    let card = Pos2::new(600.0, 325.0);
    let picture = viewer.live.clone().unwrap();
    let (project, take, frames) = (&viewer.project, viewer.take, viewer.frames());
    viewer.tab.set_in_live_view(
        &viewer.ctx.clone(),
        project,
        take,
        &frames,
        1,
        placement().to_picture(card),
        &picture,
        Setting::Place,
    );
    viewer.wait(|v| !v.tab.drawing.follow.is_locating());
    let anchor = viewer.anchor();
    let next = viewer.project.take(viewer.take).unwrap().next_frame();
    assert_eq!(anchor.keys.len(), 1, "{anchor:?}");
    assert_eq!(anchor.keys[0].frame, next);
}

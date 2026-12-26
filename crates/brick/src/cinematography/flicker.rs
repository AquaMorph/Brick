//! A temporary sequence of actual still captures, separate from the take and tests.
//! Only one capture or decode is outstanding. Keep small previews for playback.
use super::*;
use brick_image::flicker::{Sample, Stats, TILE};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const EDGE: u32 = 512;
const COUNT_WIDTH: f32 = 84.0;
const RUN_WIDTH: f32 = 86.0;

#[derive(Default)]
pub(super) struct Flicker {
    count: usize,
    running: bool,
    waiting: bool,
    decoding: Option<mpsc::Receiver<Option<Picture>>>,
    frames: Vec<egui::TextureHandle>,
    stats: Stats,
    heat: Option<Variation>,
    playing: Option<Instant>,
    failed: bool,
    reveal: bool,
}

/// A picture of the run, shrunk, and what was measured of it.
struct Picture {
    image: egui::ColorImage,
    sample: Sample,
}

fn read(jpeg: &[u8]) -> Option<Picture> {
    let image = crate::images::decode(jpeg, EDGE).ok()?;
    let [width, height] = image.resolution();
    let sample = Sample::of(brick_image::Picture {
        width,
        height,
        pixels: image.as_raw(),
    });
    Some(Picture { image, sample })
}

fn heatmap(stats: &Stats) -> egui::ColorImage {
    let [across, down] = stats.tiles();
    let pixels = (0..across * down)
        .map(|tile| heat_color(stats.variation(tile)))
        .collect();
    egui::ColorImage::new([across, down], pixels)
}

fn readouts(stats: &Stats, ui: &mut egui::Ui) {
    let [red, green, blue] = scopes::CHANNELS;
    let labels = [
        (t!("cine-flicker-luma"), theme::text()),
        (t!("lighting-channel-red"), red),
        (t!("lighting-channel-green"), green),
        (t!("lighting-channel-blue"), blue),
    ];
    ui.columns(5, |columns| {
        columns[0].vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(dim(t!("cine-flicker-range")).size(11.0));
            ui.label(dim("0–255").size(13.0));
        });
        for (c, (ui, (label, color))) in columns[1..].iter_mut().zip(labels).enumerate() {
            let (lo, hi) = stats.bounds(c);
            let response = ui
                .vertical_centered(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(dim(label).size(11.0));
                    ui.label(RichText::new(format!("{:.2}", hi - lo)).size(16.0));
                })
                .response;
            let r = response.rect;
            let painter = ui.painter();
            painter.hline(
                r.center().x - 9.0..=r.center().x + 9.0,
                r.bottom() + 3.0,
                Stroke::new(2.0, color),
            );
            painter.vline(
                r.left() - ui.spacing().item_spacing.x / 2.0,
                r.y_range(),
                Stroke::new(1.0, theme::border()),
            );
            response.on_hover_text(t!("cine-flicker-range-hint"));
        }
    });
    ui.add_space(8.0);
}

fn graph(stats: &Stats, ui: &mut egui::Ui, playing: Option<usize>) {
    ui.horizontal(|ui| {
        ui.label(dim(t!("cine-flicker-mean")).size(11.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(dim(t!("cine-flicker-samples", count = stats.levels.len())).size(11.0));
        });
    });
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 100.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, theme::surface());
    let plot = Rect::from_min_max(
        rect.min + Vec2::new(38.0, 12.0),
        rect.max - Vec2::new(13.0, 23.0),
    );
    let (lo, hi) = stats.bounds(0);
    // Always show at least two luma levels so sub-level changes don't
    // take up the full height, even for a two-picture test.
    let bottom = (lo - 0.1).floor().clamp(0.0, 253.0);
    let top = (hi + 0.1).ceil().clamp(bottom + 2.0, 255.0);
    let grid = Stroke::new(1.0, theme::border().gamma_multiply(0.8));
    let label = |at, align, text: String| {
        painter.text(
            at,
            align,
            text,
            FontId::proportional(11.0),
            theme::text_dim(),
        );
    };
    for t in [0.0, 0.5, 1.0] {
        let y = egui::lerp(plot.top()..=plot.bottom(), t);
        painter.hline(plot.x_range(), y, grid);
        label(
            Pos2::new(plot.left() - 6.0, y),
            Align2::RIGHT_CENTER,
            egui::lerp(top..=bottom, t).to_string(),
        );
    }
    let last = stats.levels.len() - 1;
    let point = |i: usize| {
        plot.lerp_inside(Vec2::new(
            i as f32 / last as f32,
            (top - stats.levels[i][0]) / (top - bottom),
        ))
    };
    let spacing = plot.width() / last as f32;
    let step = [1, 2, 5, 10]
        .into_iter()
        .find(|n| spacing * *n as f32 >= 21.0)
        .unwrap_or(10);
    for i in (0..=last).step_by(step) {
        let x = point(i).x;
        painter.vline(x, plot.y_range(), grid);
        label(
            Pos2::new(x, plot.bottom() + 5.0),
            Align2::CENTER_TOP,
            (i + 1).to_string(),
        );
    }
    let hover = response.hover_pos().map(|pos| {
        let i = (egui::remap_clamp(pos.x, plot.x_range(), 0.0..=last as f32)).round() as usize;
        response.on_hover_text(t!(
            "cine-flicker-point",
            number = i + 1,
            luma = format!("{:.2}", stats.levels[i][0])
        ));
        i
    });
    let current = hover.or(playing);
    if let Some(i) = current {
        painter.vline(
            point(i).x,
            plot.y_range(),
            Stroke::new(1.5, theme::brick_hover()),
        );
    }
    painter.add(egui::Shape::line(
        (0..=last).map(point).collect(),
        Stroke::new(1.5, theme::text()),
    ));
    for i in 0..=last {
        if current == Some(i) {
            painter.circle(
                point(i),
                4.0,
                theme::brick_hover(),
                Stroke::new(1.0, theme::text()),
            );
        } else if spacing >= 9.0 {
            painter.circle(
                point(i),
                2.5,
                theme::text(),
                Stroke::new(1.0, theme::surface()),
            );
        }
    }
}

// More resolution at the low end, where the changes are harder to see in playback.
const HEAT: [(u8, Color32); 7] = [
    (0, Color32::TRANSPARENT),
    (1, Color32::from_rgba_premultiplied(99, 17, 18, 120)),
    (2, Color32::from_rgba_premultiplied(180, 34, 17, 190)),
    (4, Color32::from_rgba_premultiplied(204, 62, 17, 207)),
    (8, Color32::from_rgba_premultiplied(211, 122, 19, 211)),
    (16, Color32::from_rgba_premultiplied(216, 180, 50, 216)),
    (32, Color32::from_rgba_premultiplied(220, 220, 182, 220)),
];

fn heat_color(range: f32) -> Color32 {
    for &[(lo, a), (hi, b)] in HEAT.array_windows() {
        if range <= f32::from(hi) {
            return a.lerp_to_gamma(b, (range - f32::from(lo)) / f32::from(hi - lo));
        }
    }
    let [.., (_, hottest)] = HEAT;
    hottest
}

fn legend(ui: &mut egui::Ui) {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
    let painter = ui.painter();
    let mut mesh = egui::Mesh::default();
    for (i, (value, color)) in HEAT.into_iter().enumerate() {
        let t = i as f32 / (HEAT.len() - 1) as f32;
        let x = egui::lerp(rect.x_range(), t);
        let color = Color32::from_gray(44).blend(color);
        let n = mesh.vertices.len() as u32;
        mesh.colored_vertex(Pos2::new(x, rect.top()), color);
        mesh.colored_vertex(Pos2::new(x, rect.top() + 6.0), color);
        if i > 0 {
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n - 1, n, n + 1);
        }
        let (align, text) = if i == 0 {
            (Align2::LEFT_TOP, value.to_string())
        } else if i == HEAT.len() - 1 {
            (Align2::RIGHT_TOP, format!("{value}+"))
        } else {
            (Align2::CENTER_TOP, value.to_string())
        };
        painter.text(
            Pos2::new(x, rect.top() + 9.0),
            align,
            text,
            FontId::proportional(11.0),
            theme::text_dim(),
        );
    }
    painter.add(egui::Shape::mesh(mesh));
    response.on_hover_text(t!("cine-flicker-map-hint"));
}

struct Variation {
    reference: egui::TextureHandle,
    overlay: egui::TextureHandle,
}

impl Flicker {
    pub fn running(&self) -> bool {
        self.running
    }

    pub fn stop(&mut self) {
        if self.running {
            *self = Self {
                count: self.count,
                ..Default::default()
            };
        }
        self.playing = None;
    }

    pub fn frame(&mut self, ctx: &egui::Context, jpeg: Vec<u8>) {
        if !self.running || !self.waiting {
            return;
        }
        self.waiting = false;
        let (tx, rx) = mpsc::channel();
        self.decoding = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(read(&jpeg));
            ctx.request_repaint();
        });
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.decoding else { return };
        let result = match rx.try_recv() {
            Ok(picture) => picture,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => None,
        };
        self.decoding = None;
        let Some(picture) = result.filter(|p| self.stats.add(&p.sample)) else {
            self.stop();
            self.failed = true;
            self.reveal = true;
            return;
        };
        if self.frames.len() + 1 == self.count {
            self.running = false;
            self.reveal = true;
            let mut reference = picture.image.clone();
            for p in reference.pixels_mut() {
                *p = Color32::from_gray((p.intensity() * 104.0) as u8);
            }
            self.heat = Some(Variation {
                reference: ctx.load_texture("reference", reference, egui::TextureOptions::LINEAR),
                overlay: ctx.load_texture(
                    "variation",
                    heatmap(&self.stats),
                    egui::TextureOptions::LINEAR,
                ),
            });
        }
        self.frames
            .push(ctx.load_texture("flicker", picture.image, egui::TextureOptions::LINEAR));
    }

    pub fn menu(&mut self, arrow: &egui::Response, button: Rect) {
        egui::Popup::menu(arrow)
            .anchor(button)
            .align(egui::RectAlign::BOTTOM_END)
            .align_alternatives(&[egui::RectAlign::TOP_END])
            .width(button.width())
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(button.width() - egui::Frame::menu(ui.style()).total_margin().sum().x);
                self.options(ui, arrow.enabled());
            });
    }

    fn options(&mut self, ui: &mut egui::Ui, ready: bool) {
        if self.count == 0 {
            self.count = 10;
        }
        ui.horizontal(|ui| {
            ui.add_sized(
                Vec2::new(0.0, BUTTON_HEIGHT),
                egui::Label::new(t!("cine-flicker-title")).extend(),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let run = ToolButton::icon_text(Icon::Capture, t!("cine-flicker"))
                    .primary()
                    .min_width(RUN_WIDTH);
                let start = ui
                    .add_enabled(ready, run)
                    .on_hover_text(t!("cine-flicker-hint"))
                    .on_disabled_hover_text(t!("cine-flicker-disabled"))
                    .clicked();
                let inactive = &mut ui.visuals_mut().widgets.inactive;
                inactive.weak_bg_fill = theme::background();
                inactive.bg_stroke = Stroke::new(1.0, theme::border());
                ui.add_sized(
                    Vec2::new(COUNT_WIDTH, BUTTON_HEIGHT),
                    egui::DragValue::new(&mut self.count)
                        .range(2..=50)
                        .suffix(format!(" {}", t!("cine-pictures"))),
                )
                .on_hover_text(t!("cine-flicker-count"));
                if start {
                    *self = Self {
                        count: self.count,
                        running: true,
                        ..Default::default()
                    };
                    ui.close();
                }
            });
        });
    }

    pub fn progress(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.add_sized(
                Vec2::new(0.0, BUTTON_HEIGHT),
                egui::Label::new(t!("cine-flicker-title")).extend(),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(ToolButton::icon_text(Icon::Stop, t!("cancel")).min_width(RUN_WIDTH))
                    .clicked()
                {
                    self.stop();
                    return;
                }
                let done = self.frames.len();
                let progress = t!("cine-flicker-progress", done = done, total = self.count);
                let rect = ui
                    .add_sized(
                        Vec2::new(COUNT_WIDTH, ROW_HEIGHT),
                        egui::Label::new(progress),
                    )
                    .rect;
                let track = Rect::from_min_max(
                    rect.left_bottom() - Vec2::new(0.0, 2.0),
                    rect.right_bottom(),
                );
                ui.painter().rect_filled(track, 0.0, theme::border());
                ui.painter().rect_filled(
                    track
                        .split_left_right_at_fraction(done as f32 / self.count as f32)
                        .0,
                    0.0,
                    theme::brick_hover(),
                );
            });
        });
    }

    pub fn advance(&mut self, ready: bool, actions: &mut Vec<Action>) {
        if self.running && ready && !self.waiting && self.decoding.is_none() {
            self.waiting = true;
            actions.push(Action::Flicker);
        }
    }

    pub fn results(&mut self, ui: &mut egui::Ui, fps: u32) {
        if self.heat.is_none() && !self.failed {
            return;
        }
        ui.add_space(16.0);
        let header = ui.horizontal(|ui| {
            ui.add_sized(
                Vec2::new(0.0, BUTTON_HEIGHT),
                egui::Label::new(section_title(&t!("cine-flicker-title"))).extend(),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add(ToolButton::icon(Icon::Cross, t!("cine-flicker-clear")))
                    .on_hover_text(t!("cine-flicker-clear"))
                    .clicked()
            })
            .inner
        });
        if header.inner {
            *self = Self {
                count: self.count,
                ..Default::default()
            };
            return;
        }
        if std::mem::take(&mut self.reveal) {
            header.response.scroll_to_me(None);
        }
        if self.failed {
            ui.label(t!("cine-flicker-failed"));
        }
        let Some(heat) = &self.heat else { return };
        ui.add_space(8.0);
        readouts(&self.stats, ui);
        let playing = self.playing.map(|start| {
            let frame = start.elapsed().as_secs_f64() * f64::from(fps);
            ui.ctx().request_repaint_after(Duration::from_secs_f64(
                (1.0 - frame.fract()) / f64::from(fps),
            ));
            frame as usize % self.frames.len()
        });
        graph(&self.stats, ui, playing);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let map = ToolButton::icon_text(Icon::Tiles, t!("cine-flicker-heat"))
                .toggle(playing.is_none());
            if ui
                .add(map)
                .on_hover_text(t!("cine-flicker-map-hint"))
                .clicked()
            {
                self.playing = None;
            }
            let play = match playing {
                Some(_) => ToolButton::icon_text(Icon::Stop, t!("cine-flicker-stop")),
                None => ToolButton::icon_text(Icon::Play, t!("cine-flicker-play", fps = fps)),
            };
            if ui.add(play.toggle(playing.is_some())).clicked() {
                self.playing = playing.is_none().then(Instant::now);
            }
        });
        ui.add_space(4.0);
        // Keep the preview and its key together, including for portrait shots.
        let width = ui.available_width();
        let aspect = heat.reference.aspect_ratio();
        let height = (width / aspect).min((ui.clip_rect().height() - 350.0).max(160.0));
        let (area, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        let rect = fit(area, aspect);
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        let painter = ui.painter();
        painter.rect_filled(area, 0.0, theme::surface());
        if let Some(i) = playing {
            painter.image(self.frames[i].id(), rect, uv, Color32::WHITE);
            ui.allocate_ui_with_layout(
                Vec2::new(width, 24.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.label(
                        dim(t!(
                            "cine-flicker-progress",
                            done = i + 1,
                            total = self.frames.len()
                        ))
                        .size(11.0),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(dim(t!("fps", fps = fps)).size(11.0));
                    });
                },
            );
        } else {
            painter.image(heat.reference.id(), rect, uv, Color32::WHITE);
            // Partial tiles at the right and bottom cover only the remaining pixels.
            let tiles = heat.reference.resolution_vec2() / TILE as f32;
            let crop = Rect::from_min_size(Pos2::ZERO, tiles / heat.overlay.resolution_vec2());
            painter.image(heat.overlay.id(), rect, crop, Color32::WHITE);
            if let Some(pos) = response.hover_pos().filter(|p| rect.contains(*p)) {
                let tile = (pos - rect.min) / rect.size() * tiles;
                let [w, h] = heat.overlay.resolution();
                let i = (tile.y as usize).min(h - 1) * w + (tile.x as usize).min(w - 1);
                response
                    .on_hover_cursor(egui::CursorIcon::Crosshair)
                    .on_hover_text(t!(
                        "cine-flicker-local",
                        value = format!("{:.2}", self.stats.variation(i))
                    ));
            }
            legend(ui);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jpeg(value: u8) -> Vec<u8> {
        let mut bytes = Vec::new();
        let img = image::RgbImage::from_pixel(17, 9, image::Rgb([value; 3]));
        image::codecs::jpeg::JpegEncoder::new(&mut bytes)
            .encode_image(&img)
            .unwrap();
        bytes
    }

    #[test]
    fn the_heatmap_shows_only_what_changed() {
        let mut stats = Stats::default();
        assert!(stats.add(&read(&jpeg(80)).unwrap().sample));
        let map = heatmap(&stats);
        assert_eq!(map.resolution(), [3, 2]);
        assert!(map.pixels().iter().all(|&v| v == Color32::TRANSPARENT));
        assert!(stats.add(&read(&jpeg(90)).unwrap().sample));
        let map = heatmap(&stats);
        assert!(map.pixels().iter().all(|&v| v != Color32::TRANSPARENT));
    }

    #[test]
    fn picture_count_defaults_to_ten_and_allows_two_to_fifty() {
        let ctx = egui::Context::default();
        for (count, expected) in [(0, 10), (1, 2), (51, 50)] {
            let mut f = Flicker {
                count,
                ..Default::default()
            };
            ctx.run_ui(Default::default(), |ui| f.options(ui, true))
                .textures_delta
                .clear();
            assert_eq!(f.count, expected);
        }
    }

    #[test]
    fn one_request_per_picture_and_late_answers_are_ignored() {
        let mut f = Flicker {
            running: true,
            count: 2,
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let mut requests = 0;
        let start = Instant::now();
        while f.running {
            assert!(start.elapsed() < Duration::from_secs(10));
            f.poll(&ctx);
            let mut actions = Vec::new();
            f.advance(true, &mut actions);
            if !actions.is_empty() {
                assert!(matches!(actions.as_slice(), [Action::Flicker]));
                requests += 1;
                assert_eq!(requests, f.frames.len() + 1);
                f.frame(&ctx, jpeg(if requests % 2 == 0 { 80 } else { 90 }));
            }
            std::thread::yield_now();
        }
        assert_eq!(requests, 2);
        assert_eq!(f.frames.len(), 2);
        assert!(f.heat.is_some());
        let (low, high) = f.stats.bounds(0);
        assert!((high - low - 10.0).abs() < 0.1);
        f.running = true;
        f.waiting = true;
        f.stop();
        f.frame(&ctx, jpeg(80));
        assert!(f.decoding.is_none());
        assert!(f.frames.is_empty());
    }
}

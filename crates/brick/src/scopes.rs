//! The scopes of the Cinematography tab: a histogram of how bright the
//! picture's pixels are, a waveform of how bright each part of the picture is
//! from left to right, and the waveform of each channel side by side as an
//! RGB parade (CT12, CT13). They are worked out on background threads from a
//! sample of the picture, so live view never waits for them (CT2).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use serde::{Deserialize, Serialize};

use crate::camera::Frame;
use crate::controls::{Icon, ToolButton, segmented};
use crate::direct::{dim, section_title};
use crate::guides::Guides;
use crate::images;
use crate::theme;

/// The most pixels sampled for one scope. Larger pictures are sampled
/// evenly, which keeps the shape while keeping the work fast.
const MAX_SAMPLES: usize = 1 << 16;
/// Longest side a test shot is decoded at to measure it.
const TEST_SIDE: u32 = 1024;
/// The heights the graph can be dragged to (CT21).
pub const SCOPE_HEIGHTS: std::ops::RangeInclusive<u16> = 80..=480;
/// The graph's height until it is dragged, and after a double click on its
/// edge (CT21).
pub const DEFAULT_SCOPE_HEIGHT: u16 = 140;
/// The height of the strip under the graph that is dragged to resize it.
const EDGE_HEIGHT: f32 = 10.0;
/// The width of the scale at the left of the waveform and parade.
const SCALE_WIDTH: f32 = 26.0;
/// The height of the black to white ramp along the histogram's foot.
const RAMP_HEIGHT: f32 = 4.0;
/// The share of the picture clipped before the readout is highlighted.
const CLIPPED_WARNING: f32 = 0.001;
/// Columns across the luma waveform.
const WAVEFORM_COLUMNS: usize = 256;
/// Columns across each channel of the parade.
const PARADE_COLUMNS: usize = 128;
/// Brightness levels down a waveform.
const LEVELS: usize = 128;
/// How bright a waveform's trace is: a column's samples all at one level
/// show at full strength, and spread over this many levels still do.
const TRACE_GAIN: f32 = 16.0;
/// The gap between the channels of the parade, in points.
const PARADE_GAP: f32 = 6.0;
/// The shortest time between measurements of live view, so the scopes keep
/// up with the camera without measuring every frame (CT12).
const LIVE_INTERVAL: Duration = Duration::from_millis(100);
/// The channels, the same in every theme so they read as red, green, and
/// blue on dark and light backgrounds alike.
pub(crate) const CHANNELS: [Color32; 3] = [
    Color32::from_rgb(225, 70, 70),
    Color32::from_rgb(70, 190, 90),
    Color32::from_rgb(80, 135, 240),
];

/// The scope shown. It is saved with the application settings (P11).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    #[default]
    Histogram,
    Waveform,
    Parade,
}

impl Scope {
    const ALL: [Scope; 3] = [Scope::Histogram, Scope::Waveform, Scope::Parade];

    fn label(self) -> String {
        match self {
            Scope::Histogram => t!("cine-scope-histogram"),
            Scope::Waveform => t!("cine-scope-waveform"),
            Scope::Parade => t!("cine-scope-parade"),
        }
    }

    fn hint(self) -> String {
        match self {
            Scope::Histogram => t!("cine-scope-histogram-hint"),
            Scope::Waveform => t!("cine-scope-waveform-hint"),
            Scope::Parade => t!("cine-scope-parade-hint"),
        }
    }
}

/// How many sampled pixels have each brightness, from 0 to 255.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Counts {
    /// Brightness as the eye sees it (Rec. 709 luma).
    pub luma: [u32; 256],
    pub channels: [[u32; 256]; 3],
    pub samples: u32,
    /// Pixels with every channel at 0: shadows with no detail left.
    pub crushed: u32,
    /// Pixels with any channel at 255: highlights that have lost detail in
    /// at least one color.
    pub blown: u32,
}

impl Counts {
    /// The share of the picture with crushed shadows, from 0 to 1.
    pub fn crushed_share(&self) -> f32 {
        share(self.crushed, self.samples)
    }

    /// The share of the picture with blown highlights, from 0 to 1.
    pub fn blown_share(&self) -> f32 {
        share(self.blown, self.samples)
    }
}

fn share(count: u32, samples: u32) -> f32 {
    if samples == 0 {
        0.0
    } else {
        count as f32 / samples as f32
    }
}

/// The pixels sampled from the part of a picture inside a crop: every
/// `step`th pixel across and down, so at most MAX_SAMPLES.
struct Sampling {
    left: usize,
    right: usize,
    top: usize,
    bottom: usize,
    step: usize,
}

impl Sampling {
    /// The sampling of the part of a `width` by `height` RGBA picture inside
    /// `crop`, given from 0 to 1 across and down it, or `None` when the
    /// picture is empty or too short for its size.
    fn new(rgba: &[u8], width: usize, height: usize, crop: Rect) -> Option<Self> {
        if width == 0 || height == 0 || rgba.len() < width * height * 4 {
            return None;
        }
        let span = |from: f32, to: f32, size: usize| {
            let start = ((from.clamp(0.0, 1.0) * size as f32) as usize).min(size - 1);
            let end = ((to.clamp(0.0, 1.0) * size as f32).ceil() as usize).clamp(start + 1, size);
            (start, end)
        };
        let (left, right) = span(crop.left(), crop.right(), width);
        let (top, bottom) = span(crop.top(), crop.bottom(), height);
        let area = (right - left) * (bottom - top);
        let step = (area as f64 / MAX_SAMPLES as f64).sqrt().ceil().max(1.0) as usize;
        Some(Self {
            left,
            right,
            top,
            bottom,
            step,
        })
    }

    /// Calls `f` with each sampled pixel's place across the crop, from 0 to
    /// 1, and its red, green, and blue.
    fn each(&self, rgba: &[u8], width: usize, mut f: impl FnMut(f32, [u8; 3])) {
        let span = (self.right - self.left) as f32;
        for y in (self.top..self.bottom).step_by(self.step) {
            let row = &rgba[y * width * 4..(y + 1) * width * 4];
            for x in (self.left..self.right).step_by(self.step) {
                let across = (x - self.left) as f32 / span;
                f(across, [row[x * 4], row[x * 4 + 1], row[x * 4 + 2]]);
            }
        }
    }
}

/// Counts the part of an 8 bit RGBA picture inside `crop`, given from 0 to 1
/// across and down it.
pub fn count(rgba: &[u8], width: usize, height: usize, crop: Rect) -> Counts {
    let mut counts = Counts {
        luma: [0; 256],
        channels: [[0; 256]; 3],
        samples: 0,
        crushed: 0,
        blown: 0,
    };
    let Some(sampling) = Sampling::new(rgba, width, height, crop) else {
        return counts;
    };
    sampling.each(rgba, width, |_, [r, g, b]| {
        counts.channels[0][r as usize] += 1;
        counts.channels[1][g as usize] += 1;
        counts.channels[2][b as usize] += 1;
        counts.luma[luma(r, g, b) as usize] += 1;
        counts.samples += 1;
        if r == 0 && g == 0 && b == 0 {
            counts.crushed += 1;
        }
        if r == 255 || g == 255 || b == 255 {
            counts.blown += 1;
        }
    });
    counts
}

/// How many sampled pixels of each column of the picture are at each level
/// of brightness, for each plane: luma for the waveform, or red, green, and
/// blue for the parade.
#[derive(Debug)]
pub struct Trace {
    pub columns: usize,
    /// For each plane, `columns` by LEVELS counts, a column at a time from
    /// the left, darkest level first.
    pub planes: Vec<Vec<u32>>,
    /// How many samples fell in each column.
    pub per_column: Vec<u32>,
}

impl Trace {
    fn at(&self, plane: usize, column: usize, level: usize) -> u32 {
        self.planes[plane][column * LEVELS + level]
    }
}

/// Traces the waveform of the part of an 8 bit RGBA picture inside `crop`:
/// luma alone, or each channel for the parade.
pub fn trace(rgba: &[u8], width: usize, height: usize, crop: Rect, parade: bool) -> Trace {
    let (columns, planes) = if parade {
        (PARADE_COLUMNS, 3)
    } else {
        (WAVEFORM_COLUMNS, 1)
    };
    let mut trace = Trace {
        columns,
        planes: vec![vec![0; columns * LEVELS]; planes],
        per_column: vec![0; columns],
    };
    let Some(sampling) = Sampling::new(rgba, width, height, crop) else {
        return trace;
    };
    let level = |value: u8| value as usize * LEVELS / 256;
    sampling.each(rgba, width, |across, [r, g, b]| {
        let column = ((across * columns as f32) as usize).min(columns - 1);
        trace.per_column[column] += 1;
        let base = column * LEVELS;
        if parade {
            for (plane, value) in [r, g, b].into_iter().enumerate() {
                trace.planes[plane][base + level(value)] += 1;
            }
        } else {
            trace.planes[0][base + level(luma(r, g, b))] += 1;
        }
    });
    trace
}

/// Draws a trace as an image `columns` wide for each plane, side by side,
/// and LEVELS high, brightest at the top. Each pixel is the color given for
/// its plane, as strong as the share of its column's samples at its level.
fn trace_image(trace: &Trace, colors: &[Color32]) -> egui::ColorImage {
    let planes = trace.planes.len();
    let width = trace.columns * planes;
    let mut pixels = vec![Color32::TRANSPARENT; width * LEVELS];
    for (plane, color) in colors.iter().enumerate().take(planes) {
        for column in 0..trace.columns {
            let total = trace.per_column[column];
            if total == 0 {
                continue;
            }
            for level in 0..LEVELS {
                let count = trace.at(plane, column, level);
                if count == 0 {
                    continue;
                }
                let strength = strength(count, total);
                let row = LEVELS - 1 - level;
                pixels[row * width + plane * trace.columns + column] =
                    Color32::from_rgba_unmultiplied(
                        color.r(),
                        color.g(),
                        color.b(),
                        (strength * 255.0).round() as u8,
                    );
            }
        }
    }
    egui::ColorImage::new([width, LEVELS], pixels)
}

/// How strongly `count` of a column's `total` samples show, from 0 to 1. The
/// square root keeps faint parts of the picture visible next to large flat
/// areas.
fn strength(count: u32, total: u32) -> f32 {
    (count as f32 / total as f32 * TRACE_GAIN).sqrt().min(1.0)
}

/// Rec. 709 luma in whole numbers. The weights add up to 256, so white is
/// 255.
fn luma(r: u8, g: u8, b: u8) -> u8 {
    ((54 * u32::from(r) + 183 * u32::from(g) + 19 * u32::from(b)) >> 8) as u8
}

/// The part of a picture `aspect` wide for its height that the guides crop
/// it to (CT4), from 0 to 1 across and down it.
fn framed(guides: &Guides, aspect: f32) -> Rect {
    let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(aspect, 1.0));
    crate::guides::place_guided(guides, area, aspect).1
}

/// What the scopes measure.
#[derive(Clone, PartialEq, Debug)]
pub enum Source {
    Live,
    /// A test shot by its number and the path of its image.
    Test(u32, PathBuf),
}

/// What a background thread worked out for one picture.
struct Measured {
    counts: Counts,
    /// The waveform or parade, drawn, for those scopes.
    trace: Option<egui::ColorImage>,
}

/// A finished measurement, what it measured, and for which scope.
struct Done(Source, Scope, Result<Box<Measured>, String>);

pub struct Scopes {
    /// The newest result, what it measured, and for which scope.
    shown: Option<(Source, Scope, Result<Box<Counts>, String>)>,
    /// The newest waveform or parade.
    texture: Option<egui::TextureHandle>,
    /// What was last sent to be measured, so the same picture is not
    /// measured twice.
    sent: Option<(Sent, Guides, Scope)>,
    /// When the last measurement was sent.
    sent_at: Option<Instant>,
    /// The graph's height while its edge is dragged, saved when let go.
    height_drag: Option<u16>,
    /// Whether a measurement is running. Only one runs at a time and live
    /// view frames that arrive meanwhile are skipped.
    busy: bool,
    sender: Sender<Done>,
    receiver: Receiver<Done>,
}

/// A picture sent to be measured.
enum Sent {
    Live(Arc<Frame>),
    Test(PathBuf),
}

impl Sent {
    fn is(&self, source: &Source, live: Option<&Arc<Frame>>) -> bool {
        match (self, source) {
            (Sent::Live(frame), Source::Live) => live.is_some_and(|l| Arc::ptr_eq(frame, l)),
            (Sent::Test(path), Source::Test(_, wanted)) => path == wanted,
            _ => false,
        }
    }
}

impl Default for Scopes {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            shown: None,
            texture: None,
            sent: None,
            sent_at: None,
            height_drag: None,
            busy: false,
            sender,
            receiver,
        }
    }
}

impl Scopes {
    /// Shows `scope` for `source`, measuring it again when it changes, with
    /// a picker for the scope. `live` is the newest live view frame. While
    /// `collapsed`, only the title and a button to expand them are shown and
    /// nothing is measured (CT16). The graph is `height` tall, which
    /// dragging its bottom edge sets (CT21).
    #[allow(clippy::too_many_arguments)]
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        scope: &mut Scope,
        collapsed: &mut bool,
        height: &mut u16,
        source: Option<Source>,
        live: Option<&Arc<Frame>>,
        guides: &Guides,
    ) {
        let ctx = ui.ctx().clone();
        self.receive(&ctx);

        let mut toggled = false;
        ui.horizontal(|ui| {
            ui.label(section_title(&t!("cine-scopes")));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (icon, name, hint) = if *collapsed {
                    (
                        Icon::Expand,
                        t!("cine-scopes-show"),
                        t!("cine-scopes-show-hint"),
                    )
                } else {
                    (
                        Icon::Collapse,
                        t!("cine-scopes-hide"),
                        t!("cine-scopes-hide-hint"),
                    )
                };
                toggled = ui
                    .add(ToolButton::icon(icon, name))
                    .on_hover_text(hint)
                    .clicked();
                if *collapsed {
                    return;
                }
                let label = match &source {
                    Some(Source::Live) => t!("live-view"),
                    Some(Source::Test(n, _)) => t!("cine-test-shot-number", number = *n),
                    None => return,
                };
                ui.label(dim(label).size(11.0));
            });
        });
        if toggled {
            *collapsed = !*collapsed;
        }
        if *collapsed {
            self.hide();
            return;
        }
        if let Some(source) = &source {
            self.update(&ctx, *scope, source, live, guides);
        }
        ui.add_space(4.0);
        // One bordered control across the panel, so the scopes read as a
        // single choice (CT13). What each shows is the graph's tooltip.
        let options: Vec<(Scope, String)> = Scope::ALL.iter().map(|&c| (c, c.label())).collect();
        segmented(ui, ui.available_width(), scope, &options);
        ui.add_space(6.0);

        let graph_height = f32::from(self.height_drag.unwrap_or(*height));
        let (area, response) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), graph_height),
            Sense::hover(),
        );
        let shown = self
            .shown
            .as_ref()
            .filter(|(s, sc, _)| source.as_ref() == Some(s) && sc == scope)
            .map(|(_, _, result)| result);
        // The waveform and parade keep a scale at their left, outside the
        // trace, so the trace is never drawn over (CT13).
        let traced = matches!(scope, Scope::Waveform | Scope::Parade);
        let rect = if traced {
            let (scale, rect) = area.split_left_right_at_x(area.left() + SCALE_WIDTH);
            waveform_scale(&ui.painter_at(scale), scale, rect.shrink(1.0).y_range());
            rect
        } else {
            area
        };
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, theme::surface());
        match shown {
            Some(Ok(counts)) => {
                match scope {
                    Scope::Histogram => histogram(&painter, rect, counts),
                    Scope::Waveform | Scope::Parade => {
                        if let Some(texture) = &self.texture {
                            waveform(&painter, rect, texture, *scope == Scope::Parade);
                        }
                    }
                }
                response.on_hover_text(scope.hint());
            }
            Some(Err(e)) => {
                let message = painter.layout(
                    t!("cine-scopes-failed", reason = e.as_str()),
                    FontId::proportional(11.0),
                    theme::text_dim(),
                    rect.width() - 16.0,
                );
                painter.galley(
                    rect.center() - message.size() / 2.0,
                    message,
                    theme::text_dim(),
                );
            }
            None => {
                let text = if source.is_some() {
                    t!("loading")
                } else {
                    t!("cine-scopes-none")
                };
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    text,
                    FontId::proportional(11.0),
                    theme::text_dim(),
                );
            }
        }
        painter.rect_stroke(
            rect,
            0.0,
            Stroke::new(1.0, theme::border()),
            egui::StrokeKind::Inside,
        );
        let (edge, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), EDGE_HEIGHT), Sense::hover());
        resize_edge(ui, edge, &mut self.height_drag, height);

        // How much of the picture is clipped at each end.
        let counts = shown.and_then(|r| r.as_deref().ok());
        let crushed = counts.map(Counts::crushed_share);
        let blown = counts.map(Counts::blown_share);
        let shown = |share: Option<f32>| share.map_or_else(|| "—".to_owned(), percent);
        ui.horizontal(|ui| {
            readout(
                ui,
                t!("cine-scopes-crushed", percent = shown(crushed)),
                crushed,
            )
            .on_hover_text(t!("cine-scopes-crushed-hint"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                readout(ui, t!("cine-scopes-blown", percent = shown(blown)), blown)
                    .on_hover_text(t!("cine-scopes-blown-hint"));
            });
        });
    }

    /// Sends `source` to be measured for `scope` when it is not what was
    /// last measured.
    fn update(
        &mut self,
        ctx: &egui::Context,
        scope: Scope,
        source: &Source,
        live: Option<&Arc<Frame>>,
        guides: &Guides,
    ) {
        if self.busy
            || self
                .sent
                .as_ref()
                .is_some_and(|(sent, g, sc)| sent.is(source, live) && g == guides && *sc == scope)
        {
            return;
        }
        // A newer live view frame waits until the interval has passed. A new
        // source, scope, or guides is measured at once.
        let newer_frame = matches!(source, Source::Live)
            && self.sent.as_ref().is_some_and(|(sent, g, sc)| {
                matches!(sent, Sent::Live(_)) && g == guides && *sc == scope
            });
        if newer_frame && let Some(wait) = self.sent_at.and_then(|at| live_wait(at.elapsed())) {
            ctx.request_repaint_after(wait);
            return;
        }
        let sender = self.sender.clone();
        let repaint = ctx.clone();
        let guides = *guides;
        match source {
            Source::Live => {
                let Some(frame) = live else {
                    return;
                };
                let frame = Arc::clone(frame);
                self.sent = Some((Sent::Live(Arc::clone(&frame)), guides, scope));
                thread::spawn(move || {
                    let (width, height) = (frame.width as usize, frame.height as usize);
                    let measured = measure(&frame.rgba, width, height, &guides, scope);
                    let _ = sender.send(Done(Source::Live, scope, Ok(Box::new(measured))));
                    repaint.request_repaint();
                });
            }
            Source::Test(_, path) => {
                self.sent = Some((Sent::Test(path.clone()), guides, scope));
                let source = source.clone();
                let path: PathBuf = path.clone();
                thread::spawn(move || {
                    let result = brick_background::guarded(
                        || measure_test(&path, &guides, scope).map(Box::new),
                        Err,
                    );
                    let _ = sender.send(Done(source, scope, result));
                    repaint.request_repaint();
                });
            }
        }
        self.busy = true;
        self.sent_at = Some(Instant::now());
    }

    /// Forgets what was measured, so nothing stale shows when the scopes are
    /// expanded again and the waveform's texture is freed. A measurement
    /// still running is received and dropped.
    fn hide(&mut self) {
        self.shown = None;
        self.texture = None;
        self.sent = None;
        self.sent_at = None;
    }

    fn receive(&mut self, ctx: &egui::Context) {
        for Done(source, scope, result) in self.receiver.try_iter() {
            self.busy = false;
            let result = result.map(|measured| {
                let Measured { counts, trace } = *measured;
                if let Some(image) = trace {
                    match &mut self.texture {
                        Some(texture) => texture.set(image, egui::TextureOptions::LINEAR),
                        None => {
                            self.texture = Some(ctx.load_texture(
                                "waveform",
                                image,
                                egui::TextureOptions::LINEAR,
                            ));
                        }
                    }
                }
                Box::new(counts)
            });
            self.shown = Some((source, scope, result));
        }
    }
}

/// The strip under the graph, in `edge`, dragged to make the graph
/// taller or shorter and saved as `saved` when let go, or double clicked
/// to return it to its default height (CT21). `drag` is the height while
/// it is dragged.
fn resize_edge(ui: &mut egui::Ui, edge: Rect, drag: &mut Option<u16>, saved: &mut u16) {
    let response = ui
        .interact(
            edge,
            egui::Id::unique("cinematography_scopes_edge"),
            Sense::click_and_drag(),
        )
        .on_hover_text(t!("cine-scopes-resize-hint"));
    let ctx = ui.ctx();
    if response.dragged()
        && let (Some(origin), Some(pointer)) = (
            ctx.input(|i| i.pointer.press_origin()),
            ctx.pointer_latest_pos(),
        )
    {
        *drag = Some(dragged_height(*saved, pointer.y - origin.y));
    }
    if response.drag_stopped() {
        if let Some(height) = drag.take() {
            *saved = height;
        }
    } else if !response.dragged() {
        *drag = None;
    }
    if response.double_clicked() {
        *saved = DEFAULT_SCOPE_HEIGHT;
        *drag = None;
    }
    let active = response.dragged() || response.hovered();
    if active {
        ctx.set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    // A grip at the middle of the edge, so it reads as something to
    // drag, lit with the line along the graph's foot while held.
    let painter = ui.painter();
    let color = if active {
        theme::brick_hover()
    } else {
        theme::border()
    };
    if active {
        painter.hline(edge.x_range(), edge.top() + 1.0, Stroke::new(2.0, color));
    }
    let center = edge.center();
    for dy in [-1.5, 1.5] {
        painter.hline(
            center.x - 12.0..=center.x + 12.0,
            center.y + dy,
            Stroke::new(1.0, color),
        );
    }
}

/// The graph's height when its bottom edge, at `from` high, is dragged
/// `down` (up where negative), within the heights offered (CT21).
fn dragged_height(from: u16, down: f32) -> u16 {
    let (low, high) = (*SCOPE_HEIGHTS.start(), *SCOPE_HEIGHTS.end());
    (f32::from(from) + down)
        .round()
        .clamp(f32::from(low), f32::from(high)) as u16
}

/// How much longer a newer live view frame waits to be measured, `since`
/// the last measurement was sent, or `None` when it can be measured now.
fn live_wait(since: Duration) -> Option<Duration> {
    LIVE_INTERVAL
        .checked_sub(since)
        .filter(|wait| !wait.is_zero())
}

/// Measures the part of a picture the guides frame for `scope`: the counts
/// for the histogram and the clipping readouts, and the waveform or parade.
fn measure(rgba: &[u8], width: usize, height: usize, guides: &Guides, scope: Scope) -> Measured {
    let crop = framed(guides, width as f32 / height.max(1) as f32);
    let counts = count(rgba, width, height, crop);
    let trace = match scope {
        Scope::Histogram => None,
        Scope::Waveform => Some(trace_image(
            &trace(rgba, width, height, crop, false),
            &[Color32::WHITE],
        )),
        Scope::Parade => Some(trace_image(
            &trace(rgba, width, height, crop, true),
            &CHANNELS,
        )),
    };
    Measured { counts, trace }
}

fn measure_test(path: &Path, guides: &Guides, scope: Scope) -> Result<Measured, String> {
    let image = images::load(path, TEST_SIDE)?;
    let [width, height] = image.resolution();
    Ok(measure(image.as_raw(), width, height, guides, scope))
}

/// A clipping readout, highlighted when enough of the picture is clipped,
/// beside a dot that lights up with it.
fn readout(ui: &mut egui::Ui, text: String, share: Option<f32>) -> egui::Response {
    let warned = share.is_some_and(|s| s >= CLIPPED_WARNING);
    let text = egui::RichText::new(text).size(11.0);
    let text = if warned {
        text.color(theme::brick_hover()).strong()
    } else {
        text.color(theme::text_dim())
    };
    ui.spacing_mut().item_spacing.x = 5.0;
    let (mark, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
    let dot = if warned {
        theme::brick_hover()
    } else {
        theme::border()
    };
    ui.painter().circle_filled(mark.center(), 3.5, dot);
    ui.label(text)
}

/// A share as a percentage with one decimal, such as `2.4%`.
fn percent(share: f32) -> String {
    format!("{:.1}%", share * 100.0)
}

/// Draws the luma histogram filled, with the channels as lines over it.
fn histogram(painter: &egui::Painter, rect: Rect, counts: &Counts) {
    // A ramp from black to white along the foot, so each brightness can be
    // read off where it falls.
    let (inner, ramp) = rect
        .shrink(1.0)
        .split_top_bottom_at_y(rect.bottom() - 1.0 - RAMP_HEIGHT);
    gradient(painter, ramp, false);
    // The ends hold every clipped pixel and would flatten the rest, so the
    // graph is scaled to the tallest brightness between them.
    let tallest = std::iter::once(&counts.luma)
        .chain(&counts.channels)
        .flat_map(|bins| bins[1..255].iter().copied())
        .max()
        .unwrap_or(0)
        .max(1) as f32;
    let x = |i: usize| inner.left() + (i as f32 + 0.5) / 256.0 * inner.width();
    let y = |c: u32| inner.bottom() - (c as f32 / tallest).min(1.0) * inner.height();

    // Quarter lines, so the tones can be placed by eye.
    for quarter in 1..4 {
        let gx = inner.left() + inner.width() * quarter as f32 / 4.0;
        painter.line_segment(
            [Pos2::new(gx, inner.top()), Pos2::new(gx, inner.bottom())],
            Stroke::new(1.0, theme::border().gamma_multiply(0.6)),
        );
    }

    let fill = theme::text_dim().gamma_multiply(0.45);
    let column = inner.width() / 256.0;
    for (i, &c) in counts.luma.iter().enumerate() {
        if c == 0 {
            continue;
        }
        let top = y(c);
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(x(i) - column / 2.0, top),
                Pos2::new(x(i) + column / 2.0 + 0.5, inner.bottom()),
            ),
            0.0,
            fill,
        );
    }
    for (channel, color) in counts.channels.iter().zip(CHANNELS) {
        let points = channel
            .iter()
            .enumerate()
            .map(|(i, &c)| Pos2::new(x(i), y(c)))
            .collect();
        painter.add(egui::Shape::line(points, Stroke::new(1.0, color)));
    }

    // Marks at the ends that light up when the picture is clipped there.
    let mark = 7.0;
    for (share, corner, dir) in [
        (counts.crushed_share(), inner.left_top(), 1.0),
        (counts.blown_share(), inner.right_top(), -1.0),
    ] {
        let color = if share >= CLIPPED_WARNING {
            theme::brick_hover()
        } else {
            theme::border()
        };
        painter.add(egui::Shape::convex_polygon(
            vec![
                corner,
                corner + Vec2::new(dir * mark, 0.0),
                corner + Vec2::new(0.0, mark),
            ],
            color,
            Stroke::NONE,
        ));
    }
}

/// Draws the waveform, or the parade's three channels side by side, over
/// lines at every quarter of the way from black to white. The luma trace
/// takes the text color so it reads in every theme. Each channel of the
/// parade has a lane of its own, faintly tinted and capped in its color.
fn waveform(painter: &egui::Painter, rect: Rect, texture: &egui::TextureHandle, parade: bool) {
    let inner = rect.shrink(1.0);
    let lanes: Vec<(Rect, Rect, Color32)> = if parade {
        let width = (inner.width() - 2.0 * PARADE_GAP) / 3.0;
        (0..3)
            .map(|plane| {
                let left = inner.left() + plane as f32 * (width + PARADE_GAP);
                let lane = Rect::from_x_y_ranges(left..=left + width, inner.y_range());
                let uv =
                    Rect::from_x_y_ranges(plane as f32 / 3.0..=(plane + 1) as f32 / 3.0, 0.0..=1.0);
                (lane, uv, Color32::WHITE)
            })
            .collect()
    } else {
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        vec![(inner, uv, theme::text())]
    };
    if parade {
        // The gaps between the lanes are the panel's own background.
        painter.rect_filled(inner, 0.0, theme::background());
        for ((lane, _, _), color) in lanes.iter().zip(CHANNELS) {
            painter.rect_filled(*lane, 0.0, theme::surface());
            painter.rect_filled(*lane, 0.0, color.gamma_multiply(0.05));
        }
    }
    for (lane, _, _) in &lanes {
        graticule(painter, *lane);
    }
    for (lane, uv, tint) in &lanes {
        painter.image(texture.id(), *lane, *uv, *tint);
    }
    if parade {
        for ((lane, _, _), color) in lanes.iter().zip(CHANNELS) {
            let cap = Rect::from_x_y_ranges(lane.x_range(), lane.top()..=lane.top() + 2.0);
            painter.rect_filled(cap, 0.0, color);
        }
    }
}

/// Lines across `rect` at every quarter of the way from black to white,
/// black and white themselves the strongest.
fn graticule(painter: &egui::Painter, rect: Rect) {
    for quarter in 0..=4 {
        let y = rect.bottom() - rect.height() * quarter as f32 / 4.0;
        let y = y.clamp(rect.top() + 0.5, rect.bottom() - 0.5);
        let strength = if quarter % 4 == 0 { 0.9 } else { 0.45 };
        painter.hline(
            rect.x_range(),
            y,
            Stroke::new(1.0, theme::border().gamma_multiply(strength)),
        );
    }
}

/// The scale at the left of the waveform and parade: a ramp from black at
/// the foot of `levels` to white at its top, and where 0, 50, and 100 are,
/// so clipping against either end reads at once.
fn waveform_scale(painter: &egui::Painter, scale: Rect, levels: egui::Rangef) {
    let ramp = Rect::from_x_y_ranges(scale.right() - 6.0..=scale.right() - 3.0, levels);
    gradient(painter, ramp, true);
    // The ends sit inside the scale, so they are not cut off.
    for (label, share, align) in [
        ("100", 1.0, Align2::RIGHT_TOP),
        ("50", 0.5, Align2::RIGHT_CENTER),
        ("0", 0.0, Align2::RIGHT_BOTTOM),
    ] {
        let y = levels.max - levels.span() * share;
        painter.text(
            Pos2::new(ramp.left() - 4.0, y),
            align,
            label,
            FontId::proportional(9.0),
            theme::text_dim(),
        );
    }
}

/// A ramp from black to white filling `rect`: up it when `vertical`,
/// otherwise from left to right.
fn gradient(painter: &egui::Painter, rect: Rect, vertical: bool) {
    let mut mesh = egui::Mesh::default();
    let (black, white) = (Color32::BLACK, Color32::WHITE);
    let corners = if vertical {
        [white, white, black, black]
    } else {
        [black, white, white, black]
    };
    // Top left, top right, bottom right, bottom left.
    for (pos, color) in [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ]
    .into_iter()
    .zip(corners)
    {
        mesh.colored_vertex(pos, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole() -> Rect {
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))
    }

    fn picture(pixels: &[[u8; 3]]) -> Vec<u8> {
        pixels
            .iter()
            .flat_map(|&[r, g, b]| [r, g, b, 255])
            .collect()
    }

    #[test]
    fn counts_every_channel_and_luma() {
        let rgba = picture(&[[255, 255, 255], [0, 0, 0], [255, 0, 0], [128, 128, 128]]);
        let counts = count(&rgba, 2, 2, whole());
        assert_eq!(counts.samples, 4);
        assert_eq!(counts.luma[255], 1);
        assert_eq!(counts.luma[0], 1);
        assert_eq!(counts.luma[luma(255, 0, 0) as usize], 1);
        assert_eq!(counts.channels[0][255], 2);
        assert_eq!(counts.channels[1][0], 2);
        assert_eq!(counts.channels[2][128], 1);
    }

    #[test]
    fn luma_spans_black_to_white() {
        assert_eq!(luma(0, 0, 0), 0);
        assert_eq!(luma(255, 255, 255), 255);
        // Green looks brighter than red, and red than blue.
        assert!(luma(0, 200, 0) > luma(200, 0, 0));
        assert!(luma(200, 0, 0) > luma(0, 0, 200));
    }

    #[test]
    fn clipping_counts_crushed_and_blown_pixels() {
        // A pure red is blown in red but not crushed: it still has a
        // channel above black.
        let rgba = picture(&[[0, 0, 0], [255, 0, 0], [10, 10, 10], [200, 200, 200]]);
        let counts = count(&rgba, 4, 1, whole());
        assert_eq!(counts.crushed, 1);
        assert_eq!(counts.blown, 1);
        assert_eq!(counts.crushed_share(), 0.25);
        assert_eq!(counts.blown_share(), 0.25);
    }

    #[test]
    fn only_the_crop_is_counted() {
        // Left half black, right half white.
        let rgba = picture(&[[0, 0, 0], [255, 255, 255], [0, 0, 0], [255, 255, 255]]);
        let right = Rect::from_min_max(Pos2::new(0.5, 0.0), Pos2::new(1.0, 1.0));
        let counts = count(&rgba, 2, 2, right);
        assert_eq!(counts.samples, 2);
        assert_eq!(counts.luma[255], 2);
        assert_eq!(counts.crushed, 0);
    }

    #[test]
    fn opaque_bars_keep_what_they_crop_out_of_the_measure() {
        // A wide picture, black at either side of the middle half that a
        // 4:3 guide frames, which is white.
        let pixels: Vec<[u8; 3]> = (0..3)
            .flat_map(|_| {
                (0..8).map(|x| {
                    if (2..6).contains(&x) {
                        [255; 3]
                    } else {
                        [0; 3]
                    }
                })
            })
            .collect();
        let rgba = picture(&pixels);
        let mut guides = Guides {
            shown: true,
            aspect: Some(crate::guides::AspectGuide::FourThree),
            shade: 1.0,
            ..Guides::default()
        };
        let counts = measure(&rgba, 8, 3, &guides, Scope::Histogram).counts;
        assert!(counts.samples > 0);
        assert_eq!(counts.luma[255], counts.samples);
        assert_eq!(counts.crushed, 0);
        // See-through bars crop nothing (CT12).
        guides.shade = 0.5;
        let counts = measure(&rgba, 8, 3, &guides, Scope::Histogram).counts;
        assert_eq!(counts.crushed, counts.samples / 2);
    }

    #[test]
    fn large_pictures_are_sampled() {
        let (width, height) = (1000, 1000);
        let rgba = vec![100; width * height * 4];
        let counts = count(&rgba, width, height, whole());
        assert!(counts.samples as usize <= MAX_SAMPLES);
        assert!(counts.samples as usize > MAX_SAMPLES / 2);
        assert_eq!(counts.luma[100], counts.samples);
    }

    #[test]
    fn an_empty_picture_counts_nothing() {
        let counts = count(&[], 0, 0, whole());
        assert_eq!(counts.samples, 0);
        assert_eq!(counts.blown_share(), 0.0);
        // Too few bytes for its size.
        assert_eq!(count(&[0; 4], 2, 2, whole()).samples, 0);
    }

    /// Draws the scopes for one UI frame of live view showing `frame`.
    fn draw(ctx: &egui::Context, scopes: &mut Scopes, collapsed: &mut bool, frame: &Arc<Frame>) {
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let mut scope = Scope::Waveform;
            let guides = Guides::default();
            let mut height = DEFAULT_SCOPE_HEIGHT;
            scopes.ui(
                ui,
                &mut scope,
                collapsed,
                &mut height,
                Some(Source::Live),
                Some(frame),
                &guides,
            );
        });
        // No renderer takes the textures in a test.
        output.textures_delta.clear();
    }

    fn gray_frame() -> Arc<Frame> {
        Arc::new(Frame {
            width: 4,
            height: 4,
            rgba: vec![128; 4 * 4 * 4],
        })
    }

    #[test]
    fn collapsed_scopes_measure_nothing() {
        let ctx = egui::Context::default();
        let mut scopes = Scopes::default();
        let mut collapsed = false;
        let frame = gray_frame();
        draw(&ctx, &mut scopes, &mut collapsed, &frame);
        assert!(scopes.sent.is_some());
        let deadline = Instant::now() + Duration::from_secs(5);
        while scopes.busy {
            assert!(Instant::now() < deadline, "the measurement never finished");
            thread::sleep(Duration::from_millis(5));
            scopes.receive(&ctx);
        }
        assert!(scopes.shown.is_some());
        assert!(scopes.texture.is_some());

        // Collapsing forgets what was measured and measures no new frames.
        collapsed = true;
        for _ in 0..3 {
            draw(&ctx, &mut scopes, &mut collapsed, &gray_frame());
        }
        assert!(collapsed);
        assert!(!scopes.busy);
        assert!(scopes.sent.is_none());
        assert!(scopes.shown.is_none());
        assert!(scopes.texture.is_none());

        // Expanding measures the newest frame at once.
        collapsed = false;
        draw(&ctx, &mut scopes, &mut collapsed, &gray_frame());
        assert!(scopes.busy);
    }

    #[test]
    fn live_view_is_measured_at_most_ten_times_a_second() {
        assert_eq!(live_wait(Duration::ZERO), Some(LIVE_INTERVAL));
        assert_eq!(
            live_wait(Duration::from_millis(40)),
            Some(Duration::from_millis(60))
        );
        assert_eq!(live_wait(LIVE_INTERVAL), None);
        assert_eq!(live_wait(Duration::from_secs(1)), None);
    }

    #[test]
    fn the_graph_is_dragged_within_its_heights() {
        assert!(SCOPE_HEIGHTS.contains(&DEFAULT_SCOPE_HEIGHT));
        assert_eq!(dragged_height(140, 60.0), 200);
        assert_eq!(dragged_height(140, -1000.0), *SCOPE_HEIGHTS.start());
        assert_eq!(dragged_height(140, 1000.0), *SCOPE_HEIGHTS.end());
    }

    #[test]
    fn percentages_have_one_decimal() {
        assert_eq!(percent(0.0), "0.0%");
        assert_eq!(percent(0.0244), "2.4%");
        assert_eq!(percent(1.0), "100.0%");
    }

    /// The level a column's samples are all at, if they are.
    fn only_level(trace: &Trace, plane: usize, column: usize) -> Option<usize> {
        let levels: Vec<usize> = (0..LEVELS)
            .filter(|&level| trace.at(plane, column, level) > 0)
            .collect();
        match levels[..] {
            [level] => Some(level),
            _ => None,
        }
    }

    #[test]
    fn the_waveform_keeps_left_and_right() {
        // Black on the left, white on the right.
        let rgba = picture(&[[0, 0, 0], [255, 255, 255]]);
        let trace = trace(&rgba, 2, 1, whole(), false);
        assert_eq!(trace.planes.len(), 1);
        assert_eq!(only_level(&trace, 0, 0), Some(0));
        let right = WAVEFORM_COLUMNS / 2;
        assert_eq!(only_level(&trace, 0, right), Some(LEVELS - 1));
        assert_eq!(trace.per_column.iter().sum::<u32>(), 2);
    }

    #[test]
    fn the_parade_traces_each_channel() {
        let rgba = picture(&[[255, 128, 0]]);
        let trace = trace(&rgba, 1, 1, whole(), true);
        assert_eq!(trace.planes.len(), 3);
        assert_eq!(only_level(&trace, 0, 0), Some(LEVELS - 1));
        assert_eq!(only_level(&trace, 1, 0), Some(LEVELS / 2));
        assert_eq!(only_level(&trace, 2, 0), Some(0));
    }

    #[test]
    fn the_waveform_follows_the_crop() {
        // Only the white right half is traced, across the whole width.
        let rgba = picture(&[[0, 0, 0], [255, 255, 255]]);
        let right = Rect::from_min_max(Pos2::new(0.5, 0.0), Pos2::new(1.0, 1.0));
        let trace = trace(&rgba, 2, 1, right, false);
        assert_eq!(only_level(&trace, 0, 0), Some(LEVELS - 1));
    }

    #[test]
    fn trace_images_put_white_at_the_top() {
        let rgba = picture(&[[255, 255, 255]]);
        let image = trace_image(&trace(&rgba, 1, 1, whole(), false), &[Color32::WHITE]);
        assert_eq!(image.resolution(), [WAVEFORM_COLUMNS, LEVELS]);
        assert_eq!(image.pixels()[0].a(), 255);
        assert_eq!(image.pixels()[(LEVELS - 1) * WAVEFORM_COLUMNS].a(), 0);
    }

    #[test]
    fn a_column_spread_thin_still_shows() {
        assert_eq!(strength(10, 10), 1.0);
        assert!(strength(1, LEVELS as u32) > 0.3);
        assert!(strength(1, 1000) < strength(1, 100));
    }
}

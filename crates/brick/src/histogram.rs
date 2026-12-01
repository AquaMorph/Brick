//! The histogram of the Cinematography tab: how bright the picture's pixels
//! are, overall and channel by channel, and how much of it is clipped
//! (CT12). It is counted on background threads from a sample of the
//! picture, so live view never waits for it (CT2).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};

use crate::camera::Frame;
use crate::direct::{dim, section_title};
use crate::guides::Guides;
use crate::images;
use crate::theme;

/// The most pixels counted for one histogram. Larger pictures are sampled
/// evenly, which keeps the shape while keeping the count fast.
const MAX_SAMPLES: usize = 1 << 16;
/// Longest side a test shot is decoded at to count it.
const TEST_SIDE: u32 = 1024;
/// Height of the graph.
const GRAPH_HEIGHT: f32 = 96.0;
/// The share of the picture clipped before the readout is highlighted.
const CLIPPED_WARNING: f32 = 0.001;
/// The channels, the same in every theme so they read as red, green, and
/// blue on dark and light backgrounds alike.
const CHANNELS: [Color32; 3] = [
    Color32::from_rgb(225, 70, 70),
    Color32::from_rgb(70, 190, 90),
    Color32::from_rgb(80, 135, 240),
];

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
    /// at least one colour.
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
    if width == 0 || height == 0 || rgba.len() < width * height * 4 {
        return counts;
    }
    let span = |from: f32, to: f32, size: usize| {
        let start = ((from.clamp(0.0, 1.0) * size as f32) as usize).min(size - 1);
        let end = ((to.clamp(0.0, 1.0) * size as f32).ceil() as usize).clamp(start + 1, size);
        (start, end)
    };
    let (left, right) = span(crop.left(), crop.right(), width);
    let (top, bottom) = span(crop.top(), crop.bottom(), height);
    let area = (right - left) * (bottom - top);
    // Every `step`th pixel across and down, so at most MAX_SAMPLES.
    let step = (area as f64 / MAX_SAMPLES as f64).sqrt().ceil().max(1.0) as usize;
    for y in (top..bottom).step_by(step) {
        let row = &rgba[y * width * 4..(y + 1) * width * 4];
        for x in (left..right).step_by(step) {
            let [r, g, b] = [row[x * 4], row[x * 4 + 1], row[x * 4 + 2]];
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
        }
    }
    counts
}

/// Rec. 709 luma in whole numbers. The weights add up to 256, so white is
/// 255.
fn luma(r: u8, g: u8, b: u8) -> u8 {
    ((54 * r as u32 + 183 * g as u32 + 19 * b as u32) >> 8) as u8
}

/// The part of a picture `aspect` wide for its height that the guides crop
/// it to (CT4), from 0 to 1 across and down it.
fn framed(guides: &Guides, aspect: f32) -> Rect {
    let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(aspect, 1.0));
    guides.place(area, aspect).1
}

/// What the histogram counts.
#[derive(Clone, PartialEq, Debug)]
pub enum Source {
    Live,
    /// A test shot by its number and the path of its image.
    Test(u32, PathBuf),
}

/// A finished count and what it counted.
struct Done(Source, Result<Box<Counts>, String>);

pub struct Histogram {
    /// The newest result and what it counts.
    shown: Option<(Source, Result<Box<Counts>, String>)>,
    /// What was last sent to be counted, so the same picture is not
    /// counted twice.
    sent: Option<(Sent, Guides)>,
    /// Whether a count is running. Only one runs at a time and live view
    /// frames that arrive meanwhile are skipped.
    busy: bool,
    sender: Sender<Done>,
    receiver: Receiver<Done>,
}

/// A picture sent to be counted.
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

impl Default for Histogram {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            shown: None,
            sent: None,
            busy: false,
            sender,
            receiver,
        }
    }
}

impl Histogram {
    /// Shows the histogram of `source`, counting it again when it changes.
    /// `live` is the newest live view frame.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        source: Option<Source>,
        live: Option<&Arc<Frame>>,
        guides: &Guides,
    ) {
        let ctx = ui.ctx().clone();
        self.receive();
        if let Some(source) = &source {
            self.update(&ctx, source, live, guides);
        }

        ui.horizontal(|ui| {
            ui.label(section_title(&t!("cine-histogram")));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = match &source {
                    Some(Source::Live) => t!("cine-histogram-live"),
                    Some(Source::Test(n, _)) => t!("cine-histogram-test", number = *n),
                    None => return,
                };
                ui.label(dim(label).size(11.0));
            });
        });
        ui.add_space(4.0);

        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), GRAPH_HEIGHT),
            Sense::hover(),
        );
        let shown = self
            .shown
            .as_ref()
            .filter(|(s, _)| source.as_ref() == Some(s))
            .map(|(_, result)| result);
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, theme::surface());
        match shown {
            Some(Ok(counts)) => {
                graph(&painter, rect, counts);
                response.on_hover_text(t!("cine-histogram-hint"));
            }
            Some(Err(e)) => {
                let message = painter.layout(
                    t!("cine-histogram-failed", reason = e.as_str()),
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
                    t!("cine-histogram-none")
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

        // How much of the picture is clipped at each end.
        let counts = shown.and_then(|r| r.as_deref().ok());
        let crushed = counts.map(Counts::crushed_share);
        let blown = counts.map(Counts::blown_share);
        let shown = |share: Option<f32>| share.map_or_else(|| "—".to_owned(), percent);
        ui.horizontal(|ui| {
            readout(
                ui,
                t!("cine-histogram-crushed", percent = shown(crushed)),
                crushed,
            )
            .on_hover_text(t!("cine-histogram-crushed-hint"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                readout(
                    ui,
                    t!("cine-histogram-blown", percent = shown(blown)),
                    blown,
                )
                .on_hover_text(t!("cine-histogram-blown-hint"));
            });
        });
    }

    /// Sends `source` to be counted when it is not what was last counted.
    fn update(
        &mut self,
        ctx: &egui::Context,
        source: &Source,
        live: Option<&Arc<Frame>>,
        guides: &Guides,
    ) {
        if self.busy
            || self
                .sent
                .as_ref()
                .is_some_and(|(sent, g)| sent.is(source, live) && g == guides)
        {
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
                self.sent = Some((Sent::Live(Arc::clone(&frame)), guides));
                thread::spawn(move || {
                    let (width, height) = (frame.width as usize, frame.height as usize);
                    let crop = framed(&guides, width as f32 / height.max(1) as f32);
                    let counts = count(&frame.rgba, width, height, crop);
                    let _ = sender.send(Done(Source::Live, Ok(Box::new(counts))));
                    repaint.request_repaint();
                });
            }
            Source::Test(_, path) => {
                self.sent = Some((Sent::Test(path.clone()), guides));
                let source = source.clone();
                let path: PathBuf = path.clone();
                thread::spawn(move || {
                    let result = count_test(&path, &guides).map(Box::new);
                    let _ = sender.send(Done(source, result));
                    repaint.request_repaint();
                });
            }
        }
        self.busy = true;
    }

    fn receive(&mut self) {
        for Done(source, result) in self.receiver.try_iter() {
            self.busy = false;
            self.shown = Some((source, result));
        }
    }
}

fn count_test(path: &Path, guides: &Guides) -> Result<Counts, String> {
    let image = images::load(path, TEST_SIDE)?;
    let [width, height] = image.size;
    let crop = framed(guides, width as f32 / height.max(1) as f32);
    Ok(count(image.as_raw(), width, height, crop))
}

/// A clipping readout, highlighted when enough of the picture is clipped.
fn readout(ui: &mut egui::Ui, text: String, share: Option<f32>) -> egui::Response {
    let text = egui::RichText::new(text).size(11.0);
    let text = if share.is_some_and(|s| s >= CLIPPED_WARNING) {
        text.color(theme::brick_hover()).strong()
    } else {
        text.color(theme::text_dim())
    };
    ui.label(text)
}

/// A share as a percentage with one decimal, such as `2.4%`.
fn percent(share: f32) -> String {
    format!("{:.1}%", share * 100.0)
}

/// Draws the luma histogram filled, with the channels as lines over it.
fn graph(painter: &egui::Painter, rect: Rect, counts: &Counts) {
    let inner = rect.shrink(1.0);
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

    #[test]
    fn percentages_have_one_decimal() {
        assert_eq!(percent(0.0), "0.0%");
        assert_eq!(percent(0.0244), "2.4%");
        assert_eq!(percent(1.0), "100.0%");
    }
}

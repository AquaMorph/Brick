//! The film script kept in a project, on the Direct tab: reading a scene's
//! part of it (DT12), estimating how long scenes run (DT13), and the length
//! of the whole film (DT15).

use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use eframe::egui::{self, Align, FontId, Layout, Rect, RichText, Sense, Stroke, UiBuilder, Vec2};

use crate::direct::{dim, section_title};
use crate::project::{Project, ScriptLink};
use crate::script::{self, ElementKind, Estimate, ScriptScene, estimate};
use crate::theme;

/// Characters on a line of a screenplay page. Indents are measured in them.
const PAGE_COLUMNS: f32 = 60.0;
/// The widest the page of the script reader is drawn.
const PAGE_WIDTH: f32 = 640.0;
/// The size of the script reader's text.
const PAGE_FONT: f32 = 13.0;

/// The project's copy of its film script, read in the background so a long
/// PDF never stops the window drawing.
#[derive(Default)]
pub struct ScriptCopy {
    state: State,
}

#[derive(Default)]
enum State {
    /// The project keeps no script.
    #[default]
    None,
    Reading(mpsc::Receiver<script::Result<Vec<ScriptScene>>>),
    Read(Read),
    Failed(String),
}

/// A script that has been read, with what is worked out from it.
struct Read {
    scenes: Vec<ScriptScene>,
    /// The lines each scene takes on a page (DT13).
    lines: Vec<u32>,
    /// The script scene each of the project's scenes is.
    located: Vec<Option<usize>>,
    /// The script links of the project's scenes when `located` was worked
    /// out, to tell when it needs working out again.
    links: Vec<Option<ScriptLink>>,
}

impl Read {
    fn new(scenes: Vec<ScriptScene>) -> Self {
        Self {
            lines: scenes.iter().map(estimate::lines).collect(),
            scenes,
            located: Vec::new(),
            links: Vec::new(),
        }
    }

    fn refresh(&mut self, project: &Project) {
        let scenes = project.scenes();
        let unchanged = self.links.len() == scenes.len()
            && self
                .links
                .iter()
                .zip(scenes)
                .all(|(link, scene)| link.as_ref() == scene.script());
        if !unchanged {
            self.located = script::locate(project, &self.scenes);
            self.links = scenes.iter().map(|s| s.script().cloned()).collect();
        }
    }
}

/// Where a project scene is in the script.
pub enum Lookup<'a> {
    Found {
        scene: &'a ScriptScene,
        /// The lines it takes on a page (DT13).
        lines: u32,
    },
    /// The script is still being read.
    Reading,
    /// The scene was not imported from a script.
    NotImported,
    /// The scene is not in the script last imported.
    NotInScript,
    /// The project keeps no copy of the script.
    NoCopy,
    /// The project's copy of the script could not be read.
    Failed(&'a str),
}

impl ScriptCopy {
    /// Starts reading the script the project keeps, if any.
    pub fn load(project: &Project) -> Self {
        let Some(path) = project.script_path() else {
            return Self::default();
        };
        let (sender, done) = mpsc::channel();
        thread::spawn(move || {
            let _ = sender.send(script::read(&path));
        });
        Self {
            state: State::Reading(done),
        }
    }

    /// A script just imported, already read.
    pub fn read(scenes: Vec<ScriptScene>) -> Self {
        Self {
            state: State::Read(Read::new(scenes)),
        }
    }

    /// Picks up the script once it has been read, and works out again which
    /// scene is which when the project's scenes change.
    pub fn update(&mut self, ctx: &egui::Context, project: &Project) {
        if let State::Reading(done) = &self.state {
            self.state = match done.try_recv() {
                Ok(Ok(scenes)) => State::Read(Read::new(scenes)),
                Ok(Err(e)) => State::Failed(e.to_string()),
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(100));
                    return;
                }
                Err(mpsc::TryRecvError::Disconnected) => State::Failed(t!("script-read-stopped")),
            };
        }
        if let State::Read(read) = &mut self.state {
            read.refresh(project);
        }
    }

    pub fn reading(&self) -> bool {
        matches!(self.state, State::Reading(_))
    }

    /// Where the project's scene at `index` is in the script.
    pub fn lookup(&self, project: &Project, index: usize) -> Lookup<'_> {
        if project.scene(index).is_none_or(|s| s.script().is_none()) {
            return Lookup::NotImported;
        }
        match &self.state {
            State::None => Lookup::NoCopy,
            State::Reading(_) => Lookup::Reading,
            State::Failed(error) => Lookup::Failed(error),
            State::Read(read) => match read.located.get(index).copied().flatten() {
                Some(i) => Lookup::Found {
                    scene: &read.scenes[i],
                    lines: read.lines[i],
                },
                None => Lookup::NotInScript,
            },
        }
    }

    /// How long the project's scene at `index` runs: what was recorded once
    /// it is done (DT14), and otherwise the estimate from the script (DT13).
    pub fn length(&self, project: &Project, index: usize, estimate: Estimate) -> Length {
        let Some(scene) = project.scene(index) else {
            return Length::Unknown;
        };
        if scene.done() {
            let fps = f64::from(project.frame_rate().fps());
            return Length::Recorded(scene.chosen_frames() as f64 / fps);
        }
        match self.lookup(project, index) {
            Lookup::Found { lines, .. } => {
                let eighths = estimate.eighths(lines);
                Length::Estimated {
                    eighths,
                    seconds: estimate.seconds(eighths),
                }
            }
            _ => Length::Unknown,
        }
    }
}

/// How long a scene runs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Length {
    /// The scene is done: the length of its chosen takes, in seconds.
    Recorded(f64),
    /// Estimated from the script: its length in eighths of a page, and the
    /// screen time that gives, in seconds.
    Estimated { eighths: u32, seconds: f64 },
    /// Neither done nor in the script.
    Unknown,
}

impl Length {
    pub fn seconds(self) -> f64 {
        match self {
            Length::Recorded(seconds) | Length::Estimated { seconds, .. } => seconds,
            Length::Unknown => 0.0,
        }
    }
}

/// A screen time as `m:ss`, or `h:mm:ss` from an hour.
pub fn format_length(seconds: f64) -> String {
    let total = seconds.round().max(0.0) as u64;
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// A scene's length on the page and the screen time estimated from it, such
/// as "1 3/8 pages · about 1:23".
pub fn estimate_text(eighths: u32, seconds: f64) -> String {
    t!(
        "script-estimate",
        eighths = eighths,
        pages = estimate::format_pages(eighths),
        length = format_length(seconds)
    )
}

/// The length of the whole film and how much of it is recorded (DT15).
pub struct FilmLength {
    /// How long each of the project's scenes runs.
    pub lengths: Vec<Length>,
    /// The film's length in seconds: done scenes as recorded, the others as
    /// estimated.
    pub total: f64,
    /// The recorded length of the done scenes, in seconds.
    pub recorded: f64,
    /// How many scenes are done.
    pub done: usize,
    /// How many scenes are left out, neither done nor in the script.
    pub unknown: usize,
}

impl FilmLength {
    pub fn new(project: &Project, copy: &ScriptCopy, estimate: Estimate) -> Self {
        let lengths: Vec<Length> = (0..project.scenes().len())
            .map(|i| copy.length(project, i, estimate))
            .collect();
        let total = lengths.iter().map(|l| l.seconds()).sum();
        let recorded = lengths
            .iter()
            .filter_map(|l| match l {
                Length::Recorded(seconds) => Some(*seconds),
                _ => None,
            })
            .sum();
        Self {
            done: project.scenes().iter().filter(|s| s.done()).count(),
            unknown: lengths.iter().filter(|l| **l == Length::Unknown).count(),
            lengths,
            total,
            recorded,
        }
    }

    /// The share of the film's length that is recorded, as a whole percent
    /// rounded down so the film only reads 100% once all of it is recorded.
    /// `None` while the film has no length.
    pub fn percent(&self) -> Option<u32> {
        (self.total > 0.0).then(|| percent(self.recorded, self.total))
    }
}

fn percent(recorded: f64, total: f64) -> u32 {
    // A little slack so rounding errors in summing scene lengths never turn
    // a finished film into 99%.
    ((recorded / total * 100.0 + 1e-6).floor() as u32).min(100)
}

/// The film's length across the top of the Direct tab (DT15): a bar with a
/// part for each scene, as long as the scene, filled in for scenes that are
/// done. Returns the scene clicked on.
pub fn film_bar(
    ui: &mut egui::Ui,
    project: &Project,
    copy: &ScriptCopy,
    estimate: Estimate,
    selected: Option<usize>,
) -> Option<usize> {
    let FilmLength {
        lengths,
        total,
        recorded,
        done,
        unknown,
    } = FilmLength::new(project, copy, estimate);

    ui.horizontal(|ui| {
        ui.label(section_title(&t!("film-length")));
        ui.add_space(8.0);
        if total > 0.0 {
            ui.label(
                RichText::new(t!("film-length-total", length = format_length(total)))
                    .size(15.0)
                    .strong(),
            )
            .on_hover_text(t!("film-length-total-hint"));
            ui.add_space(8.0);
            ui.label(dim(t!(
                "film-length-recorded",
                length = format_length(recorded),
                done = done,
                scenes = project.scenes().len()
            )));
        } else if copy.reading() {
            ui.spinner();
            ui.label(dim(t!("script-reading")));
        } else {
            ui.label(dim(t!("film-length-empty")));
        }
        if total > 0.0 && unknown > 0 {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(dim(t!("film-length-unknown", count = unknown)))
                    .on_hover_text(t!("film-length-unknown-hint"));
            });
        }
    });
    ui.add_space(6.0);

    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 12.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, theme::surface());
    if total <= 0.0 {
        return None;
    }
    let mut clicked = None;
    let mut left = rect.left();
    for (index, length) in lengths.iter().enumerate() {
        let seconds = length.seconds();
        if seconds <= 0.0 {
            continue;
        }
        let width = (seconds / total) as f32 * rect.width();
        let part = Rect::from_min_max(
            egui::pos2(left, rect.top()),
            egui::pos2(left + width, rect.bottom()),
        );
        left += width;
        let response = ui
            .interact(
                part,
                ui.scope_id().with(("film_scene", index)),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let fill = match length {
            Length::Recorded(_) if response.hovered() => theme::brick_hover(),
            Length::Recorded(_) => theme::brick(),
            _ if response.hovered() => theme::text_dim(),
            _ => theme::border(),
        };
        // A gap between parts, where there is room for one.
        let gap = if part.width() > 3.0 { 1.0 } else { 0.0 };
        painter.rect_filled(part.with_max_x(part.right() - gap), 0.0, fill);
        if selected == Some(index) {
            painter.rect_stroke(
                part.with_max_x(part.right() - gap),
                0.0,
                Stroke::new(2.0, theme::text()),
                egui::StrokeKind::Inside,
            );
        }
        let name = project.scene(index).map_or("", |s| s.name());
        let detail = match *length {
            Length::Recorded(seconds) => t!("film-scene-recorded", length = format_length(seconds)),
            Length::Estimated { eighths, seconds } => estimate_text(eighths, seconds),
            Length::Unknown => String::new(),
        };
        let response = response.on_hover_text(format!(
            "{}\n{detail}",
            t!("film-scene", number = index + 1, name = name)
        ));
        if response.clicked() {
            clicked = Some(index);
        }
    }
    clicked
}

/// A scene's part of the script, laid out like a screenplay page (DT12).
pub fn page(ui: &mut egui::Ui, scene: &ScriptScene) {
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            let width = ui.available_width().min(PAGE_WIDTH);
            let margin = ((ui.available_width() - width) / 2.0).max(0.0);
            ui.horizontal_top(|ui| {
                ui.add_space(margin);
                egui::Frame::new()
                    .fill(theme::surface())
                    .stroke(Stroke::new(1.0, theme::border()))
                    .inner_margin(egui::Margin::symmetric(36, 28))
                    .show(ui, |ui| {
                        // Never below zero, which egui panics on, however
                        // narrow the panels leave the page.
                        ui.set_width((width - 72.0).max(0.0));
                        ui.vertical(|ui| page_text(ui, scene));
                    });
            });
            ui.add_space(12.0);
        });
}

fn page_text(ui: &mut egui::Ui, scene: &ScriptScene) {
    ui.spacing_mut().item_spacing.y = 0.0;
    let font = FontId::monospace(PAGE_FONT);
    let line = PAGE_FONT * 1.35;
    let column = ui.available_width() / PAGE_COLUMNS;
    let text = |text: &str| RichText::new(text).font(font.clone()).color(theme::text());

    ui.horizontal(|ui| {
        ui.add(egui::Label::new(text(&scene.heading).strong()).wrap());
        if let Some(number) = &scene.number {
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                ui.label(text(number).color(theme::text_dim()));
            });
        }
    });
    for element in &scene.body {
        // Indent and width in characters, as the standard format sets them.
        let (indent, columns, blank_before, align) = match element.kind {
            ElementKind::Action => (0.0, PAGE_COLUMNS, true, Align::Min),
            ElementKind::Character => (22.0, 38.0, true, Align::Min),
            ElementKind::Parenthetical => (15.0, 25.0, false, Align::Min),
            ElementKind::Dialogue => (10.0, 35.0, false, Align::Min),
            ElementKind::Transition => (0.0, PAGE_COLUMNS, true, Align::Max),
        };
        if blank_before {
            ui.add_space(line);
        }
        let top_left = ui.cursor().min + Vec2::new(indent * column, 0.0);
        let rect = Rect::from_min_size(top_left, Vec2::new(columns * column, f32::MAX / 4.0));
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::top_down(align)),
            |ui| ui.add(egui::Label::new(text(&element.text)).wrap()),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_narrower_than_its_margins_does_not_panic() {
        let mut scene = ScriptScene::new(Some("1".into()), "INT. KITCHEN - NIGHT".into());
        scene.body.push(brick_script::Element {
            kind: ElementKind::Action,
            text: "A brick falls.".into(),
        });
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(60.0, 400.0),
            )),
            ..Default::default()
        };
        let mut output = egui::Context::default().run_ui(input, |ui| page(ui, &scene));
        // No renderer takes the textures in a test.
        output.textures_delta.clear();
    }

    #[test]
    fn lengths_are_minutes_and_seconds() {
        assert_eq!(format_length(0.0), "0:00");
        assert_eq!(format_length(59.6), "1:00");
        assert_eq!(format_length(83.0), "1:23");
        assert_eq!(format_length(3725.0), "1:02:05");
    }

    #[test]
    fn percent_recorded_rounds_down_until_finished() {
        assert_eq!(percent(0.0, 60.0), 0);
        assert_eq!(percent(59.9, 60.0), 99);
        assert_eq!(percent(30.0, 60.0), 50);
        assert_eq!(percent(0.1 + 0.2, 0.3), 100);
        assert_eq!(percent(60.0, 60.0), 100);
    }
}

//! The program's icons as SVG files, for the website (B22), drawn by the
//! same code that draws them in the program (`Icon::paint`), so the website
//! shows exactly the program's icons.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use eframe::egui::{self, Color32, Pos2, Rect, Shape, epaint};

use crate::controls::{ICON_SIZE, Icon};

/// Every icon the program draws, by the name its file is given.
const ICONS: &[(&str, Icon)] = &[
    ("first", Icon::First),
    ("previous", Icon::Previous),
    ("play", Icon::Play),
    ("stop", Icon::Stop),
    ("next", Icon::Next),
    ("last", Icon::Last),
    ("loop", Icon::Loop),
    ("last-frames", Icon::LastFrames),
    ("high-res", Icon::HighRes),
    ("onion", Icon::Onion),
    ("side-by-side", Icon::SideBySide),
    ("wipe", Icon::Wipe),
    ("flip", Icon::Flip),
    ("difference", Icon::Difference),
    ("undo", Icon::Undo),
    ("redo", Icon::Redo),
    ("capture", Icon::Capture),
    ("guides", Icon::Guides),
    ("x-sheet", Icon::XSheet),
    ("notes", Icon::Notes),
    ("clapperboard", Icon::Clapperboard),
    ("camera", Icon::Camera),
    ("moco-rig", Icon::MocoRig),
    ("bouncing-ball", Icon::BouncingBall),
    ("export", Icon::Export),
    ("collapse", Icon::Collapse),
    ("expand", Icon::Expand),
    ("nearer", Icon::Nearer(1)),
    ("farther", Icon::Farther(1)),
    ("speaker", Icon::Speaker),
    ("muted", Icon::Muted),
    ("waveform", Icon::Waveform),
    ("film", Icon::Film),
    ("headphones", Icon::Headphones),
    ("pencil", Icon::Pencil),
    ("pointer", Icon::Pointer),
    ("line", Icon::Line),
    ("curve", Icon::Curve),
    ("ticks", Icon::Ticks),
    ("eye", Icon::Eye),
    ("eye-closed", Icon::EyeClosed),
    ("target", Icon::Target),
    ("cross", Icon::Cross),
    ("trash", Icon::Trash),
    ("plus", Icon::Plus),
    ("folder", Icon::Folder),
    ("film-light", Icon::FilmLight),
    ("keyframe", Icon::Keyframe),
    ("previous-key", Icon::PreviousKey),
    ("next-key", Icon::NextKey),
    ("tiles", Icon::Tiles),
];

/// Writes each icon to `dir` as `<name>.svg`, drawn in `currentColor` so
/// it takes the color of the text around it.
pub fn write(dir: &Path) -> Result<(), String> {
    if dir.exists() {
        fs::remove_dir_all(dir).map_err(|e| format!("cannot empty {}: {e}", dir.display()))?;
    }
    fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let ctx = egui::Context::default();
    // The square each icon is drawn in, apart from anything else drawn.
    let square = Rect::from_min_size(Pos2::new(100.0, 100.0), egui::Vec2::splat(ICON_SIZE));
    for &(name, icon) in ICONS {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 400.0))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let painter = ui.painter().with_clip_rect(square);
            icon.paint(&painter, square, Color32::WHITE);
        });
        // Nothing draws the fonts egui sets up.
        output.textures_delta.clear();
        let mut body = String::new();
        for clipped in output.shapes.iter().filter(|s| s.clip_rect == square) {
            svg(&mut body, &clipped.shape, square.min)
                .map_err(|e| format!("cannot draw the {name} icon as SVG: {e}"))?;
        }
        let file = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {ICON_SIZE} {ICON_SIZE}\" width=\"{ICON_SIZE}\" height=\"{ICON_SIZE}\">{body}</svg>\n",
        );
        let path = dir.join(format!("{name}.svg"));
        fs::write(&path, file).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }
    eprintln!("wrote {} icons to {}", ICONS.len(), dir.display());
    Ok(())
}

/// A number for SVG, to a hundredth of a point.
fn n(value: f32) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    let text = format!("{rounded}");
    if text == "-0" { "0".into() } else { text }
}

/// How much of white `color` is, as an opacity. Icons are drawn in white,
/// fainter parts in white made fainter.
fn opacity(color: Color32) -> f32 {
    f32::from(color.a()) / 255.0
}

/// SVG attributes painting with `color`, as a fill or a stroke.
fn paint(kind: &str, color: Color32) -> String {
    let alpha = opacity(color);
    if alpha >= 0.999 {
        format!("{kind}=\"currentColor\"")
    } else {
        format!("{kind}=\"currentColor\" {kind}-opacity=\"{}\"", n(alpha))
    }
}

fn stroke(width: f32, color: Color32) -> String {
    if width <= 0.0 || color.a() == 0 {
        return "stroke=\"none\"".into();
    }
    format!("{} stroke-width=\"{}\"", paint("stroke", color), n(width))
}

fn fill(color: Color32) -> String {
    if color.a() == 0 {
        "fill=\"none\"".into()
    } else {
        paint("fill", color)
    }
}

fn points(points: &[Pos2], origin: Pos2) -> String {
    points
        .iter()
        .map(|p| format!("{},{}", n(p.x - origin.x), n(p.y - origin.y)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Writes `shape` as SVG, placed from `origin`.
fn svg(out: &mut String, shape: &Shape, origin: Pos2) -> Result<(), String> {
    let x = |v: f32| n(v - origin.x);
    let y = |v: f32| n(v - origin.y);
    match shape {
        Shape::Noop => {}
        Shape::Vec(shapes) => {
            for shape in shapes {
                svg(out, shape, origin)?;
            }
        }
        Shape::Circle(c) => {
            let _ = write!(
                out,
                "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" {} {}/>",
                x(c.center.x),
                y(c.center.y),
                n(c.radius),
                fill(c.fill),
                stroke(c.stroke.width, c.stroke.color)
            );
        }
        Shape::Ellipse(e) => {
            let _ = write!(
                out,
                "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\" {} {}/>",
                x(e.center.x),
                y(e.center.y),
                n(e.radius.x),
                n(e.radius.y),
                fill(e.fill),
                stroke(e.stroke.width, e.stroke.color)
            );
        }
        Shape::LineSegment {
            points: [a, b],
            stroke: s,
        } => {
            let _ = write!(
                out,
                "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" {}/>",
                x(a.x),
                y(a.y),
                x(b.x),
                y(b.y),
                stroke(s.width, s.color)
            );
        }
        Shape::Path(path) => {
            let color = match path.stroke.color {
                epaint::ColorMode::Solid(color) => color,
                epaint::ColorMode::UV(_) => return Err("a path colored along its length".into()),
            };
            let element = if path.closed { "polygon" } else { "polyline" };
            let _ = write!(
                out,
                "<{element} points=\"{}\" {} {}/>",
                points(&path.points, origin),
                if path.closed {
                    fill(path.fill)
                } else {
                    "fill=\"none\"".into()
                },
                stroke(path.stroke.width, color)
            );
        }
        Shape::Rect(r) => {
            // An inside stroke is drawn within the rectangle and an outside
            // one around it, where SVG centers it on the edge.
            let half = r.stroke.width / 2.0;
            let edge = match r.stroke_kind {
                egui::StrokeKind::Inside => r.rect.shrink(half),
                egui::StrokeKind::Middle => r.rect,
                egui::StrokeKind::Outside => r.rect.expand(half),
            };
            let _ = write!(
                out,
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" {} {}/>",
                x(edge.min.x),
                y(edge.min.y),
                n(edge.width()),
                n(edge.height()),
                n(f32::from(r.corner_radius.nw)),
                fill(r.fill),
                stroke(r.stroke.width, r.stroke.color)
            );
            if r.fill.a() > 0 && r.stroke.width > 0.0 && r.stroke_kind != egui::StrokeKind::Middle {
                return Err("a filled rectangle with an edge not on its middle".into());
            }
        }
        Shape::QuadraticBezier(q) => {
            let [a, b, c] = q.points;
            let _ = write!(
                out,
                "<path d=\"M{},{} Q{},{} {},{}{}\" {} {}/>",
                x(a.x),
                y(a.y),
                x(b.x),
                y(b.y),
                x(c.x),
                y(c.y),
                if q.closed { " Z" } else { "" },
                fill(q.fill),
                stroke(q.stroke.width, solid(&q.stroke.color)?)
            );
        }
        Shape::CubicBezier(c) => {
            let [a, b, d, e] = c.points;
            let _ = write!(
                out,
                "<path d=\"M{},{} C{},{} {},{} {},{}{}\" {} {}/>",
                x(a.x),
                y(a.y),
                x(b.x),
                y(b.y),
                x(d.x),
                y(d.y),
                x(e.x),
                y(e.y),
                if c.closed { " Z" } else { "" },
                fill(c.fill),
                stroke(c.stroke.width, solid(&c.stroke.color)?)
            );
        }
        other => return Err(format!("a shape SVG cannot hold: {other:?}")),
    }
    Ok(())
}

fn solid(color: &epaint::ColorMode) -> Result<Color32, String> {
    match color {
        epaint::ColorMode::Solid(color) => Ok(*color),
        epaint::ColorMode::UV(_) => Err("a curve colored along its length".into()),
    }
}

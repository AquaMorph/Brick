//! The mouth chart: what each mouth is called and how it is drawn, on the
//! Audio tab and the X-sheet alike (AU18).

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2, epaint::EllipseShape};

use brick_project::{Mouth, MouthMark};

/// Colors inside a mouth, the same in every theme.
const INSIDE: Color32 = Color32::from_rgb(52, 18, 20);
const TEETH: Color32 = Color32::from_rgb(238, 234, 226);
const TONGUE: Color32 = Color32::from_rgb(196, 88, 88);

/// The sounds a mouth is for, in full.
pub fn name(mouth: Mouth) -> String {
    match mouth {
        Mouth::Ai => t!("mouth-ai"),
        Mouth::E => t!("mouth-e"),
        Mouth::O => t!("mouth-o"),
        Mouth::U => t!("mouth-u"),
        Mouth::Consonant => t!("mouth-consonant"),
        Mouth::Fv => t!("mouth-fv"),
        Mouth::L => t!("mouth-l"),
        Mouth::Mbp => t!("mouth-mbp"),
        Mouth::Wq => t!("mouth-wq"),
        Mouth::Rest => t!("mouth-rest"),
    }
}

/// A mark as screen readers are told of it.
pub fn on_frame(mark: MouthMark) -> String {
    t!(
        "mouth-on-frame",
        mouth = name(mark.mouth),
        frame = mark.frame as usize
    )
}

/// The few letters a mouth is labeled with where there is little room.
pub fn letters(mouth: Mouth) -> String {
    match mouth {
        Mouth::Ai => t!("mouth-ai-letters"),
        Mouth::E => t!("mouth-e-letters"),
        Mouth::O => t!("mouth-o-letters"),
        Mouth::U => t!("mouth-u-letters"),
        Mouth::Consonant => t!("mouth-consonant-letters"),
        Mouth::Fv => t!("mouth-fv-letters"),
        Mouth::L => t!("mouth-l-letters"),
        Mouth::Mbp => t!("mouth-mbp-letters"),
        Mouth::Wq => t!("mouth-wq-letters"),
        Mouth::Rest => t!("mouth-rest-letters"),
    }
}

/// The part of an ellipse above (`top`) or below the line across it at
/// `cut`, from -1 at its top to 1 at its bottom.
fn cap(center: Pos2, radius: Vec2, cut: f32, top: bool) -> Vec<Pos2> {
    const STEPS: u8 = 12;
    let half = (1.0 - cut * cut).max(0.0).sqrt();
    // Along the curve from the line's right end to its left end.
    let from = cut.atan2(half);
    let to = if top {
        -std::f32::consts::PI - from
    } else {
        std::f32::consts::PI - from
    };
    (0..=STEPS)
        .map(|step| {
            let angle = from + (to - from) * f32::from(step) / f32::from(STEPS);
            center + Vec2::new(angle.cos() * radius.x, angle.sin() * radius.y)
        })
        .collect()
}

/// Draws `mouth` in the middle of `rect`, its lips in `lips`.
pub fn paint(painter: &Painter, rect: Rect, mouth: Mouth, lips: Color32) {
    let center = rect.center();
    let unit = rect.width().min(rect.height()) / 2.0;
    let stroke = Stroke::new((unit * 0.16).max(1.2), lips);
    // How wide and tall it opens, where the upper teeth end, and where the
    // tongue starts, down from its top at -1 to its bottom at 1.
    let (width, height, teeth, tongue) = match mouth {
        Mouth::Ai => (0.8, 0.75, Some(-0.55), Some(0.4)),
        Mouth::E => (0.9, 0.48, Some(-0.3), Some(0.45)),
        Mouth::O => (0.55, 0.7, None, Some(0.6)),
        Mouth::U => (0.4, 0.42, None, None),
        Mouth::Consonant => (0.85, 0.36, Some(1.0), None),
        Mouth::Fv => (0.75, 0.28, Some(0.2), None),
        Mouth::L => (0.75, 0.62, Some(-0.6), Some(-0.25)),
        Mouth::Wq => (0.24, 0.26, None, None),
        Mouth::Mbp | Mouth::Rest => {
            // Closed: pressed together, or at ease in a slight smile.
            let (half, sag, width) = if mouth == Mouth::Mbp {
                (0.6, 0.0, stroke.width * 2.0)
            } else {
                (0.7, 0.22, stroke.width)
            };
            let points = (-6_i8..=6)
                .map(|step| {
                    let x = f32::from(step) / 6.0;
                    center + Vec2::new(x * half, (0.5 - x * x) * sag) * unit
                })
                .collect();
            painter.add(Shape::line(points, Stroke::new(width, lips)));
            return;
        }
    };
    let radius = Vec2::new(width, height) * unit;
    painter.add(EllipseShape::filled(center, radius, INSIDE));
    for (cut, top, color) in [(tongue, false, TONGUE), (teeth, true, TEETH)] {
        if let Some(cut) = cut {
            let points = cap(center, radius, cut, top);
            painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
        }
    }
    if mouth == Mouth::Consonant {
        // Both rows of teeth, nearly closed.
        painter.hline(
            center.x - radius.x..=center.x + radius.x,
            center.y,
            Stroke::new((stroke.width * 0.6).max(1.0), INSIDE),
        );
    }
    painter.add(EllipseShape::stroke(center, radius, stroke));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caps_stay_on_their_side_of_the_cut() {
        let radius = Vec2::new(10.0, 6.0);
        for cut in [-0.6, 0.0, 0.4] {
            let line = cut * radius.y;
            assert!((cap(Pos2::ZERO, radius, cut, true).iter()).all(|p| p.y <= line + 0.01));
            assert!((cap(Pos2::ZERO, radius, cut, false).iter()).all(|p| p.y >= line - 0.01));
        }
    }
}

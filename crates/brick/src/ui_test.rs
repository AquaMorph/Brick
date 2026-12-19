//! Finds the widgets a test drew by the names screen readers are told, so a
//! test can click a button wherever the layout puts it, as the user would.

use eframe::egui::{self, Pos2, Rect, accesskit};

/// A widget a pass drew, as screen readers are told of it.
#[derive(Debug, Clone)]
pub struct Drawn {
    pub name: String,
    pub rect: Rect,
    /// Whether it is on, for a toggle or one of a set of choices.
    pub on: Option<bool>,
    #[cfg(test)]
    pub disabled: bool,
}

/// Every named widget `output` drew. `ctx` must have had AccessKit turned on
/// ([`egui::Context::enable_accesskit`]) before the pass that drew them.
pub fn drawn(_ctx: &egui::Context, output: &egui::FullOutput) -> Vec<Drawn> {
    let Some(update) = &output.platform_output.accesskit_update else {
        return Vec::new();
    };
    // egui gives AccessKit bounds in points, with the display scale on
    // the root node. Pointer events take those same points.
    let point = |x: f64, y: f64| Pos2::new(x as f32, y as f32);
    update
        .nodes
        .iter()
        .filter_map(|(_, node)| {
            let bounds = node.bounds()?;
            Some(Drawn {
                name: node.label()?.to_owned(),
                rect: Rect::from_min_max(point(bounds.x0, bounds.y0), point(bounds.x1, bounds.y1)),
                on: node.toggled().map(|on| on == accesskit::Toggled::True),
                #[cfg(test)]
                disabled: node.is_disabled(),
            })
        })
        .collect()
}

/// The one widget named `name` that `output` drew.
pub fn named(ctx: &egui::Context, output: &egui::FullOutput, name: &str) -> Drawn {
    let all = drawn(ctx, output);
    let found: Vec<&Drawn> = all.iter().filter(|d| d.name == name).collect();
    match found.as_slice() {
        [one] => (*one).clone(),
        _ => panic!("{} widgets named {name:?} among {all:?}", found.len()),
    }
}

/// The events of the primary button pressed at `at`, and of it let go,
/// each for a pass of its own.
pub fn click(at: Pos2) -> [Vec<egui::Event>; 3] {
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    [
        vec![egui::Event::PointerMoved(at)],
        vec![button(true)],
        vec![button(false)],
    ]
}

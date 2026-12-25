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

/// A context that says what it draws, for [`named`] to find.
#[cfg(test)]
pub fn context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    ctx
}

/// What egui is given for a pass in a window of `size` with `events`.
pub fn input(size: egui::Vec2, events: Vec<egui::Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        events,
        ..Default::default()
    }
}

/// Runs `ui` for one pass given `input`. Nothing renders in a test, so the
/// textures are let go, which egui checks.
pub fn run(
    ctx: &egui::Context,
    input: egui::RawInput,
    ui: impl FnMut(&mut egui::Ui),
) -> egui::FullOutput {
    let mut output = ctx.run_ui(input, ui);
    output.textures_delta.clear();
    output
}

/// Whether `output` drew exactly `text` somewhere.
#[cfg(test)]
pub fn painted(output: &egui::FullOutput, text: &str) -> bool {
    output.shapes.iter().any(
        |clipped| matches!(&clipped.shape, egui::Shape::Text(shape) if shape.galley.text() == text),
    )
}

/// `key` pressed, or let go, with `modifiers` held.
#[cfg(test)]
pub fn key(key: egui::Key, modifiers: egui::Modifiers, pressed: bool) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    }
}

/// The primary button pressed, or let go, at `at`.
pub fn button(at: Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

/// The events of the primary button pressed at `at`, and of it let go,
/// each for a pass of its own.
pub fn click(at: Pos2) -> [Vec<egui::Event>; 3] {
    [
        vec![egui::Event::PointerMoved(at)],
        vec![button(at, true)],
        vec![button(at, false)],
    ]
}

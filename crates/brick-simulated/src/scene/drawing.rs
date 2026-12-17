//! Cut paper shapes, drawn at the size of the actual frame. The two
//! DSLRs use a 960 by 640 stage, the webcam a 960 by 540 one.
use vello_cpu::{
    PixmapMut, RasterizerSettings, RenderContext, Resources, TargetInit,
    kurbo::{Affine, BezPath, Ellipse, Line, Rect, Shape, Stroke},
    peniko::{Color, Gradient},
};

use super::Canvas;

pub(super) struct Drawing {
    ctx: RenderContext,
    gain: [f32; 3],
}

impl Canvas<'_> {
    /// Paint directly onto the cached set's exposed pixels, leaving
    /// everything outside the moving shapes untouched.
    ///
    /// A frame too large to draw on keeps its set as it is.
    pub(super) fn draw(&mut self, height: f64, paint: impl FnOnce(&mut Drawing)) {
        let (Ok(w), Ok(h)) = (u16::try_from(self.width), u16::try_from(self.height)) else {
            return;
        };
        let Some(pixels) = PixmapMut::new(w, h, self.rgba) else {
            return;
        };
        let mut ctx = RenderContext::new(w, h);
        ctx.set_transform(Affine::scale_non_uniform(
            f64::from(w) / 960.,
            f64::from(h) / height,
        ));
        let mut drawing = Drawing {
            ctx,
            gain: self.gain.map(|g| g.powf(1. / 2.2)),
        };
        paint(&mut drawing);
        drawing.ctx.flush();
        drawing.ctx.render_with(
            pixels,
            &mut Resources::new(),
            RasterizerSettings {
                target_init: TargetInit::SrcOver,
                ..Default::default()
            },
        );
    }
}

impl Drawing {
    // The artwork's palette is in display RGB. Applying the display
    // gamma to the gain here is equivalent to exposing each solid fill.
    fn color(&self, rgb: u32) -> Color {
        let [_, r, g, b] = rgb.to_be_bytes();
        let [r, g, b] = [r, g, b].map(f32::from);
        let [red, green, blue] = self.gain;
        Color::new([
            (r * red / 255.).min(1.),
            (g * green / 255.).min(1.),
            (b * blue / 255.).min(1.),
            1.,
        ])
    }

    fn transformed(&mut self, transform: Affine, paint: impl FnOnce(&mut Self)) {
        let old = *self.ctx.transform();
        self.ctx.set_transform(old * transform);
        paint(self);
        self.ctx.set_transform(old);
    }

    pub fn at(&mut self, x: f64, y: f64, scale: f64, paint: impl FnOnce(&mut Self)) {
        self.transformed(Affine::translate((x, y)) * Affine::scale(scale), paint);
    }

    pub fn mirror(&mut self, paint: impl FnOnce(&mut Self)) {
        self.transformed(Affine::FLIP_X, paint);
    }

    pub fn rotate(&mut self, angle: f64, paint: impl FnOnce(&mut Self)) {
        self.transformed(Affine::rotate(angle), paint);
    }

    pub fn fade(&mut self, opacity: f32, paint: impl FnOnce(&mut Self)) {
        self.ctx.push_opacity_layer(opacity);
        paint(self);
        self.ctx.pop_layer();
    }

    pub fn gradient(&mut self, y: f64, bottom: f64, colors: [u32; 3]) {
        let stops = colors.map(|c| self.color(c));
        self.ctx
            .set_paint(Gradient::new_linear((0., y), (0., bottom)).with_stops(stops));
        self.ctx.fill_rect(&Rect::new(0., y, 960., bottom));
    }

    pub fn glow(&mut self, rgb: u32, x: f64, y: f64, r: f64, strength: f32) {
        let tint = self.color(rgb);
        self.ctx
            .set_paint(Gradient::new_radial((x, y), r as f32).with_stops([
                tint.with_alpha(strength),
                tint.with_alpha(strength * 0.32),
                tint.with_alpha(0.),
            ]));
        self.ctx.fill_rect(&Rect::new(x - r, y - r, x + r, y + r));
    }

    pub fn rect(&mut self, rgb: u32, x: f64, y: f64, w: f64, h: f64, r: f64) {
        self.ctx.set_paint(self.color(rgb));
        let rect = Rect::new(x, y, x + w, y + h);
        if r == 0. {
            self.ctx.fill_rect(&rect);
        } else {
            self.ctx.fill_path(&rect.to_rounded_rect(r).to_path(0.04));
        }
    }

    pub fn oval(&mut self, rgb: u32, x: f64, y: f64, rx: f64, ry: f64) {
        self.ctx.set_paint(self.color(rgb));
        self.ctx
            .fill_path(&Ellipse::new((x, y), (rx, ry), 0.).to_path(0.04));
    }

    pub fn dot(&mut self, rgb: u32, x: f64, y: f64, r: f64) {
        self.oval(rgb, x, y, r, r);
    }

    pub fn polygon(&mut self, rgb: u32, points: &[(f64, f64)]) {
        let mut path = BezPath::new();
        path.move_to(points[0]);
        for &point in &points[1..] {
            path.line_to(point);
        }
        path.close_path();
        self.ctx.set_paint(self.color(rgb));
        self.ctx.fill_path(&path);
    }

    #[expect(
        clippy::expect_used,
        reason = "outlines are written in the scenes, whose tests draw every one"
    )]
    pub fn path(&mut self, rgb: u32, d: &str) {
        self.ctx.set_paint(self.color(rgb));
        self.ctx
            .fill_path(&BezPath::from_svg(d).expect("set outline"));
    }

    #[expect(
        clippy::expect_used,
        reason = "outlines are written in the scenes, whose tests draw every one"
    )]
    pub fn stroke(&mut self, rgb: u32, width: f64, d: &str) {
        self.ctx.set_paint(self.color(rgb));
        self.ctx.set_stroke(Stroke::new(width));
        self.ctx
            .stroke_path(&BezPath::from_svg(d).expect("set stroke"));
    }

    pub fn line(&mut self, rgb: u32, width: f64, from: (f64, f64), to: (f64, f64)) {
        self.ctx.set_paint(self.color(rgb));
        self.ctx.set_stroke(Stroke::new(width));
        self.ctx.stroke_path(&Line::new(from, to).to_path(0.04));
    }

    pub fn spark(&mut self, rgb: u32, x: f64, y: f64, r: f64) {
        self.at(x, y, r / 10., |p| {
            p.path(rgb, "M0 -12 Q1 -1 9 0 Q1 1 0 12 Q-1 1 -9 0 Q-1 -1 0 -12Z");
        });
    }
}

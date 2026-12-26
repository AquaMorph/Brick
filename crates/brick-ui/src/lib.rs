//! What the tabs of Brick's window are drawn with: the themes (U1, U2, U8),
//! the scale of the interface (U10), the controls the tabs share, and how a
//! highlight slides from one to another (U12).

#[macro_use]
extern crate brick_i18n;

pub mod controls;
pub mod motion;
pub mod theme;
pub mod ui_scale;

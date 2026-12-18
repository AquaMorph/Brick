//! The Lighting tab and its dialog (LT1-LT12), keying the lights on the set
//! that `brick-lighting` sets.

mod dialog;
mod look;
mod tab;

pub use brick_lighting::*;
pub use tab::{DETAILS_WIDTHS, LANE_HEIGHTS, LightingTab, Remembered};

// Shared with the MOCO tab, whose keys fade as a light's do (MC4).
pub(crate) use look::{VALUE_HEIGHT, VALUE_WIDTH, fade_buttons, fade_label, field_line};
pub(crate) use tab::{KEY_SIZE, paint_key};

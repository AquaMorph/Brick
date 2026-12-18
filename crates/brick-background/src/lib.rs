//! Work done away from the window: small fixed worker pools for
//! independent, potentially large media jobs, and the priority captures
//! take over them (R15).

#[macro_use]
extern crate brick_i18n;

mod capture;
mod pool;

pub use capture::{CAPTURE_YIELD, ProcessingCapture, processing_capture, yield_to_captures};
pub use pool::{Pool, Request, guarded};

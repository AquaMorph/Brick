//! Safe access to the system calls that keep the display on and the computer
//! from sleeping when idle (F25). Sleep the user asks for is not prevented.
//!
//! This crate holds the unsafe code this needs (R4). The rest of Brick only
//! sees `Inhibitor`, which keeps the computer awake until it is dropped.
//! Linux needs no system calls, as the program asks the desktop over D-Bus.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "macos")]
pub use macos::Inhibitor;
#[cfg(target_os = "windows")]
pub use windows::Inhibitor;

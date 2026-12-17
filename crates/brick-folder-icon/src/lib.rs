//! Safe access to the file manager's folder icons, for the icon Brick gives
//! every project folder (P17): the operating system's own folder art, to
//! press Buddy into, and setting a folder's icon where that needs the
//! system's API.
//!
//! This crate holds the unsafe code this needs (R4). The rest of Brick only
//! sees the safe functions of each platform's module. Linux needs no system
//! calls, as its file managers read the icon from files and metadata the
//! program writes itself.
//!
//! Every pixel buffer here is `size` by `size` RGBA, row by row from the
//! top. Each function says whether its color is multiplied by its alpha.

#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "windows")]
pub mod windows;

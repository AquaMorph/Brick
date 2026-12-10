//! Draws the website's screenshots and icons (B22). Run by
//! `cargo xtask screenshots`:
//!
//! ```sh
//! cargo run --package brick --example screenshots --features screenshots -- <out> <icons> <work>
//! ```
//!
//! The screenshots are written to `<out>` as PNG files and the program's
//! icons to `<icons>` as SVG files, and the film the screenshots show is
//! staged in `<work>`, which is emptied first.

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [out, icons, work] = args.as_slice() else {
        eprintln!("usage: screenshots <out> <icons> <work>");
        return ExitCode::FAILURE;
    };
    let result = brick::icons::write(icons).and_then(|()| brick::screenshots::run(out, work));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

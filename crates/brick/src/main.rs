//! Brick, a stop motion animation program.

// Release builds open no console window beside the program on Windows (B7).
// Development builds keep it to show what the program prints.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() -> eframe::Result {
    brick::main()
}

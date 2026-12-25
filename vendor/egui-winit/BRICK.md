# Brick's input hook

This directory contains the published egui-winit 0.38.1 source and normalized
Cargo manifest from crates.io, used under the included MIT license. The
upstream archive has SHA-256
`a9521a24eb1fa605e4243e1275f9eaeb82759bef4b6ce9da0eecd371e5bd9390`.

Brick adds `KeyFilter` and `set_key_filter`, exports `key_from_key_code`,
and adds a filter call at the beginning of `State::on_keyboard_input` in
src/lib.rs. At this point winit still distinguishes the physical keypad from
the number row and the main Enter key. Consuming a press here also prevents
it from producing text. The filter belongs to the window's egui context.

When updating eframe, check whether its input events now preserve keypad
location. If so, move the filter to Brick and remove the Cargo patch from
both Cargo.toml and crates/brick/fuzz/Cargo.toml.
Otherwise reapply the hook to the matching egui-winit release.

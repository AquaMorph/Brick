# Brick's input hook

This directory contains the published egui-winit 0.38.0 source and normalized
Cargo manifest from crates.io, used under the included MIT license. The
upstream archive has SHA-256
`716ad746afba4b2d6ce5983692f33289f0b2d262fcf9a6ba08f10a420c0aa8bf`.

Brick adds `KeyFilter` and `set_key_filter`, exports `key_from_key_code`,
and adds a filter call at the beginning of `State::on_keyboard_input` in
src/lib.rs. At this point winit still distinguishes the physical keypad from
the number row and the main Enter key. Consuming a press here also prevents
it from producing text. The filter belongs to the window's egui context.

When updating eframe, check whether its input events now preserve keypad
location. If so, move the filter to Brick and remove the Cargo patch from
both Cargo.toml and crates/brick/fuzz/Cargo.toml.
Otherwise reapply the hook to the matching egui-winit release.

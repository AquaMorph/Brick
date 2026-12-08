//! Finds the Canon EDSDK installed by `cargo xtask edsdk` (R10, B2) and links
//! it. Without the SDK, the crate is built without it and only reports that
//! DSLR support is not available (R11).
//!
//! The SDK is looked up in `edsdk/<target_os>/` at the workspace root, or in
//! the directory named by `BRICK_EDSDK_DIR`, laid out as described in
//! `docs/edsdk.md`.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[path = "src/locate.rs"]
mod locate;

fn main() {
    println!("cargo::rustc-check-cfg=cfg(brick_edsdk)");
    println!("cargo::rerun-if-env-changed=BRICK_EDSDK_DIR");

    let os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    // Where the crate is as this runs, not where this script was compiled,
    // which can be another checkout sharing the target directory.
    let manifest_dir = env::var_os("CARGO_MANIFEST_DIR")
        .map_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")), PathBuf::from);
    let sdk = locate::sdk_dir(&manifest_dir, &os);

    let Some(libs) = locate::library_dir(&sdk, &os, &arch) else {
        // Cargo reruns a build script every build while a path it watches is
        // missing, so only this file is watched. `cargo xtask edsdk` touches
        // it after installing the SDK so the next build finds it.
        println!("cargo::rerun-if-changed=build.rs");
        return;
    };
    println!("cargo::rerun-if-changed={}", sdk.display());
    println!("cargo::rustc-cfg=brick_edsdk");
    // Read by the program's build script as DEP_EDSDK_DIR.
    println!("cargo::metadata=dir={}", libs.display());

    // The libraries themselves are named by `#[link]` in `src/sys.rs`.
    let kind = if os == "macos" { "framework" } else { "native" };
    println!("cargo::rustc-link-search={kind}={}", libs.display());
    // Lets this crate's tests find the library when they run. The program
    // does the same in its own build script.
    if os == "windows" {
        copy_dlls(&libs);
    } else {
        println!("cargo::rustc-link-arg=-Wl,-rpath,{}", libs.display());
    }
}

/// Windows looks for DLLs beside the program and on the `PATH`, so the SDK's
/// DLLs are copied, with the folders the EDSDK for RAW Develop keeps its RAW
/// engine in, to two places:
///
/// - `OUT_DIR/bin`, named as a library search path. Cargo puts the search
///   paths inside the target directory on the `PATH` of every program it
///   runs, so every test and `cargo run` finds the SDK wherever Cargo keeps
///   the program.
/// - `target/<profile>/`, beside the program, so it also runs when started
///   by hand.
fn copy_dlls(libs: &Path) {
    let Some(out_dir) = env::var_os("OUT_DIR").map(PathBuf::from) else {
        return;
    };
    let bin = out_dir.join("bin");
    copy_sdk_files(libs, &bin);
    println!("cargo::rustc-link-search=native={}", bin.display());
    if let Some(profile) = profile_dir(&out_dir) {
        copy_sdk_files(libs, profile);
    }
}

/// `target/<profile>/` for `out_dir`, which is
/// `<profile>/build/<package>-<hash>/out` or, in Cargo's newer layout,
/// `<profile>/build/<package>/<hash>/out`.
fn profile_dir(out_dir: &Path) -> Option<&Path> {
    out_dir
        .ancestors()
        .skip(2)
        .take(2)
        .find(|dir| dir.file_name().is_some_and(|name| name == "build"))?
        .parent()
}

/// Copies the DLLs in `from` to `to`, and every folder with what it holds.
fn copy_sdk_files(from: &Path, to: &Path) {
    let Ok(entries) = fs::read_dir(from) else {
        return;
    };
    let _ = fs::create_dir_all(to);
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            copy_tree(&path, &to.join(entry.file_name()));
        } else if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("dll"))
        {
            copy(&path, &to.join(entry.file_name()));
        }
    }
}

fn copy_tree(from: &Path, to: &Path) {
    let Ok(entries) = fs::read_dir(from) else {
        return;
    };
    let _ = fs::create_dir_all(to);
    for entry in entries.flatten() {
        let path = entry.path();
        let dest = to.join(entry.file_name());
        if path.is_dir() {
            copy_tree(&path, &dest);
        } else {
            copy(&path, &dest);
        }
    }
}

fn copy(from: &Path, to: &Path) {
    if let Err(e) = fs::copy(from, to) {
        println!("cargo::warning=could not copy {}: {e}", from.display());
    }
}

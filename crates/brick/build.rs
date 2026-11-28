//! Lets the program find the Canon EDSDK libraries when it runs, when Brick
//! is built with them (R10, R11). `brick-edsdk`'s build script reports where
//! it found them as `DEP_EDSDK_DIR`.
//!
//! On macOS it also embeds an `Info.plist` in the program, so the menu bar
//! names the application "Brick" rather than the executable's name when it
//! runs outside an app bundle.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=DEP_EDSDK_DIR");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        embed_info_plist();
    }
    let Some(sdk) = env::var_os("DEP_EDSDK_DIR").map(PathBuf::from) else {
        return;
    };
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        copy_dlls(&sdk);
    } else {
        // Development builds load the SDK from where it was installed.
        println!("cargo::rustc-link-arg=-Wl,-rpath,{}", sdk.display());
    }
}

/// macOS takes the application menu's title from the bundle name, which for
/// a program outside an app bundle is read from its `__info_plist` section and
/// otherwise falls back to the executable's name, `brick`.
fn embed_info_plist() {
    let Some(out_dir) = env::var_os("OUT_DIR").map(PathBuf::from) else {
        return;
    };
    let version = env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>Brick</string>
    <key>CFBundleDisplayName</key>
    <string>Brick</string>
    <key>CFBundleIdentifier</key>
    <string>com.aquamorph.brick</string>
    <key>CFBundleExecutable</key>
    <string>brick</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>{version}</string>
    <key>CFBundleVersion</key>
    <string>{version}</string>
    <key>NSCameraUsageDescription</key>
    <string>Brick captures stop motion frames from your camera.</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
"#
    );
    let path = out_dir.join("Info.plist");
    if let Err(e) = fs::write(&path, plist) {
        println!("cargo::warning=could not write {}: {e}", path.display());
        return;
    }
    println!(
        "cargo::rustc-link-arg-bins=-Wl,-sectcreate,__TEXT,__info_plist,{}",
        path.display()
    );
}

/// Windows looks for DLLs beside the program, so the SDK's DLLs are copied
/// into the build's output directory and beside the test programs.
fn copy_dlls(sdk: &Path) {
    let Some(out_dir) = env::var_os("OUT_DIR").map(PathBuf::from) else {
        return;
    };
    // OUT_DIR is <target>/<profile>/build/<package>/out.
    let Some(profile) = out_dir.ancestors().nth(3) else {
        return;
    };
    let Ok(entries) = fs::read_dir(sdk) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("dll"))
        {
            continue;
        }
        for dir in [profile.to_owned(), profile.join("deps")] {
            if let Some(name) = path.file_name() {
                let _ = fs::create_dir_all(&dir);
                if let Err(e) = fs::copy(&path, dir.join(name)) {
                    println!("cargo::warning=could not copy {}: {e}", path.display());
                }
            }
        }
    }
}

//! Lets the program find the Canon EDSDK libraries when it runs, when Brick
//! is built with them (R10, R11). `brick-edsdk`'s build script reports where
//! it found them as `DEP_EDSDK_DIR`.
//!
//! On macOS it also embeds an `Info.plist` in the program, so the menu bar
//! names the application "Brick" rather than the executable's name when it
//! runs outside an app bundle.
//!
//! In a git clone it also refuses to build until the `commit-msg` hook is
//! turned on (B11).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    require_hooks();
    println!("cargo::rerun-if-env-changed=DEP_EDSDK_DIR");
    println!("cargo::rerun-if-env-changed=BRICK_EDSDK_RPATH");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        embed_info_plist();
    }
    let Some(sdk) = env::var_os("DEP_EDSDK_DIR").map(PathBuf::from) else {
        return;
    };
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        copy_dlls(&sdk);
    } else {
        // Development builds load the SDK from where it was installed. Linux
        // packages ship it beside the program and set `BRICK_EDSDK_RPATH` to
        // find it there instead (`cargo xtask package`).
        let rpath = env::var("BRICK_EDSDK_RPATH").unwrap_or_else(|_| sdk.display().to_string());
        println!("cargo::rustc-link-arg=-Wl,-rpath,{rpath}");
    }
}

/// macOS takes the application menu's title from the bundle name, which for
/// a program outside an app bundle is read from its `__info_plist` section and
/// otherwise falls back to the executable's name, `brick`. The same template
/// is the app bundle's `Info.plist` (`cargo xtask package`).
fn embed_info_plist() {
    let Some(out_dir) = env::var_os("OUT_DIR").map(PathBuf::from) else {
        return;
    };
    let template = Path::new(env!("CARGO_MANIFEST_DIR")).join("macos/Info.plist");
    println!("cargo::rerun-if-changed={}", template.display());
    println!("cargo::rerun-if-env-changed=MACOSX_DEPLOYMENT_TARGET");
    let plist = match fs::read_to_string(&template) {
        Ok(template) => template
            .replace(
                "$VERSION",
                &env::var("CARGO_PKG_VERSION").unwrap_or_default(),
            )
            .replace(
                "$MINIMUM_SYSTEM_VERSION",
                &env::var("MACOSX_DEPLOYMENT_TARGET").unwrap_or_else(|_| "11.0".into()),
            ),
        Err(e) => {
            println!("cargo::warning=could not read {}: {e}", template.display());
            return;
        }
    };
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

/// Fails the build in a git clone whose `commit-msg` hook is not turned on, so
/// no commit skips the checks in `docs/commits.md` (B11). Builds outside a
/// clone, such as from a source archive, and CI (B3), which commits nothing,
/// are not checked.
fn require_hooks() {
    println!("cargo::rerun-if-env-changed=CI");
    if env::var_os("CI").is_some_and(|ci| !ci.is_empty() && ci != "false") {
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    // `.git` is a directory in a clone and a file in a linked worktree.
    if !root.join(".git").exists() {
        return;
    }
    let git = |args: &[&str]| {
        Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(args)
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
    };
    // The hooks path is kept in the config shared by every worktree.
    if let Some(common) = git(&["rev-parse", "--path-format=absolute", "--git-common-dir"]) {
        println!("cargo::rerun-if-changed={common}/config");
    }
    let hooks = git(&["config", "--get", "core.hooksPath"]).unwrap_or_default();
    let expected = root.join(".githooks");
    let on = !hooks.is_empty()
        && fs::canonicalize(root.join(&hooks)).ok() == fs::canonicalize(&expected).ok();
    if !on {
        println!(
            "cargo::error=the git hooks in .githooks/ are not turned on for this clone, so \
             commit messages are not checked (docs/commits.md, B11). Run `cargo xtask hooks` \
             and build again."
        );
    }
}

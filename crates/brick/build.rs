//! Lets the program find the Canon EDSDK libraries when it runs, when Brick
//! is built with them (R10, R11). `brick-edsdk`'s build script reports where
//! it found them as `DEP_EDSDK_DIR`.
//!
//! On macOS it also embeds an `Info.plist` in the program, so the menu bar
//! names the application "Brick" rather than the executable's name when it
//! runs outside an app bundle.
//!
//! In a git clone it also refuses to build until the `commit-msg` and
//! `pre-commit` hooks are turned on (B11, B13).
//!
//! It also draws the window's icon (U7), so the program does not spend its
//! start drawing it.
//!
//! Development builds also learn the commit they were built from and when
//! they were built (B16).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

// The program draws Buddy alone with it too, which the window's icon does
// not.
#[allow(dead_code)]
#[path = "src/icon.rs"]
mod icon;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    draw_icon();
    stamp_build();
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

/// Writes the window's icon to `OUT_DIR` as `icon::SIZE` by `icon::SIZE`
/// RGBA pixels, which the program includes.
fn draw_icon() {
    println!("cargo::rerun-if-changed=src/icon.rs");
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let path = out_dir.join("icon.rgba");
    if let Err(e) = fs::write(&path, icon::rgba(icon::SIZE)) {
        panic!("could not write {}: {e}", path.display());
    }
}

/// Sets `BRICK_COMMIT` to the short hash of the commit a development build
/// is built from, and `BRICK_BUILT` to when it was built, in UTC (B16).
/// Release builds set both empty, and so does a build outside a git clone
/// for the commit. `SOURCE_DATE_EPOCH` stands in for the time when it is set.
fn stamp_build() {
    println!("cargo::rerun-if-env-changed=SOURCE_DATE_EPOCH");
    let development = env::var_os("CARGO_CFG_DEBUG_ASSERTIONS").is_some();
    let (commit, built) = if development {
        (commit(), built())
    } else {
        (String::new(), String::new())
    };
    println!("cargo::rustc-env=BRICK_COMMIT={commit}");
    println!("cargo::rustc-env=BRICK_BUILT={built}");
}

/// The short hash of the commit checked out, or nothing outside a git clone.
/// The stamp is taken again when another commit is checked out or made, and
/// when the program's sources change, so the time is that of the build.
fn commit() -> String {
    println!("cargo::rerun-if-changed=src");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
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
    let Some(commit) = git(&["rev-parse", "--short", "HEAD"]) else {
        return String::new();
    };
    // HEAD names the branch, whose ref moves with each commit, loose or
    // packed. A linked worktree keeps its own HEAD and shares the refs.
    let mut watched = vec!["HEAD".to_owned(), "packed-refs".to_owned()];
    watched.extend(git(&["symbolic-ref", "-q", "HEAD"]));
    for path in watched {
        if let Some(path) = git(&["rev-parse", "--path-format=absolute", "--git-path", &path]) {
            println!("cargo::rerun-if-changed={path}");
        }
    }
    commit
}

/// When the build is made, as `YYYY-MM-DD HH:MM:SS UTC`.
fn built() -> String {
    let seconds = env::var("SOURCE_DATE_EPOCH")
        .ok()
        .and_then(|epoch| epoch.trim().parse().ok())
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_secs())
        });
    utc(seconds)
}

/// Formats seconds since the Unix epoch as a UTC date and time.
fn utc(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let time = seconds % 86_400;
    // Howard Hinnant's days_from_civil, inverted.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} UTC",
        time / 3_600,
        time / 60 % 60,
        time % 60
    )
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
/// into the build's output directory and beside the test programs, with the
/// folders the EDSDK for RAW Develop keeps its RAW engine in.
fn copy_dlls(sdk: &Path) {
    let Some(out_dir) = env::var_os("OUT_DIR").map(PathBuf::from) else {
        return;
    };
    // OUT_DIR is <target>/<profile>/build/<package>/out.
    let Some(profile) = out_dir.ancestors().nth(3) else {
        return;
    };
    for dir in [profile.to_owned(), profile.join("deps")] {
        copy_sdk_files(sdk, &dir);
    }
}

/// Copies the DLLs in `from` to `to`, and every folder with what it holds.
fn copy_sdk_files(from: &Path, to: &Path) {
    let Ok(entries) = fs::read_dir(from) else {
        return;
    };
    let _ = fs::create_dir_all(to);
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            copy_tree(&path, &to.join(&name));
        } else if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("dll"))
            && let Err(e) = fs::copy(&path, to.join(&name))
        {
            println!("cargo::warning=could not copy {}: {e}", path.display());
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
        } else if let Err(e) = fs::copy(&path, &dest) {
            println!("cargo::warning=could not copy {}: {e}", path.display());
        }
    }
}

/// The hooks in `.githooks/` a clone must run: `commit-msg` checks the
/// message (B11) and `pre-commit` checks the
/// spelling of what is committed (B13).
const HOOKS: [&str; 2] = ["commit-msg", "pre-commit"];

/// Fails the build in a git clone whose hooks (`HOOKS`) are not turned on, so
/// no commit skips their checks (B11, B13). Builds outside a clone, such as
/// from a source archive, and CI (B3), which commits nothing, are not checked.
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
             commit messages (B11) and spelling (B13) are not checked. Run \
             `cargo xtask hooks` and build again."
        );
        return;
    }
    for hook in HOOKS {
        let path = expected.join(hook);
        println!("cargo::rerun-if-changed={}", path.display());
        if !runnable(&path) {
            println!(
                "cargo::error=the `{hook}` hook in .githooks/ is missing or cannot be run, so \
                 commits are not checked (B11, B13). Restore it with `git checkout -- \
                 .githooks/{hook}` and build again."
            );
        }
    }
}

/// Whether git can run the hook at `path`: a file, executable on Unix.
fn runnable(path: &Path) -> bool {
    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        metadata.is_file()
    }
}

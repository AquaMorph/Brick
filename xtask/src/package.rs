//! Builds the installers for the platform it runs on (R1, B5), written to
//! `dist/`. Linux gets a deb, an rpm, an AppImage, and a Flatpak
//! (`package/linux.rs`) and
//! Windows an MSI (`package/windows.rs`). On macOS it is a DMG holding
//! `Brick.app`:
//!
//! ```text
//! Brick.app/Contents/
//! ├── Info.plist             crates/brick/macos/Info.plist
//! ├── MacOS/brick
//! ├── Frameworks/
//! │   └── EDSDK.framework    only when built with the EDSDK (R11)
//! └── Resources/
//!     ├── Brick.icns         the icon, drawn by `package/icns.rs` (U7)
//!     ├── LICENSE
//!     └── EDSDK-readme.txt   Canon's notice, only with the EDSDK
//! ```
//!
//! The app is signed with `BRICK_CODESIGN_IDENTITY`, or ad hoc without it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::edsdk::workspace_root;

mod icns;
mod linux;
mod windows;

// The installers draw the icon (U7) with it: the Windows `.ico` and the
// macOS `.icns`. The program also draws Buddy alone with it, which they do
// not.
#[allow(dead_code)]
#[path = "../../crates/brick/src/icon.rs"]
mod icon;

/// Oldest macOS the app runs on. The program is built for it and the app
/// bundle declares it.
const MACOS_MINIMUM: &str = "11.0";

/// Builds the installers for this platform. On Linux `formats` picks some of
/// `deb`, `rpm`, `appimage`, and `flatpak` instead of all of them.
pub fn run(formats: &[&str]) -> Result<(), String> {
    match std::env::consts::OS {
        "linux" => linux::run(formats),
        "windows" => windows::run(formats),
        "macos" if formats.is_empty() => macos(),
        "macos" => Err("macOS is only packaged as a DMG; it takes no formats".into()),
        os => Err(format!("packaging for {os} is not supported yet")),
    }
}

fn macos() -> Result<(), String> {
    let root = workspace_root();
    let version = env!("CARGO_PKG_VERSION");
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        arch => arch,
    };

    eprintln!("building brick (release)");
    run_command(
        release_build(&root)?
            .env("MACOSX_DEPLOYMENT_TARGET", MACOS_MINIMUM)
            .current_dir(&root),
    )?;
    let program = target_dir(&root)?.join("release/brick");

    let staging = root.join("dist/macos");
    remove_dir(&staging)?;
    let app = staging.join("Brick.app");
    let contents = app.join("Contents");
    let resources = contents.join("Resources");
    for dir in [contents.join("MacOS"), resources.clone()] {
        create_dir(&dir)?;
    }

    let executable = contents.join("MacOS/brick");
    copy(&program, &executable)?;
    let template = root.join("crates/brick/macos/Info.plist");
    let plist = fs::read_to_string(&template)
        .map_err(|e| format!("cannot read {}: {e}", template.display()))?
        .replace("$VERSION", version)
        .replace("$MINIMUM_SYSTEM_VERSION", MACOS_MINIMUM);
    write(&contents.join("Info.plist"), plist.as_bytes())?;
    write(&contents.join("PkgInfo"), b"APPL????")?;
    copy(&root.join("LICENSE"), &resources.join("LICENSE"))?;
    let iconset = staging.join("Brick.iconset");
    icns::write_iconset(&iconset)?;
    run_command(
        Command::new("iconutil")
            .args(["--convert", "icns", "--output"])
            .arg(resources.join("Brick.icns"))
            .arg(&iconset),
    )?;
    remove_dir(&iconset)?;

    let edsdk = linked_edsdk(&executable)?;
    if let Some(framework) = &edsdk {
        eprintln!("bundling {}", framework.display());
        let frameworks = contents.join("Frameworks");
        create_dir(&frameworks)?;
        // ditto keeps the framework's symlinks intact.
        run_command(
            Command::new("ditto")
                .arg(framework)
                .arg(frameworks.join("EDSDK.framework")),
        )?;
        let notice = root.join("edsdk/readme.txt");
        if notice.exists() {
            copy(&notice, &resources.join("EDSDK-readme.txt"))?;
        }
        // Development builds find the SDK where it was installed. The app
        // finds it in its own Frameworks folder instead.
        for rpath in rpaths(&executable)? {
            if !rpath.starts_with('@') {
                run_command(
                    Command::new("install_name_tool")
                        .args(["-delete_rpath", &rpath])
                        .arg(&executable),
                )?;
            }
        }
        run_command(
            Command::new("install_name_tool")
                .args(["-add_rpath", "@executable_path/../Frameworks"])
                .arg(&executable),
        )?;
    } else {
        eprintln!("the EDSDK is not installed; packaging without DSLR support (R11)");
    }

    sign(&app)?;

    // The disk image shows the app beside a link to Applications to drag it
    // onto.
    run_command(
        Command::new("ln")
            .args(["-s", "/Applications"])
            .arg(staging.join("Applications")),
    )?;
    let dmg = root.join(format!("dist/Brick-{version}-macos-{arch}.dmg"));
    eprintln!("writing {}", dmg.display());
    run_command(
        Command::new("hdiutil")
            .args(["create", "-volname", "Brick", "-fs", "HFS+"])
            .args(["-format", "UDZO", "-ov", "-srcfolder"])
            .arg(&staging)
            .arg(&dmg),
    )?;
    eprintln!("packaged {}", dmg.display());
    Ok(())
}

/// Signs the app with `BRICK_CODESIGN_IDENTITY`, or ad hoc without it, which
/// Apple silicon requires before the program runs at all. Changing the
/// program's rpath has invalidated the signature the linker gave it.
fn sign(app: &Path) -> Result<(), String> {
    let identity = std::env::var("BRICK_CODESIGN_IDENTITY").unwrap_or_else(|_| "-".into());
    let mut codesign = Command::new("codesign");
    codesign.args(["--force", "--sign", &identity]);
    if identity != "-" {
        codesign.args(["--timestamp", "--options", "runtime"]);
        codesign
            .arg("--entitlements")
            .arg(workspace_root().join("crates/brick/macos/Brick.entitlements"));
    }
    let frameworks = app.join("Contents/Frameworks");
    if frameworks.exists() {
        // A hardened program only loads libraries signed by its own team, and
        // Canon's own seal on the framework does not match the bundles it
        // ships inside it, so the framework is always signed again.
        let mut framework = Command::new("codesign");
        framework.args(["--force", "--sign", &identity]);
        if identity != "-" {
            framework.arg("--timestamp");
        }
        run_command(framework.arg(frameworks.join("EDSDK.framework")))?;
    }
    run_command(codesign.arg(app))?;
    run_command(
        Command::new("codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(app),
    )
}

/// The EDSDK framework the program was linked against, if any, found from
/// the program's rpaths (`crates/brick-edsdk/build.rs`).
fn linked_edsdk(program: &Path) -> Result<Option<PathBuf>, String> {
    let libraries = output(Command::new("otool").arg("-L").arg(program))?;
    if !libraries.contains("EDSDK.framework") {
        return Ok(None);
    }
    for rpath in rpaths(program)? {
        let framework = Path::new(&rpath).join("EDSDK.framework");
        if framework.exists() {
            return Ok(Some(framework));
        }
    }
    Err("the program links the EDSDK but it was not found on its rpath".into())
}

/// The program's `LC_RPATH` entries.
fn rpaths(program: &Path) -> Result<Vec<String>, String> {
    let commands = output(Command::new("otool").arg("-l").arg(program))?;
    Ok(parse_rpaths(&commands))
}

/// Reads the `LC_RPATH` entries from `otool -l` output.
fn parse_rpaths(load_commands: &str) -> Vec<String> {
    let mut rpaths = Vec::new();
    let mut in_rpath = false;
    for line in load_commands.lines().map(str::trim) {
        if line.starts_with("cmd ") {
            in_rpath = line == "cmd LC_RPATH";
        } else if in_rpath && let Some(path) = line.strip_prefix("path ") {
            // `path /some/dir (offset 12)`
            let path = path.rsplit_once(" (offset").map_or(path, |(path, _)| path);
            rpaths.push(path.to_owned());
        }
    }
    rpaths
}

/// `cargo auditable build` of the program in release, which embeds the list
/// of crates it was built from in the program, so a scanner such as
/// `cargo audit bin` can check an installed copy for advisories (B27).
fn release_build(root: &Path) -> Result<Command, String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let found = Command::new(&cargo)
        .args(["auditable", "--version"])
        .current_dir(root)
        .output()
        .is_ok_and(|output| output.status.success());
    if !found {
        return Err("packaging needs cargo-auditable (B27): install it with \
             `cargo install cargo-auditable --locked`"
            .into());
    }
    let mut command = Command::new(cargo);
    command
        .args([
            "auditable",
            "build",
            "--release",
            "--locked",
            "--package",
            "brick",
        ])
        .current_dir(root);
    Ok(command)
}

fn target_dir(root: &Path) -> Result<PathBuf, String> {
    let metadata = output(
        Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
            .args(["metadata", "--format-version", "1", "--no-deps"])
            .current_dir(root),
    )?;
    let metadata: serde_json::Value =
        serde_json::from_str(&metadata).map_err(|e| format!("cannot read cargo metadata: {e}"))?;
    metadata["target_directory"]
        .as_str()
        .map(PathBuf::from)
        .ok_or_else(|| "cargo metadata has no target directory".into())
}

fn run_command(command: &mut Command) -> Result<(), String> {
    let status = command
        .status()
        .map_err(|e| format!("cannot run {:?}: {e}", command.get_program()))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{:?} failed ({status})", command.get_program()))
    }
}

fn output(command: &mut Command) -> Result<String, String> {
    let output = command
        .output()
        .map_err(|e| format!("cannot run {:?}: {e}", command.get_program()))?;
    if !output.status.success() {
        return Err(format!(
            "{:?} failed ({}): {}",
            command.get_program(),
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    String::from_utf8(output.stdout).map_err(|e| format!("{e}"))
}

fn remove_dir(dir: &Path) -> Result<(), String> {
    match fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("cannot remove {}: {e}", dir.display()))
        }
        _ => Ok(()),
    }
}

fn create_dir(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    fs::copy(from, to)
        .map(drop)
        .map_err(|e| format!("cannot copy {} to {}: {e}", from.display(), to.display()))
}

fn write(path: &Path, contents: &[u8]) -> Result<(), String> {
    fs::write(path, contents).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_rpaths_from_load_commands() {
        let commands = "\
Load command 12
          cmd LC_LOAD_DYLIB
      cmdsize 80
         name @rpath/EDSDK.framework/Versions/A/EDSDK (offset 24)
Load command 13
          cmd LC_RPATH
      cmdsize 64
         path /Users/me/brick dir/edsdk/macos (offset 12)
Load command 14
          cmd LC_RPATH
      cmdsize 48
         path @executable_path/../Frameworks (offset 12)
";
        assert_eq!(
            parse_rpaths(commands),
            [
                "/Users/me/brick dir/edsdk/macos",
                "@executable_path/../Frameworks"
            ]
        );
    }
}

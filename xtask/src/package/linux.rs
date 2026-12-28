//! Builds the Linux packages (R1, B6): a deb, an rpm, an AppImage, and a
//! Flatpak bundle, written to `dist/`. All of them hold the same files, under
//! `/usr`, or `/app` in the Flatpak:
//!
//! ```text
//! usr/
//! ├── bin/brick
//! ├── lib/brick/libEDSDK.so          only when built with the EDSDK (R11)
//! └── share/
//!     ├── applications/com.aquamorph.brick.desktop
//!     ├── icons/hicolor/scalable/apps/com.aquamorph.brick.svg
//!     └── doc/brick/
//!         ├── copyright              the MIT license (R5)
//!         └── EDSDK-readme.txt       Canon's notice, only with the EDSDK
//! ```
//!
//! The program finds the EDSDK through its rpath, `$ORIGIN/../lib/brick`, so
//! the same build works installed in `/usr`, inside the AppImage, and in the
//! Flatpak's `/app`.
//!
//! Each format needs its own tool: `dpkg-deb` and `dpkg-shlibdeps` (dpkg-dev)
//! for the deb, `rpmbuild` for the rpm, `appimagetool` for the AppImage, and
//! `flatpak`, with the Freedesktop runtime installed, for the Flatpak.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{copy, create_dir, output, run_command, target_dir, write};
use crate::edsdk::workspace_root;
use crate::repo::remove_dir;

/// The application ID, which names the desktop entry and icon. The program
/// uses it as its window's app ID so the desktop matches them up.
const ID: &str = "com.aquamorph.brick";
const SUMMARY: &str = "Stop motion animation for DSLRs and webcams";
const DESCRIPTION: &str = "Brick is a stop motion animation program. It captures frames from \
Canon DSLRs and webcams, with live view, onion skinning, and playback at the project frame rate.";
const HOMEPAGE: &str = "https://github.com/AquaMorph/Brick";
/// Where the packages install the EDSDK library, relative to the prefix
/// (`/usr`, or `/app` in the Flatpak).
const LIBRARY_DIR: &str = "lib/brick";
/// The program's rpath when it is built for a package.
const RPATH: &str = "$ORIGIN/../lib/brick";

/// Libraries the program loads while it runs rather than linking them, so
/// package tools cannot find them on their own. Each is a deb package and the
/// soname an rpm requires.
const REQUIRED: [(&str, &str); 1] = [("libxkbcommon0", "libxkbcommon.so.0")];
/// The program draws with Vulkan, or with OpenGL through EGL without it.
const GRAPHICS: [(&str, &str); 2] = [("libvulkan1", "libvulkan.so.1"), ("libegl1", "libEGL.so.1")];
/// Wayland and X11 each need some of these, and the file dialogs need a
/// desktop portal.
const RECOMMENDED: [(&str, &str); 7] = [
    ("libwayland-client0", "libwayland-client.so.0"),
    ("libx11-6", "libX11.so.6"),
    ("libx11-xcb1", "libX11-xcb.so.1"),
    ("libxcursor1", "libXcursor.so.1"),
    ("libxi6", "libXi.so.6"),
    ("libxrandr2", "libXrandr.so.2"),
    ("libxkbcommon-x11-0", "libxkbcommon-x11.so.0"),
];
const PORTAL: &str = "xdg-desktop-portal";

/// The Flatpak runtime, which holds every library above. Its C library is
/// newer than the oldest one the program is built against.
const FLATPAK_RUNTIME: &str = "org.freedesktop.Platform";
const FLATPAK_RUNTIME_VERSION: &str = "25.08";
/// The branch the bundle installs as.
const FLATPAK_BRANCH: &str = "stable";
/// Where installing the bundle finds the runtime when it is missing.
const FLATPAK_RUNTIME_REPO: &str = "https://dl.flathub.org/repo/flathub.flatpakrepo";
/// What the Flatpak's sandbox lets the program reach. Cameras are V4L2 and
/// USB devices that come and go (C6), as are DMX interfaces (LT3), projects
/// and exports can be anywhere the user picks, including removable drives,
/// the program draws with the GPU, and a shot's audio plays through the
/// sound server (AU8). The network is only for the lights the user sets up:
/// a Home Assistant server and Art-Net or sACN (R12, LT3, LT4). BlueZ is for
/// controller pads over Bluetooth (CL5).
const FLATPAK_PERMISSIONS: [&str; 8] = [
    "--share=ipc",
    "--share=network",
    "--socket=wayland",
    "--socket=fallback-x11",
    "--socket=pulseaudio",
    "--device=all",
    "--filesystem=host",
    "--system-talk-name=org.bluez",
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Format {
    Deb,
    Rpm,
    AppImage,
    Flatpak,
}

impl Format {
    const ALL: [Format; 4] = [Format::Deb, Format::Rpm, Format::AppImage, Format::Flatpak];

    fn parse(name: &str) -> Result<Format, String> {
        match name {
            "deb" => Ok(Format::Deb),
            "rpm" => Ok(Format::Rpm),
            "appimage" => Ok(Format::AppImage),
            "flatpak" => Ok(Format::Flatpak),
            _ => Err(format!(
                "unknown package format {name:?}; expected deb, rpm, appimage, or flatpak"
            )),
        }
    }

    /// The programs this format is built with, and where to get them.
    fn tools(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Format::Deb => &[("dpkg-deb", "dpkg"), ("dpkg-shlibdeps", "dpkg-dev")],
            Format::Rpm => &[("rpmbuild", "rpm or rpm-build")],
            Format::AppImage => &[(
                "appimagetool",
                "https://github.com/AppImage/appimagetool/releases",
            )],
            Format::Flatpak => &[("flatpak", "flatpak")],
        }
    }
}

/// What every format packages.
struct Build {
    version: String,
    program: PathBuf,
    /// `libEDSDK.so`, when the program was built with it.
    edsdk: Option<PathBuf>,
    /// `dist/`.
    dist: PathBuf,
    /// `dist/linux/`, where the packages are put together.
    staging: PathBuf,
}

/// Builds the packages named by `formats`, or all of them.
pub fn run(formats: &[&str]) -> Result<(), String> {
    let formats = if formats.is_empty() {
        Format::ALL.to_vec()
    } else {
        formats
            .iter()
            .map(|name| Format::parse(name))
            .collect::<Result<_, _>>()?
    };
    let mut missing: Vec<String> = Vec::new();
    for (tool, source) in std::iter::once(&("readelf", "binutils"))
        .chain(formats.iter().flat_map(|format| format.tools()))
    {
        if find_program(tool).is_none() {
            missing.push(format!("{tool} ({source})"));
        }
    }
    if !missing.is_empty() {
        return Err(format!(
            "packaging needs these programs on the PATH: {}",
            missing.join(", ")
        ));
    }

    let root = workspace_root();
    eprintln!("building brick (release)");
    run_command(
        super::release_build(&root)?
            .env("BRICK_EDSDK_RPATH", RPATH)
            .env("CARGO_PROFILE_RELEASE_STRIP", "symbols")
            .current_dir(&root),
    )?;
    let program = target_dir(&root)?.join("release/brick");
    let edsdk = linked_edsdk(&program)?;
    if edsdk.is_none() {
        eprintln!("the EDSDK is not installed; packaging without DSLR support (R11)");
    }

    let build = Build {
        version: package_version(env!("CARGO_PKG_VERSION")),
        program,
        edsdk,
        dist: root.join("dist"),
        staging: root.join("dist/linux"),
    };
    remove_dir(&build.staging)?;
    for format in formats {
        let package = match format {
            Format::Deb => deb(&build)?,
            Format::Rpm => rpm(&build)?,
            Format::AppImage => appimage(&build)?,
            Format::Flatpak => flatpak(&build)?,
        };
        eprintln!("packaged {}", package.display());
    }
    Ok(())
}

/// Debian and rpm both sort `~` before anything, so a pre-release such as
/// `1.0.0-beta.1` comes before `1.0.0`. Neither allows `-` in a version.
fn package_version(version: &str) -> String {
    version.replace('-', "~")
}

/// Puts the packaged files under `root`, in `prefix`, the directory under it
/// that becomes `/usr` (see the module documentation).
fn install(build: &Build, root: &Path, prefix: &str) -> Result<(), String> {
    let prefix = root.join(prefix);
    let assets = workspace_root().join("crates/brick/linux");
    let doc = prefix.join("share/doc/brick");
    install_file(&build.program, &prefix.join("bin/brick"), 0o755)?;
    install_file(
        &assets.join(format!("{ID}.desktop")),
        &prefix.join(format!("share/applications/{ID}.desktop")),
        0o644,
    )?;
    install_file(
        &assets.join(format!("{ID}.svg")),
        &prefix.join(format!("share/icons/hicolor/scalable/apps/{ID}.svg")),
        0o644,
    )?;
    install_file(
        &workspace_root().join("LICENSE"),
        &doc.join("copyright"),
        0o644,
    )?;
    if let Some(library) = &build.edsdk {
        install_file(
            library,
            &prefix.join(LIBRARY_DIR).join("libEDSDK.so"),
            0o644,
        )?;
        let notice = workspace_root().join("edsdk/readme.txt");
        if notice.exists() {
            install_file(&notice, &doc.join("EDSDK-readme.txt"), 0o644)?;
        }
    }
    // Directories are created with the user's umask, which packages must not
    // inherit.
    for dir in directories(root)? {
        set_mode(&dir, 0o755)?;
    }
    Ok(())
}

fn deb(build: &Build) -> Result<PathBuf, String> {
    let root = build.staging.join("deb");
    install(build, &root, "usr")?;
    let library_dir = root.join("usr").join(LIBRARY_DIR);
    let arch = deb_arch(std::env::consts::ARCH);

    // dpkg-shlibdeps works out the versions of the C libraries the program
    // needs. It insists on running beside a debian/control file.
    let work = build.staging.join("shlibdeps");
    create_dir(&work.join("debian"))?;
    write(
        &work.join("debian/control"),
        b"Source: brick\n\nPackage: brick\nArchitecture: any\n",
    )?;
    let mut shlibdeps = Command::new("dpkg-shlibdeps");
    shlibdeps
        .args(["-O", "--ignore-missing-info"])
        .arg(format!("-l{}", library_dir.display()))
        .arg(format!("-e{}", root.join("usr/bin/brick").display()));
    if build.edsdk.is_some() {
        shlibdeps.arg(format!("-e{}", library_dir.join("libEDSDK.so").display()));
    }
    let shlibs = parse_substvar(&output(shlibdeps.current_dir(&work))?, "shlibs:Depends");

    let control = deb_control(
        &build.version,
        arch,
        installed_size(&root)?,
        shlibs.as_deref(),
    );
    let debian = root.join("DEBIAN");
    create_dir(&debian)?;
    set_mode(&debian, 0o755)?;
    write(&debian.join("control"), control.as_bytes())?;

    let package = build
        .dist
        .join(format!("brick_{}_{arch}.deb", build.version));
    eprintln!("writing {}", package.display());
    run_command(
        Command::new("dpkg-deb")
            .args(["--build", "--root-owner-group"])
            .arg(&root)
            .arg(&package),
    )?;
    Ok(package)
}

/// The deb control file. `shlibs` is what dpkg-shlibdeps found the program
/// needs.
fn deb_control(version: &str, arch: &str, installed_kib: u64, shlibs: Option<&str>) -> String {
    let mut depends: Vec<String> = shlibs.map(str::to_owned).into_iter().collect();
    depends.extend(REQUIRED.iter().map(|(package, _)| package.to_string()));
    depends.push(
        GRAPHICS
            .iter()
            .map(|(package, _)| *package)
            .collect::<Vec<_>>()
            .join(" | "),
    );
    let mut recommends: Vec<&str> = RECOMMENDED.iter().map(|(package, _)| *package).collect();
    recommends.push(PORTAL);
    let authors = env!("CARGO_PKG_AUTHORS").replace(':', ", ");
    format!(
        "Package: brick\n\
         Version: {version}\n\
         Architecture: {arch}\n\
         Maintainer: {authors}\n\
         Installed-Size: {installed_kib}\n\
         Depends: {}\n\
         Recommends: {}\n\
         Section: graphics\n\
         Priority: optional\n\
         Homepage: {HOMEPAGE}\n\
         Description: {SUMMARY}\n \
         {DESCRIPTION}\n",
        depends.join(", "),
        recommends.join(", "),
    )
}

/// Debian's name for an architecture.
fn deb_arch(arch: &str) -> &str {
    match arch {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        "arm" => "armhf",
        "x86" => "i386",
        arch => arch,
    }
}

/// Reads a variable from dpkg-shlibdeps' output (`shlibs:Depends=libc6 ...`).
fn parse_substvar(output: &str, name: &str) -> Option<String> {
    output
        .lines()
        .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn rpm(build: &Build) -> Result<PathBuf, String> {
    let rpm = build.staging.join("rpm");
    let root = rpm.join("root");
    install(build, &root, "usr")?;
    let files = files(&root)?;
    let spec_path = rpm.join("brick.spec");
    write(
        &spec_path,
        rpm_spec(&build.version, &files, build.edsdk.is_some()).as_bytes(),
    )?;

    eprintln!("writing the rpm to {}", build.dist.display());
    let define = |name: &str, value: &Path| format!("{name} {}", value.display());
    run_command(
        Command::new("rpmbuild")
            .arg("-bb")
            .arg("--define")
            .arg(define("_topdir", &rpm.join("build")))
            .arg("--define")
            .arg(define("_rpmdir", &build.dist))
            .arg("--define")
            .arg("_rpmfilename %%{NAME}-%%{VERSION}-%%{RELEASE}.%%{ARCH}.rpm")
            .arg("--define")
            .arg(define("brick_root", &root))
            .arg(&spec_path),
    )?;
    let arch = output(Command::new("rpm").args(["--eval", "%{_arch}"]))?;
    Ok(build
        .dist
        .join(format!("brick-{}-1.{}.rpm", build.version, arch.trim())))
}

/// The rpm spec. The files are put together beforehand in `%{brick_root}`, so
/// it only copies them. `files` are the paths it packages, relative to the
/// root.
fn rpm_spec(version: &str, files: &[String], edsdk: bool) -> String {
    // Libraries are required by soname so the package installs on any
    // distribution, whatever it names its packages.
    let bits = if cfg!(target_pointer_width = "64") {
        "()(64bit)"
    } else {
        ""
    };
    let mut requires: Vec<String> = REQUIRED
        .iter()
        .map(|(_, soname)| format!("Requires: {soname}{bits}"))
        .collect();
    let graphics: Vec<String> = GRAPHICS
        .iter()
        .map(|(_, soname)| format!("{soname}{bits}"))
        .collect();
    requires.push(format!("Requires: ({})", graphics.join(" or ")));
    requires.extend(
        RECOMMENDED
            .iter()
            .map(|(_, soname)| format!("Recommends: {soname}{bits}")),
    );
    requires.push(format!("Recommends: {PORTAL}"));

    let license = if edsdk {
        // Canon's license for the EDSDK library.
        "MIT AND LicenseRef-Canon-EDSDK"
    } else {
        "MIT"
    };
    let mut listed = Vec::new();
    for dir in ["usr/share/doc/brick", &format!("usr/{LIBRARY_DIR}")] {
        if files
            .iter()
            .any(|file| file.starts_with(&format!("{dir}/")))
        {
            listed.push(format!("%dir /{dir}"));
        }
    }
    for file in files {
        if file == "usr/share/doc/brick/copyright" {
            listed.push(format!("%license /{file}"));
        } else {
            listed.push(format!("/{file}"));
        }
    }

    format!(
        "\
# The files are already built and stripped. Canon's library is shipped as it
# came and is private to the program, so it is neither provided to other
# packages nor required from them.
%global debug_package %{{nil}}
%global __os_install_post %{{nil}}
%global _build_id_links none
%global __provides_exclude_from ^/usr/{LIBRARY_DIR}/
%global __requires_exclude ^libEDSDK\\\\.so

Name: brick
Version: {version}
Release: 1
Summary: {SUMMARY}
License: {license}
URL: {HOMEPAGE}
{requires}

%description
{DESCRIPTION}

%install
cp -a \"%{{brick_root}}/.\" \"%{{buildroot}}/\"

%files
{files}
",
        requires = requires.join("\n"),
        files = listed.join("\n"),
    )
}

fn appimage(build: &Build) -> Result<PathBuf, String> {
    let appdir = build.staging.join("Brick.AppDir");
    install(build, &appdir, "usr")?;
    // appimagetool takes the desktop entry and icon from the top of the
    // AppDir, and runs AppRun when the AppImage is opened.
    copy(
        &appdir.join(format!("usr/share/applications/{ID}.desktop")),
        &appdir.join(format!("{ID}.desktop")),
    )?;
    copy(
        &appdir.join(format!("usr/share/icons/hicolor/scalable/apps/{ID}.svg")),
        &appdir.join(format!("{ID}.svg")),
    )?;
    for (target, link) in [
        (format!("{ID}.svg"), ".DirIcon"),
        ("usr/bin/brick".into(), "AppRun"),
    ] {
        run_command(
            Command::new("ln")
                .args(["-s", &target])
                .arg(appdir.join(link)),
        )?;
    }

    let arch = appimage_arch(std::env::consts::ARCH);
    let package = build
        .dist
        .join(format!("Brick-{}-{arch}.AppImage", build.version));
    eprintln!("writing {}", package.display());
    let mut command = Command::new("appimagetool");
    command.env("ARCH", arch).env("VERSION", &build.version);
    // The runtime at the front of the AppImage. Without it appimagetool
    // downloads its latest build; CI pins one and checks it (B24).
    if let Some(runtime) = std::env::var_os("BRICK_APPIMAGE_RUNTIME") {
        command.arg("--runtime-file").arg(runtime);
    }
    run_command(command.arg(&appdir).arg(&package))?;
    Ok(package)
}

/// Builds a single file Flatpak bundle. The program is the same release build
/// as the other formats, so the Flatpak is put together from it rather than
/// built from source with flatpak-builder. The bundle names Flathub as where
/// to get the runtime, so installing it needs nothing else.
fn flatpak(build: &Build) -> Result<PathBuf, String> {
    let staging = build.staging.join("flatpak");
    let app = staging.join("app");
    let repo = staging.join("repo");
    // The runtime stands in for the SDK, which is only needed to build
    // inside the sandbox, so packaging needs only the runtime installed.
    let runtime = format!("{FLATPAK_RUNTIME}//{FLATPAK_RUNTIME_VERSION}");
    run_command(
        Command::new("flatpak")
            .args(["build-init", "--arch", std::env::consts::ARCH])
            .arg(&app)
            .args([
                ID,
                FLATPAK_RUNTIME,
                FLATPAK_RUNTIME,
                FLATPAK_RUNTIME_VERSION,
            ]),
    )
    .map_err(|e| {
        format!(
            "{e}; install the runtime with `flatpak install flathub {runtime}` \
             (add Flathub with `flatpak remote-add --if-not-exists flathub {FLATPAK_RUNTIME_REPO}`)"
        )
    })?;
    // `files/` is mounted as /app.
    install(build, &app, "files")?;
    run_command(
        Command::new("flatpak")
            .arg("build-finish")
            .arg("--command=brick")
            .args(FLATPAK_PERMISSIONS)
            .arg(&app),
    )?;
    run_command(
        Command::new("flatpak")
            .args(["build-export", "--arch", std::env::consts::ARCH])
            .arg(&repo)
            .arg(&app)
            .arg(FLATPAK_BRANCH),
    )?;

    let package = build.dist.join(format!(
        "Brick-{}-{}.flatpak",
        build.version,
        std::env::consts::ARCH
    ));
    eprintln!("writing {}", package.display());
    run_command(
        Command::new("flatpak")
            .args(["build-bundle", "--arch", std::env::consts::ARCH])
            .arg(format!("--runtime-repo={FLATPAK_RUNTIME_REPO}"))
            .arg(&repo)
            .arg(&package)
            .args([ID, FLATPAK_BRANCH]),
    )?;
    Ok(package)
}

/// appimagetool's name for an architecture.
fn appimage_arch(arch: &str) -> &str {
    match arch {
        "arm" => "armhf",
        "x86" => "i686",
        arch => arch,
    }
}

/// The EDSDK library the program was linked against, if any. Packages find
/// it through the program's rpath, so the build must have set it.
fn linked_edsdk(program: &Path) -> Result<Option<PathBuf>, String> {
    let dynamic = parse_dynamic(&output(Command::new("readelf").arg("-d").arg(program))?);
    if !dynamic
        .needed
        .iter()
        .any(|library| library == "libEDSDK.so")
    {
        return Ok(None);
    }
    if !dynamic.rpaths.iter().any(|rpath| rpath == RPATH) {
        return Err(format!(
            "the program links the EDSDK but its rpath is {:?}, not {RPATH:?}",
            dynamic.rpaths
        ));
    }
    // Found the same way `crates/brick-edsdk/build.rs` finds it.
    let sdk = std::env::var_os("BRICK_EDSDK_DIR")
        .map_or_else(|| workspace_root().join("edsdk/linux"), PathBuf::from);
    let library = sdk.join(std::env::consts::ARCH).join("libEDSDK.so");
    if library.exists() {
        Ok(Some(library))
    } else {
        Err(format!(
            "the program links the EDSDK but {} does not exist",
            library.display()
        ))
    }
}

#[derive(Debug, Default, PartialEq)]
struct Dynamic {
    needed: Vec<String>,
    /// `DT_RUNPATH` and `DT_RPATH` entries.
    rpaths: Vec<String>,
}

/// Reads the libraries and rpaths from `readelf -d` output.
fn parse_dynamic(readelf: &str) -> Dynamic {
    let mut dynamic = Dynamic::default();
    for line in readelf.lines() {
        let value = || {
            let (_, rest) = line.split_once('[')?;
            let (value, _) = rest.rsplit_once(']')?;
            Some(value.to_owned())
        };
        if line.contains("(NEEDED)") {
            dynamic.needed.extend(value());
        } else if line.contains("(RUNPATH)") || line.contains("(RPATH)") {
            dynamic
                .rpaths
                .extend(value().iter().flat_map(|v| v.split(':')).map(str::to_owned));
        }
    }
    dynamic
}

/// Looks for `name` on the `PATH`.
fn find_program(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
}

fn install_file(from: &Path, to: &Path, mode: u32) -> Result<(), String> {
    if let Some(parent) = to.parent() {
        create_dir(parent)?;
    }
    copy(from, to)?;
    set_mode(to, mode)
}

/// The size of the files under `root` in KiB, as Debian counts it.
fn installed_size(root: &Path) -> Result<u64, String> {
    let mut size = 0;
    for file in files(root)? {
        let metadata = fs::symlink_metadata(root.join(&file))
            .map_err(|e| format!("cannot read {file}: {e}"))?;
        size += metadata.len().div_ceil(1024);
    }
    Ok(size)
}

/// The files under `root`, relative to it with `/` separators, sorted.
fn files(root: &Path) -> Result<Vec<String>, String> {
    let mut files = Vec::new();
    walk(root, &mut |path, is_dir| {
        if !is_dir && let Ok(relative) = path.strip_prefix(root) {
            let parts: Vec<_> = relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect();
            files.push(parts.join("/"));
        }
    })?;
    files.sort();
    Ok(files)
}

/// The directories under `root`, including itself.
fn directories(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut dirs = vec![root.to_owned()];
    walk(root, &mut |path, is_dir| {
        if is_dir {
            dirs.push(path.to_owned());
        }
    })?;
    Ok(dirs)
}

/// Calls `visit` with everything under `dir`, without following symlinks.
fn walk(dir: &Path, visit: &mut dyn FnMut(&Path, bool)) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("cannot read {}: {e}", dir.display()))?;
        let path = entry.path();
        let is_dir = entry
            .file_type()
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?
            .is_dir();
        visit(&path, is_dir);
        if is_dir {
            walk(&path, visit)?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
        .map_err(|e| format!("cannot set the permissions of {}: {e}", path.display()))
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_libraries_and_rpaths() {
        let readelf = "\
Dynamic section at offset 0x2b1e0d8 contains 32 entries:
  Tag        Type                         Name/Value
 0x0000000000000001 (NEEDED)             Shared library: [libEDSDK.so]
 0x0000000000000001 (NEEDED)             Shared library: [libc.so.6]
 0x000000000000001d (RUNPATH)            Library runpath: [$ORIGIN/../lib/brick:/opt/x]
 0x000000000000000c (INIT)               0x2a000
";
        assert_eq!(
            parse_dynamic(readelf),
            Dynamic {
                needed: vec!["libEDSDK.so".into(), "libc.so.6".into()],
                rpaths: vec!["$ORIGIN/../lib/brick".into(), "/opt/x".into()],
            }
        );
    }

    #[test]
    fn reads_shared_library_dependencies() {
        let output = "shlibs:Depends=libc6 (>= 2.34), libgcc-s1 (>= 4.2)\n";
        assert_eq!(
            parse_substvar(output, "shlibs:Depends").as_deref(),
            Some("libc6 (>= 2.34), libgcc-s1 (>= 4.2)")
        );
        assert_eq!(parse_substvar("shlibs:Depends=\n", "shlibs:Depends"), None);
    }

    #[test]
    fn pre_releases_sort_before_releases() {
        assert_eq!(package_version("1.0.0"), "1.0.0");
        assert_eq!(package_version("1.0.0-beta.1"), "1.0.0~beta.1");
    }

    #[test]
    fn deb_control_lists_dependencies() {
        let control = deb_control("0.1.0", "amd64", 12345, Some("libc6 (>= 2.34)"));
        assert!(control.starts_with("Package: brick\nVersion: 0.1.0\nArchitecture: amd64\n"));
        assert!(control.contains("\nInstalled-Size: 12345\n"));
        assert!(
            control.contains("\nDepends: libc6 (>= 2.34), libxkbcommon0, libvulkan1 | libegl1\n")
        );
        assert!(control.contains("xdg-desktop-portal\n"));
        // The long description is indented under the summary.
        assert!(control.contains(&format!("Description: {SUMMARY}\n {DESCRIPTION}\n")));
        assert!(control.ends_with('\n') && !control.contains("\n\n"));
    }

    #[test]
    fn rpm_spec_lists_files() {
        let files = [
            "usr/bin/brick".to_owned(),
            "usr/lib/brick/libEDSDK.so".to_owned(),
            "usr/share/doc/brick/copyright".to_owned(),
        ];
        let spec = rpm_spec("0.1.0", &files, true);
        assert!(spec.contains("\nVersion: 0.1.0\n"));
        assert!(spec.contains("\nLicense: MIT AND LicenseRef-Canon-EDSDK\n"));
        assert!(spec.contains(
            "\n%files\n\
             %dir /usr/share/doc/brick\n\
             %dir /usr/lib/brick\n\
             /usr/bin/brick\n\
             /usr/lib/brick/libEDSDK.so\n\
             %license /usr/share/doc/brick/copyright\n"
        ));
        assert!(spec.contains("%global __requires_exclude ^libEDSDK\\\\.so\n"));
        assert!(spec.contains("\nRequires: (libvulkan.so.1"));

        let spec = rpm_spec("0.1.0", &files[..1], false);
        assert!(spec.contains("\nLicense: MIT\n"));
        assert!(!spec.contains("%dir"));
    }

    #[test]
    fn formats_are_named_on_the_command_line() {
        assert_eq!(Format::parse("flatpak"), Ok(Format::Flatpak));
        assert_eq!(Format::parse("appimage"), Ok(Format::AppImage));
        assert!(Format::parse("snap").is_err());
        assert!(Format::ALL.contains(&Format::Flatpak));
    }

    #[test]
    fn flatpak_sandbox_reaches_the_lights() {
        // R12: the network, for the lights the user sets up (LT3, LT4), and
        // devices, for cameras and DMX interfaces (C6, LT3).
        assert!(FLATPAK_PERMISSIONS.contains(&"--share=network"));
        assert!(FLATPAK_PERMISSIONS.contains(&"--device=all"));
    }

    #[test]
    fn flatpak_sandbox_reaches_controller_pads() {
        assert!(FLATPAK_PERMISSIONS.contains(&"--system-talk-name=org.bluez"));
    }

    #[test]
    fn desktop_entry_matches_the_program() {
        let assets = workspace_root().join("crates/brick/linux");
        let entry = fs::read_to_string(assets.join(format!("{ID}.desktop"))).unwrap();
        assert!(entry.contains(&format!("\nIcon={ID}\n")));
        assert!(entry.contains(&format!("\nStartupWMClass={ID}\n")));
        assert!(entry.contains("\nExec=brick "));
        assert!(assets.join(format!("{ID}.svg")).exists());
        let main = fs::read_to_string(workspace_root().join("crates/brick/src/lib.rs")).unwrap();
        assert!(main.contains(&format!(".with_app_id(\"{ID}\")")));
    }
}

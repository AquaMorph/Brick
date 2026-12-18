//! Images and videos live only where Brick uses them (B40). Screenshots and
//! recordings that show a change belong in its pull request's description,
//! uploaded to GitHub, and are never committed (B35). `cargo xtask media`,
//! the `pre-commit` hook, and a test fail on an image or video anywhere else.

use crate::spelling::git;

/// Extensions of image and video files, compared in lower case.
const MEDIA: &[&str] = &[
    "apng", "avif", "bmp", "gif", "heic", "ico", "icns", "jpeg", "jpg", "m4v", "mkv", "mov", "mp4",
    "png", "svg", "tif", "tiff", "webm", "webp",
];

/// Whether `path` names an image or video file.
fn is_media(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| MEDIA.contains(&ext.to_ascii_lowercase().as_str()))
}

/// Folders that may hold images and videos: the website's (B21), drawn by
/// `cargo xtask screenshots` (B22), Buddy and the logo (`docs/branding.md`),
/// the app icon the Linux packages install, and the files tests and fuzz
/// targets read.
fn allowed(path: &str) -> bool {
    path.starts_with("website/")
        || path.starts_with("docs/branding/")
        || path.starts_with("crates/brick/linux/")
        || (path.starts_with("crates/") && path.contains("/testdata/"))
        || (path.starts_with("crates/") && path.contains("/fuzz/seeds/"))
}

/// Every image or video git tracks outside the folders that may hold them.
/// With `staged`, only the files staged for the next commit are read, which
/// is what the `pre-commit` hook commits.
fn misplaced(root: &std::path::Path, staged: bool) -> Result<Vec<String>, String> {
    let listing = if staged {
        git(
            root,
            &["diff", "--cached", "--name-only", "-z", "--diff-filter=ACR"],
        )?
    } else {
        git(root, &["ls-files", "-z"])?
    };
    let listing =
        String::from_utf8(listing).map_err(|_| "a tracked path is not UTF-8".to_owned())?;
    Ok(listing
        .split('\0')
        .filter(|path| !path.is_empty() && is_media(path) && !allowed(path))
        .map(str::to_owned)
        .collect())
}

/// Checks that no image or video is committed outside the folders that hold
/// them (B40), or with `staged` that none is staged. Run by the `pre-commit`
/// hook.
pub fn run(staged: bool) -> Result<(), String> {
    let found = misplaced(&crate::edsdk::workspace_root(), staged)?;
    if found.is_empty() {
        return Ok(());
    }
    Err(format!(
        "images or videos outside the folders that hold them (B40); a screenshot \
         or recording of a change goes in its pull request's description, \
         uploaded to GitHub, not in a commit:\n    {}",
        found.join("\n    ")
    ))
}

#[test]
fn repo_keeps_media_where_it_is_used() {
    if let Err(report) = run(false) {
        panic!("{report}");
    }
}

#[test]
fn media_is_told_by_its_extension() {
    for path in [
        "pr-44/cine-scroll-bar.png",
        "Before.JPG",
        "docs/demo.webm",
        "screenshots/tab.webp",
        "icon.svg",
    ] {
        assert!(is_media(path), "{path}");
    }
    for path in [
        "README.md",
        "png",
        "crates/brick/sounds/capture.wav",
        "docs/png/notes.txt",
        "script.pdf",
    ] {
        assert!(!is_media(path), "{path}");
    }
}

#[test]
fn media_is_allowed_only_where_it_is_used() {
    for path in [
        "website/assets/screenshots/cinematography.png",
        "website/assets/icons/camera.svg",
        "docs/branding/buddy.svg",
        "crates/brick/linux/com.aquamorph.brick.svg",
        "crates/brick-camera/testdata/progressive.jpg",
        "crates/brick-image/testdata/frame.png",
        "crates/brick/fuzz/seeds/raw/frame.jpg",
    ] {
        assert!(allowed(path), "{path}");
    }
    for path in [
        "pr-44/cine-scroll-bar.png",
        "screenshot.png",
        "docs/scroll-bar-before-after.png",
        "crates/brick/src/before.png",
        "testdata/frame.png",
        ".github/after.gif",
    ] {
        assert!(!allowed(path), "{path}");
    }
}

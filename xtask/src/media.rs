//! Images and videos live only where Brick uses them (B40). Screenshots and
//! recordings that show a change belong in its pull request's description,
//! uploaded to GitHub, and are never committed (B35). `cargo xtask media`,
//! the `pre-commit` hook, and a test fail on an image or video anywhere else.
//! They also fail on a file `.gitattributes` keeps in Git LFS that was
//! committed without it, as a clone without Git LFS installed does (B41), and
//! on any file over 1 MB that is not in Git LFS (B42).

use crate::spelling::git;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

/// How a Git LFS pointer file begins. Git LFS commits one in place of each
/// file it keeps, and keeps the file itself on the LFS server.
const LFS_POINTER: &[u8] = b"version https://git-lfs.github.com/spec/v1\n";

/// The largest file, in bytes, git may hold itself (B42). Every clone downloads
/// every version of such a file, so a larger one goes in Git LFS.
const MAX_BLOB_BYTES: u64 = 1_000_000;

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
fn misplaced(root: &Path, staged: bool) -> Result<Vec<String>, String> {
    Ok(tracked(root, staged, "ACR")?
        .into_iter()
        .filter(|path| is_media(path) && !allowed(path))
        .collect())
}

/// Every file git tracks, or with `staged` every file staged for the next
/// commit whose change is one of `changes` (`git diff --diff-filter`).
fn tracked(root: &Path, staged: bool, changes: &str) -> Result<Vec<String>, String> {
    let filter = format!("--diff-filter={changes}");
    let listing = if staged {
        git(root, &["diff", "--cached", "--name-only", "-z", &filter])?
    } else {
        git(root, &["ls-files", "-z"])?
    };
    let listing =
        String::from_utf8(listing).map_err(|_| "a tracked path is not UTF-8".to_owned())?;
    Ok(listing
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect())
}

/// Runs git in `root` with `input` on its standard input and returns what it
/// writes to its standard output, or an error when it fails.
fn git_with_input(root: &Path, args: &[&str], input: Vec<u8>) -> Result<Vec<u8>, String> {
    let mut child = Command::new("git")
        .args(args)
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("cannot run git: {error}"))?;
    let mut stdin = child.stdin.take().expect("git's input is piped");
    // Written from another thread, so git never waits on a full output pipe
    // while this one waits to write.
    let writer = std::thread::spawn(move || stdin.write_all(&input));
    let output = child
        .wait_with_output()
        .map_err(|error| format!("cannot run git: {error}"))?;
    writer
        .join()
        .map_err(|_| "cannot write to git".to_owned())?
        .map_err(|error| format!("cannot write to git: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(output.stdout)
}

/// Every file `.gitattributes` keeps in Git LFS that git holds as the file
/// itself rather than as a pointer to it (B41). With `staged`, only the
/// files staged for the next commit are read, as they are staged.
fn not_in_lfs(root: &Path, staged: bool) -> Result<Vec<String>, String> {
    let paths = tracked(root, staged, "ACMR")?;
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let input = paths
        .iter()
        .flat_map(|path| path.bytes().chain([0]))
        .collect();
    let attributes = git_with_input(
        root,
        &["check-attr", "--cached", "-z", "--stdin", "filter"],
        input,
    )?;
    let attributes = String::from_utf8(attributes)
        .map_err(|_| "git check-attr wrote a path that is not UTF-8".to_owned())?;
    let fields: Vec<&str> = attributes.split('\0').collect();
    let in_lfs: Vec<&str> = fields
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|[_, attribute, value]| *attribute == "filter" && *value == "lfs")
        .map(|[path, _, _]| *path)
        .collect();
    if in_lfs.is_empty() {
        return Ok(Vec::new());
    }
    // `:path` names the file as the index holds it, which is what is
    // committed and, outside a commit, what the last checkout wrote.
    let input = in_lfs
        .iter()
        .flat_map(|path| format!(":{path}\n").into_bytes())
        .collect();
    let blobs = git_with_input(root, &["cat-file", "--batch"], input)?;
    not_pointers(&in_lfs, &blobs)
}

/// The paths of `paths` whose blobs, in `git cat-file --batch` output read
/// in the same order, are not Git LFS pointers. A path git cannot find, as
/// in a merge conflict, is passed over.
fn not_pointers(paths: &[&str], batch: &[u8]) -> Result<Vec<String>, String> {
    let malformed = || "git cat-file --batch wrote what it should not".to_owned();
    let mut rest = batch;
    let mut found = Vec::new();
    for path in paths {
        let end = rest
            .iter()
            .position(|&byte| byte == b'\n')
            .ok_or_else(malformed)?;
        let header = std::str::from_utf8(&rest[..end]).map_err(|_| malformed())?;
        rest = &rest[end + 1..];
        if header.ends_with(" missing") {
            continue;
        }
        let size: usize = header
            .rsplit(' ')
            .next()
            .and_then(|size| size.parse().ok())
            .ok_or_else(malformed)?;
        let blob = rest.get(..size).ok_or_else(malformed)?;
        rest = rest.get(size + 1..).ok_or_else(malformed)?;
        if !blob.starts_with(LFS_POINTER) {
            found.push((*path).to_owned());
        }
    }
    Ok(found)
}

/// Every file over [`MAX_BLOB_BYTES`] that git holds itself (B42), with its
/// size. A file in Git LFS passes, as git holds only its small pointer. With
/// `staged`, only the files staged for the next commit are read, as they are
/// staged.
fn too_large(root: &Path, staged: bool) -> Result<Vec<(String, u64)>, String> {
    let paths = tracked(root, staged, "ACMR")?;
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let input = paths
        .iter()
        .flat_map(|path| format!(":{path}\n").into_bytes())
        .collect();
    let sizes = git_with_input(root, &["cat-file", "--batch-check=%(objectsize)"], input)?;
    over_limit(&paths, &sizes)
}

/// The paths of `paths` over [`MAX_BLOB_BYTES`], with their sizes, from
/// `git cat-file --batch-check=%(objectsize)` output read in the same order.
/// A path git cannot find, as in a merge conflict, is passed over.
fn over_limit(paths: &[String], sizes: &[u8]) -> Result<Vec<(String, u64)>, String> {
    let malformed = || "git cat-file --batch-check wrote what it should not".to_owned();
    let sizes = std::str::from_utf8(sizes).map_err(|_| malformed())?;
    if sizes.lines().count() != paths.len() {
        return Err(malformed());
    }
    let mut found = Vec::new();
    for (path, line) in paths.iter().zip(sizes.lines()) {
        if line.ends_with(" missing") {
            continue;
        }
        let size: u64 = line.parse().map_err(|_| malformed())?;
        if size > MAX_BLOB_BYTES {
            found.push((path.clone(), size));
        }
    }
    Ok(found)
}

/// Checks that no image or video is committed outside the folders that hold
/// them (B40), that every file `.gitattributes` keeps in Git LFS is there
/// (B41), and that no file over 1 MB is outside it (B42), or with `staged`
/// that none is staged. Run by the `pre-commit` hook.
pub fn run(staged: bool) -> Result<(), String> {
    let root = crate::edsdk::workspace_root();
    let mut reports = Vec::new();
    let found = misplaced(&root, staged)?;
    if !found.is_empty() {
        reports.push(format!(
            "images or videos outside the folders that hold them (B40); a screenshot \
             or recording of a change goes in its pull request's description, \
             uploaded to GitHub, not in a commit:\n    {}",
            found.join("\n    ")
        ));
    }
    let missed = not_in_lfs(&root, staged)?;
    if !missed.is_empty() {
        reports.push(format!(
            "files .gitattributes keeps in Git LFS committed without it (B41); \
             install Git LFS, run `git lfs install`, then stage them again with \
             `git add --renormalize <path>`:\n    {}",
            missed.join("\n    ")
        ));
    }
    // A file B41 reports needs only that fix, whatever its size.
    let found: Vec<String> = too_large(&root, staged)?
        .into_iter()
        .filter(|(path, _)| !missed.contains(path))
        .map(|(path, size)| format!("{path} ({size} bytes)"))
        .collect();
    if !found.is_empty() {
        reports.push(format!(
            "files over 1 MB outside Git LFS (B42); leave them out of the commit, or \
             keep them in Git LFS with `git lfs track --filename <path>`, then stage \
             .gitattributes and run `git add --renormalize <path>`:\n    {}",
            found.join("\n    ")
        ));
    }
    if reports.is_empty() {
        Ok(())
    } else {
        Err(reports.join("\n"))
    }
}

#[test]
fn repo_keeps_media_where_it_is_used() {
    if let Err(report) = run(false) {
        panic!("{report}");
    }
}

#[test]
fn only_lfs_pointers_pass() {
    let pointer = "version https://git-lfs.github.com/spec/v1\n\
                   oid sha256:4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393\n\
                   size 12345\n";
    let image = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
    let mut batch = Vec::new();
    batch.extend_from_slice(format!("1111 blob {}\n{pointer}\n", pointer.len()).as_bytes());
    batch.extend_from_slice(format!("2222 blob {}\n", image.len()).as_bytes());
    batch.extend_from_slice(image);
    batch.extend_from_slice(b"\n:website/gone.png missing\n");
    batch.extend_from_slice(b"3333 blob 0\n\n");
    let paths = [
        "website/pointer.png",
        "website/image.png",
        "website/gone.png",
        "website/empty.png",
    ];
    assert_eq!(
        not_pointers(&paths, &batch).unwrap(),
        ["website/image.png", "website/empty.png"]
    );
    assert!(not_pointers(&paths, b"1111 blob 99\nshort\n").is_err());
}

#[test]
fn only_files_over_the_limit_are_too_large() {
    let paths = ["small.rs", "at limit.bin", "gone.bin", "over.bin"].map(str::to_owned);
    let sizes = b"12\n1000000\n:gone.bin missing\n1000001\n";
    assert_eq!(
        over_limit(&paths, sizes).unwrap(),
        [("over.bin".to_owned(), 1_000_001)]
    );
    assert!(over_limit(&paths, b"12\n").is_err());
    assert!(over_limit(&paths[..1], b"large\n").is_err());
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

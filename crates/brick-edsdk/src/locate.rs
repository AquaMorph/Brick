//! Where the EDSDK is installed (R10, B2), shared by the build script, which
//! links it, and the tests, which check that a build made where it is
//! installed has it.

use std::path::{Path, PathBuf};

/// Where the SDK for `os` is installed: the directory named by
/// `BRICK_EDSDK_DIR`, or `edsdk/<os>/` at the root of the workspace holding
/// the crate in `manifest_dir`, laid out as described in `docs/edsdk.md`.
pub fn sdk_dir(manifest_dir: &Path, os: &str) -> PathBuf {
    match std::env::var_os("BRICK_EDSDK_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => manifest_dir.join("../../edsdk").join(os),
    }
}

/// The directory holding the SDK library for the target, if it is installed.
pub fn library_dir(sdk: &Path, os: &str, arch: &str) -> Option<PathBuf> {
    let (dir, library) = match os {
        "macos" => (sdk.to_owned(), "EDSDK.framework/EDSDK"),
        "linux" => (sdk.join(arch), "libEDSDK.so"),
        "windows" => (sdk.join(arch), "EDSDK.lib"),
        _ => return None,
    };
    let dir = dir.canonicalize().ok()?;
    dir.join(library).exists().then_some(dir)
}

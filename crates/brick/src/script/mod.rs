//! Film scripts: reading them (DT10) with `brick-script`, and building the
//! scene list from them (DT11).

mod import;

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

pub use brick_script::{EXTENSIONS, ElementKind, Estimate, ScriptScene, estimate};
pub use import::{Change, Plan, PlannedScene, apply, locate, plan};

/// A failure reading a script, worded for the user (U5).
#[derive(Debug)]
pub enum Error {
    Io { path: PathBuf, source: io::Error },
    Unsupported(String),
    Unreadable(String),
    NoScenes,
}

impl From<brick_script::Error> for Error {
    fn from(error: brick_script::Error) -> Self {
        match error {
            brick_script::Error::Unsupported(extension) => Error::Unsupported(extension),
            brick_script::Error::Malformed(reason) => Error::Unreadable(reason),
            brick_script::Error::NoContent => Error::Unreadable(t!("script-no-content")),
            brick_script::Error::TooLarge => Error::Unreadable(t!("script-too-large")),
            brick_script::Error::PdfFailed => Error::Unreadable(t!("script-pdf-failed")),
            brick_script::Error::NoScenes => Error::NoScenes,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&match self {
            Error::Io { path, source } => t!(
                "io-error",
                path = path.display().to_string(),
                error = source.to_string()
            ),
            Error::Unsupported(extension) => t!(
                "script-unsupported",
                extension = extension.as_str(),
                supported = EXTENSIONS.join(", ")
            ),
            Error::Unreadable(error) => t!("script-unreadable", error = error.as_str()),
            Error::NoScenes => t!("script-no-scenes"),
        })
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// Reads the scenes of the script at `path`, picking the format by the file
/// extension.
pub fn read(path: &Path) -> Result<Vec<ScriptScene>> {
    let bytes = std::fs::read(path).map_err(|source| Error::Io {
        path: path.to_owned(),
        source,
    })?;
    read_bytes(path, &bytes)
}

/// Reads the scenes of a script file's contents, picking the format by the
/// extension of its `path`.
pub fn read_bytes(path: &Path, bytes: &[u8]) -> Result<Vec<ScriptScene>> {
    Ok(brick_script::read_bytes(path, bytes)?)
}

#[cfg(test)]
mod tests;

//! Reading the scene list out of a film script (DT10).
//!
//! Every format is reduced to its scene headings, in script order, with the
//! scene numbers the script gives them. Formats that mark scene headings
//! (Fountain, Final Draft, Fade In, Word styles) are read by those marks.
//! Formats that are only text (PDF, RTF, plain text) are read line by line,
//! taking a line as a scene heading when it starts like one (`INT.`, `EXT.`,
//! and so on).

mod fountain;
mod import;
mod rtf;
mod xml;

use std::fmt;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

pub use import::{Change, Plan, PlannedScene, apply, plan};

/// File extensions of the script formats that can be imported (DT10).
pub const EXTENSIONS: &[&str] = &[
    "fountain", "spmd", "fdx", "fadein", "osf", "highland", "celtx", "pdf", "docx", "odt", "rtf",
    "txt", "html", "htm",
];

/// A scene of a film script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptScene {
    /// The scene number the script gives the scene, such as `12A`.
    pub number: Option<String>,
    /// The scene heading, such as `INT. KITCHEN - NIGHT`.
    pub heading: String,
    /// The scene's synopsis, for formats that have one.
    pub synopsis: String,
}

/// A failure reading a script.
#[derive(Debug)]
pub enum Error {
    Io { path: PathBuf, source: io::Error },
    Unsupported(String),
    Unreadable(String),
    NoScenes,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&match self {
            Error::Io { path, source } => t!(
                "script-io-error",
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
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_lowercase();
    let scenes = parse(&extension, &bytes)?;
    if scenes.is_empty() {
        return Err(Error::NoScenes);
    }
    Ok(scenes)
}

/// Reads the scenes of a script in the format named by `extension`.
fn parse(extension: &str, bytes: &[u8]) -> Result<Vec<ScriptScene>> {
    Ok(match extension {
        "fountain" | "spmd" => fountain::parse(&text(bytes)),
        "txt" => {
            let text = text(bytes);
            let scenes = fountain::parse(&text);
            if scenes.is_empty() {
                from_lines(text.lines())
            } else {
                scenes
            }
        }
        "fdx" => from_paragraphs(xml::final_draft(&text(bytes))?),
        "osf" => from_paragraphs(xml::open_screenplay(&text(bytes))?),
        "fadein" => from_paragraphs(xml::open_screenplay(&zip_entry(bytes, |name| {
            name == "document.xml"
        })?)?),
        "highland" => fountain::parse(&zip_entry(bytes, |name| {
            name.ends_with(".fountain") || name.ends_with(".md") || name.ends_with(".txt")
        })?),
        "celtx" => {
            from_lines(xml::html_text(&zip_entry(bytes, |name| name.ends_with(".html"))?).lines())
        }
        "html" | "htm" => from_lines(xml::html_text(&text(bytes)).lines()),
        "docx" => from_paragraphs(xml::word(&zip_entry(bytes, |name| {
            name == "word/document.xml"
        })?)?),
        "odt" => from_paragraphs(xml::open_document(&zip_entry(bytes, |name| {
            name == "content.xml"
        })?)?),
        "rtf" => from_lines(rtf::text(bytes).lines()),
        "pdf" => from_lines(pdf_text(bytes)?.lines()),
        other => return Err(Error::Unsupported(other.to_owned())),
    })
}

/// Decodes a text file, as UTF-8 when it is, and otherwise as Windows-1252
/// (which covers Latin-1), the encoding older screenwriting software saves.
fn text(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => bytes.iter().map(|&b| windows_1252(b)).collect(),
    }
}

/// The character a Windows-1252 byte stands for.
fn windows_1252(byte: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž',
        '\u{8F}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}',
        'ž', 'Ÿ',
    ];
    match byte {
        0x80..=0x9F => HIGH[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

/// The text of the first file in a zip archive whose name matches.
fn zip_entry(bytes: &[u8], wanted: impl Fn(&str) -> bool) -> Result<String> {
    let unreadable = |e: &dyn fmt::Display| Error::Unreadable(e.to_string());
    let mut archive = zip::ZipArchive::new(io::Cursor::new(bytes)).map_err(|e| unreadable(&e))?;
    let index = (0..archive.len())
        .find(|&i| matches!(archive.name_for_index(i), Some(Ok(name)) if wanted(name.as_ref())))
        .ok_or_else(|| Error::Unreadable(t!("script-no-content")))?;
    let mut file = archive.by_index(index).map_err(|e| unreadable(&e))?;
    let mut contents = Vec::new();
    file.read_to_end(&mut contents)
        .map_err(|e| unreadable(&e))?;
    Ok(text(&contents))
}

/// The text of a PDF, laid out in lines as on the page.
fn pdf_text(bytes: &[u8]) -> Result<String> {
    // The PDF reader panics on some malformed files; a bad file must only
    // fail the import.
    let bytes = bytes.to_owned();
    std::panic::catch_unwind(move || pdf_extract::extract_text_from_mem(&bytes))
        .map_err(|_| Error::Unreadable(t!("script-pdf-failed")))?
        .map_err(|e| Error::Unreadable(e.to_string()))
}

/// How a format marks a paragraph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Marked as a scene heading.
    Heading,
    /// Marked as something other than a scene heading.
    Other,
    /// Not marked: a scene heading if it reads like one.
    Unmarked,
}

/// A paragraph of a script read from a structured format.
#[derive(Debug)]
struct Paragraph {
    text: String,
    kind: Kind,
    /// The scene number the format gives a scene heading.
    number: Option<String>,
    /// The synopsis the format gives a scene heading.
    synopsis: String,
}

fn from_paragraphs(paragraphs: Vec<Paragraph>) -> Vec<ScriptScene> {
    let mut scenes = Vec::new();
    for paragraph in paragraphs {
        match paragraph.kind {
            Kind::Heading => {
                let (number, heading) = split_number(&paragraph.text);
                if heading.is_empty() {
                    continue;
                }
                scenes.push(ScriptScene {
                    number: paragraph.number.or(number),
                    heading,
                    synopsis: paragraph.synopsis,
                });
            }
            Kind::Other => {}
            Kind::Unmarked => scenes.extend(from_lines(paragraph.text.lines())),
        }
    }
    scenes
}

/// The scene headings among lines of text.
fn from_lines<'a>(lines: impl IntoIterator<Item = &'a str>) -> Vec<ScriptScene> {
    lines
        .into_iter()
        .filter_map(|line| {
            let (number, heading) = split_number(line);
            (heading.chars().count() <= MAX_HEADING_LEN && is_heading(&heading, true)).then(|| {
                ScriptScene {
                    number,
                    heading,
                    synopsis: String::new(),
                }
            })
        })
        .collect()
}

/// Lines longer than this are prose, not scene headings.
const MAX_HEADING_LEN: usize = 120;

/// Whether a line starts like a scene heading: `INT.`, `EXT.`, `EST.`,
/// `INT./EXT.`, `I/E`, and so on, followed by more text. In text without any
/// other mark of a heading, the start must be upper case, as scripts write
/// it, so prose starting with "Int" is not taken for one.
fn is_heading(line: &str, upper_case: bool) -> bool {
    const STARTS: &[&str] = &[
        "INT./EXT", "INT/EXT", "EXT./INT", "EXT/INT", "INTERIOR", "EXTERIOR", "INT", "EXT", "EST",
        "I/E", "E/I",
    ];
    let line = line.trim();
    STARTS.iter().any(|start| {
        let Some(prefix) = line.get(..start.len()) else {
            return false;
        };
        let matches = if upper_case {
            prefix == *start
        } else {
            prefix.eq_ignore_ascii_case(start)
        };
        let rest = &line[start.len()..];
        matches
            && (rest.starts_with('.') || rest.starts_with(' '))
            && rest
                .trim_start_matches(['.', ' ', '-'])
                .chars()
                .any(char::is_alphanumeric)
    })
}

/// Splits the scene number printed beside a heading off it. Scripts print it
/// before the heading and often after it too (`12  INT. HOUSE - DAY  12`). A
/// number only after the heading is kept, since it is likely part of the
/// heading (`INT. ROOM 101`). Revision marks (`*`) are dropped and spaces
/// collapsed.
fn split_number(line: &str) -> (Option<String>, String) {
    let mut words: Vec<&str> = line.split_whitespace().collect();
    while words.last() == Some(&"*") {
        words.pop();
    }
    let mut number = None;
    if words.len() > 1 && is_scene_number(words[0]) && is_heading(&words[1..].join(" "), false) {
        let first = words.remove(0).trim_end_matches('.');
        if words.len() > 1 && words.last().map(|w| w.trim_end_matches('.')) == Some(first) {
            words.pop();
        }
        number = Some(first.to_owned());
    }
    while words.last() == Some(&"*") {
        words.pop();
    }
    (number, words.join(" "))
}

/// Whether a word is a scene number such as `12`, `12A`, or `A12`.
fn is_scene_number(word: &str) -> bool {
    let word = word.trim_end_matches('.');
    (1..=6).contains(&word.len())
        && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        && word.chars().any(|c| c.is_ascii_digit())
        && word.chars().take(2).any(|c| c.is_ascii_digit())
}

#[cfg(test)]
mod tests;

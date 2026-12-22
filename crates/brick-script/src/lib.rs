//! Reading the scene list out of a film script (DT10).
//!
//! Every format is reduced to its scenes, in script order, with the scene
//! numbers the script gives them and the text of each scene (DT12). Formats
//! that mark scene headings and other elements (Fountain, Final Draft, Fade
//! In, Word styles) are read by those marks. Formats that are only text (PDF,
//! RTF, plain text) are read line by line, taking a line as a scene heading
//! when it starts like one (`INT.`, `EXT.`, and so on), and telling
//! character names, dialogue, and action apart by how screenplays write them.
//!
//! Script files come from outside the program, so reading one must never
//! panic: a malformed file only fails the import. Every format is fuzzed
//! (`fuzz/`) to hold to that.

pub mod estimate;
mod fountain;
mod rtf;
mod xml;

use std::fmt;
use std::io::{self, Read};
use std::path::Path;

pub use estimate::Estimate;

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
    /// The scene's text after its heading, in script order (DT12).
    pub body: Vec<Element>,
}

impl ScriptScene {
    pub fn new(number: Option<String>, heading: String) -> Self {
        Self {
            number,
            heading,
            synopsis: String::new(),
            body: Vec::new(),
        }
    }
}

/// A paragraph of a scene's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    pub kind: ElementKind,
    pub text: String,
}

/// What a paragraph of a scene is, which decides how it is laid out on a
/// screenplay page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElementKind {
    /// Description of what is seen and heard.
    Action,
    /// The name of the character who speaks next.
    Character,
    /// A direction for how a line is spoken, in brackets.
    Parenthetical,
    /// What a character says.
    Dialogue,
    /// An edit to the next scene, such as `CUT TO:`.
    Transition,
}

impl ElementKind {
    /// The element a style name stands for, such as Final Draft's `Action`
    /// or a Word style `Dialogue`.
    fn from_style(style: &str) -> Option<Self> {
        let style: String = style
            .replace("_20_", " ")
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect::<String>()
            .to_lowercase();
        let kind = if style.contains("character") {
            ElementKind::Character
        } else if style.contains("parenthetical") {
            ElementKind::Parenthetical
        } else if style.contains("dialog") || style.contains("lyric") {
            ElementKind::Dialogue
        } else if style.contains("transition") {
            ElementKind::Transition
        } else if ["action", "general", "description", "shot"]
            .iter()
            .any(|s| style.contains(s))
        {
            ElementKind::Action
        } else {
            return None;
        };
        Some(kind)
    }
}

/// A failure reading a script. The program words it for the user, so
/// nothing here is shown as it is (L1) except the reason a library gives for
/// a malformed file.
#[derive(Debug)]
pub enum Error {
    /// The file extension is not a script format that can be read.
    Unsupported(String),
    /// The file is malformed, for the reason given.
    Malformed(String),
    /// The archive holds no file with the script.
    NoContent,
    /// The script inside the archive is larger than any script is.
    TooLarge,
    /// The PDF reader failed on the file.
    PdfFailed,
    /// The script has no scene headings.
    NoScenes,
}

pub type Result<T> = std::result::Result<T, Error>;

/// Reads the scenes of a script file's contents, picking the format by the
/// extension of its `path`.
pub fn read_bytes(path: &Path, bytes: &[u8]) -> Result<Vec<ScriptScene>> {
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_lowercase();
    let scenes = parse(&extension, bytes)?;
    if scenes.is_empty() {
        return Err(Error::NoScenes);
    }
    Ok(scenes)
}

/// Reads the scenes of a script in the format named by `extension`.
pub fn parse(extension: &str, bytes: &[u8]) -> Result<Vec<ScriptScene>> {
    Ok(match extension {
        "fountain" | "spmd" => fountain::parse(&text(bytes)),
        "txt" => {
            let text = text(bytes);
            let scenes = fountain::parse(&text);
            if scenes.is_empty() {
                from_lines(text.lines(), true)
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
        "celtx" => from_paragraphs(xml::celtx(&zip_entry(bytes, |name| {
            name.ends_with(".html")
        })?)),
        "html" | "htm" => from_lines(xml::html_text(&text(bytes)).lines(), false),
        "docx" => from_paragraphs(xml::word(&zip_entry(bytes, |name| {
            name == "word/document.xml"
        })?)?),
        "odt" => from_paragraphs(xml::open_document(&zip_entry(bytes, |name| {
            name == "content.xml"
        })?)?),
        "rtf" => from_lines(rtf::text(bytes).lines(), false),
        "pdf" => from_lines(pdf_text(bytes)?.lines(), true),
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

/// The most a script in an archive may unpack to, many times what a long one
/// takes, so a small file made to unpack to an endless one cannot use up the
/// memory (B12).
const MAX_SCRIPT: u64 = 64 * 1024 * 1024;

/// The text of the first file in a zip archive whose name matches.
fn zip_entry(bytes: &[u8], wanted: impl Fn(&str) -> bool) -> Result<String> {
    let unreadable = |e: &dyn fmt::Display| Error::Malformed(e.to_string());
    let mut archive = zip::ZipArchive::new(io::Cursor::new(bytes)).map_err(|e| unreadable(&e))?;
    let index = (0..archive.len())
        .find(|&i| matches!(archive.name_for_index(i), Some(Ok(name)) if wanted(name.as_ref())))
        .ok_or(Error::NoContent)?;
    let file = archive.by_index(index).map_err(|e| unreadable(&e))?;
    let mut contents = Vec::new();
    // What the archive says of the file's size need not be true.
    file.take(MAX_SCRIPT + 1)
        .read_to_end(&mut contents)
        .map_err(|e| unreadable(&e))?;
    if contents.len() as u64 > MAX_SCRIPT {
        return Err(Error::TooLarge);
    }
    Ok(text(&contents))
}

/// The text of a PDF, laid out in lines as on the page.
fn pdf_text(bytes: &[u8]) -> Result<String> {
    use pdf_extract::{Document, PlainTextOutput};

    // The PDF reader panics on some malformed files; a bad file must only
    // fail the import.
    let bytes = bytes.to_owned();
    std::panic::catch_unwind(move || {
        let malformed = |e: &dyn fmt::Display| Error::Malformed(e.to_string());
        let mut doc = Document::load_mem(&bytes).map_err(|e| malformed(&e))?;
        if doc.is_encrypted() {
            // Scripts are sometimes locked against editing, with no password
            // to open them.
            doc.decrypt("").map_err(|e| malformed(&e))?;
        }
        if has_page_tree_cycle(&doc) {
            return Err(Error::PdfFailed);
        }
        let mut text = String::new();
        pdf_extract::output_doc(&doc, &mut PlainTextOutput::new(&mut text))
            .map_err(|e| malformed(&e))?;
        Ok(text)
    })
    .map_err(|_| Error::PdfFailed)?
}

/// Whether a page of a PDF is its own ancestor. The PDF reader looks up the
/// page tree for settings a page inherits without minding cycles, so it would
/// never finish reading such a file, or overflow the stack and abort.
fn has_page_tree_cycle(doc: &pdf_extract::Document) -> bool {
    doc.page_iter().any(|page| {
        let mut seen = std::collections::HashSet::from([page]);
        let mut dict = doc.get_dictionary(page).ok();
        while let Some(parent) = dict
            .and_then(|d| d.get(b"Parent").ok())
            .and_then(|p| p.as_reference().ok())
        {
            if !seen.insert(parent) {
                return true;
            }
            dict = doc.get_dictionary(parent).ok();
        }
        false
    })
}

/// How a format marks a paragraph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Marked as a scene heading.
    Heading,
    /// Marked as another element of a scene.
    Element(ElementKind),
    /// Not marked: read like plain text.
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
    let mut builder = Builder::new(false, None);
    for paragraph in paragraphs {
        match paragraph.kind {
            Kind::Heading => {
                let (number, heading) = split_number(&paragraph.text);
                if heading.is_empty() {
                    continue;
                }
                let mut scene = ScriptScene::new(paragraph.number.or(number), heading);
                scene.synopsis = paragraph.synopsis;
                builder.heading(scene);
            }
            Kind::Element(kind) => builder.marked(kind, &paragraph.text),
            Kind::Unmarked => {
                for line in paragraph.text.lines() {
                    builder.line(line);
                    builder.paragraph_end();
                }
            }
        }
    }
    builder.finish()
}

/// The scenes in lines of text. `wrapped` is for text laid out like a
/// printed page (PDF, plain text), where a paragraph runs over several lines
/// and ends at a blank line; otherwise each line is a paragraph.
fn from_lines<'a>(lines: impl IntoIterator<Item = &'a str>, wrapped: bool) -> Vec<ScriptScene> {
    let lines: Vec<&str> = lines.into_iter().collect();
    // Action starts at the left margin. Scene numbers and page numbers are
    // printed outside it.
    let margin = wrapped
        .then(|| {
            lines
                .iter()
                .filter(|l| {
                    let text = l.trim();
                    !text.is_empty()
                        && !is_page_mark(text)
                        && !is_heading(&split_number(text).1, true)
                })
                .map(|l| indent(l))
                .min()
        })
        .flatten();
    let mut builder = Builder::new(wrapped, margin);
    for line in lines {
        builder.line(line);
        if !wrapped {
            builder.paragraph_end();
        }
    }
    builder.finish()
}

/// How far a line is indented, counting a tab as four spaces.
fn indent(line: &str) -> usize {
    line.chars()
        .take_while(|c| c.is_whitespace())
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum()
}

/// Builds scenes out of a script's paragraphs and lines in order. Text
/// before the first scene heading, such as a title page, is left out.
struct Builder {
    scenes: Vec<ScriptScene>,
    /// The paragraph being read, which the next line may continue.
    open: Option<Element>,
    /// Whether the lines read are spoken: after a character's name until
    /// the speech ends.
    speaking: bool,
    /// Whether paragraphs run over several lines (see [`from_lines`]).
    wrapped: bool,
    /// The indent of action on a printed page, where dialogue is indented
    /// further.
    margin: Option<usize>,
    /// The indent of the last character's name.
    cue_indent: usize,
}

impl Builder {
    fn new(wrapped: bool, margin: Option<usize>) -> Self {
        Self {
            scenes: Vec::new(),
            open: None,
            speaking: false,
            wrapped,
            margin,
            cue_indent: 0,
        }
    }

    fn heading(&mut self, scene: ScriptScene) {
        self.close();
        self.speaking = false;
        self.scenes.push(scene);
    }

    /// A paragraph the format marks as an element.
    fn marked(&mut self, kind: ElementKind, text: &str) {
        self.close();
        self.speaking = matches!(kind, ElementKind::Character | ElementKind::Parenthetical);
        self.open = Some(Element {
            kind,
            text: text.trim().to_owned(),
        });
        self.close();
    }

    /// The end of a paragraph in a format that keeps paragraphs. A speech
    /// ends with its dialogue paragraph.
    fn paragraph_end(&mut self) {
        if self
            .open
            .as_ref()
            .is_some_and(|e| e.kind == ElementKind::Dialogue)
        {
            self.speaking = false;
        }
        self.close();
    }

    /// A line of unmarked text.
    fn line(&mut self, raw: &str) {
        let text = raw.trim();
        // Revision marks in the right margin are not part of the text.
        let text = text.strip_suffix(" *").map_or(text, str::trim_end);
        if text.is_empty() {
            // On a printed page a blank line ends a paragraph. Formats that
            // keep paragraphs may put blank lines anywhere.
            if self.wrapped {
                self.close();
                self.speaking = false;
            }
            return;
        }
        let (number, heading) = split_number(text);
        if heading.chars().count() <= MAX_HEADING_LEN && is_heading(&heading, true) {
            self.heading(ScriptScene::new(number, heading));
            return;
        }
        if is_page_mark(text) {
            return;
        }
        if is_transition(text) {
            self.close();
            self.speaking = false;
            self.open = Some(element(ElementKind::Transition, text));
            self.close();
            return;
        }
        let indent = indent(raw);
        if self.speaking {
            // Back at the action margin of a printed page, the speech is
            // over.
            let at_margin = self
                .margin
                .is_some_and(|m| indent <= m + 2 && self.cue_indent > m + 4);
            if !at_margin {
                self.speech(text);
                return;
            }
            self.close();
            self.speaking = false;
        }
        if is_cue(text) {
            self.close();
            self.open = Some(element(ElementKind::Character, text));
            self.close();
            self.speaking = true;
            self.cue_indent = indent;
            return;
        }
        self.continue_or_open(ElementKind::Action, text);
    }

    /// A line of a speech: a parenthetical or dialogue.
    fn speech(&mut self, text: &str) {
        let in_parenthetical = self
            .open
            .as_ref()
            .is_some_and(|e| e.kind == ElementKind::Parenthetical && !e.text.ends_with(')'));
        if in_parenthetical {
            self.continue_or_open(ElementKind::Parenthetical, text);
        } else if text.starts_with('(') {
            self.close();
            self.open = Some(element(ElementKind::Parenthetical, text));
        } else {
            self.continue_or_open(ElementKind::Dialogue, text);
        }
    }

    /// Adds a line to the open paragraph if it is of `kind` and paragraphs
    /// run over lines, and otherwise opens a new paragraph.
    fn continue_or_open(&mut self, kind: ElementKind, text: &str) {
        match &mut self.open {
            Some(open)
                if open.kind == kind && (self.wrapped || kind == ElementKind::Parenthetical) =>
            {
                open.text.push(' ');
                open.text.push_str(text);
            }
            _ => {
                self.close();
                self.open = Some(element(kind, text));
            }
        }
    }

    /// Adds the open paragraph to the scene it is in.
    fn close(&mut self) {
        if let Some(element) = self.open.take()
            && !element.text.is_empty()
            && let Some(scene) = self.scenes.last_mut()
        {
            scene.body.push(element);
        }
    }

    fn finish(mut self) -> Vec<ScriptScene> {
        self.close();
        self.scenes
    }
}

fn element(kind: ElementKind, text: &str) -> Element {
    Element {
        kind,
        text: text.to_owned(),
    }
}

/// Whether a line is a character's name before their dialogue: upper case,
/// short, and not ending like a sentence, with an optional extension in
/// brackets such as `(V.O.)`.
fn is_cue(line: &str) -> bool {
    let name = line.split('(').next().unwrap_or_default().trim();
    let extension = line[name.len()..].trim();
    name.chars().any(char::is_alphabetic)
        && !name.chars().any(char::is_lowercase)
        && name.chars().count() <= 32
        && name.split_whitespace().count() <= 4
        && !name.ends_with(['.', '!', '?', ',', ';', ':', '-'])
        && (extension.is_empty() || extension.ends_with(')'))
}

/// Whether a line is a transition, such as `CUT TO:` or `FADE OUT.`
fn is_transition(line: &str) -> bool {
    !line.chars().any(char::is_lowercase)
        && (line.ends_with("TO:") || line.starts_with("FADE ") || line.ends_with("TO BLACK."))
}

/// Whether a line is printed on a page around the script rather than part
/// of it: a page number, or a mark that a scene or speech goes on to the
/// next page.
fn is_page_mark(line: &str) -> bool {
    let number = line.trim_end_matches('.');
    let page_number = !number.is_empty()
        && number.len() <= 5
        && number.starts_with(|c: char| c.is_ascii_digit())
        && number.chars().all(|c| c.is_ascii_alphanumeric());
    page_number
        || matches!(line, "(MORE)" | "(CONTINUED)" | "CONTINUED" | "*")
        || line.starts_with("CONTINUED:")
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

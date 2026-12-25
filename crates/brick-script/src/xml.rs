//! Script formats stored as XML: Final Draft (`.fdx`), Open Screenplay
//! Format (`.osf`, and inside Fade In's `.fadein`), Word (`.docx`), and
//! OpenDocument (`.odt`). Also the HTML inside Celtx projects.

use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use super::{ElementKind, Error, Kind, Paragraph, Result};

/// An XML element or text, with namespace prefixes left off names.
enum Node {
    Start {
        name: String,
        attrs: Vec<(String, String)>,
    },
    End {
        name: String,
    },
    Text(String),
}

/// Reads XML into a flat list of nodes. Empty elements are a start followed
/// by an end.
fn nodes(xml: &str) -> Result<Vec<Node>> {
    let mut reader = Reader::from_str(xml);
    let mut nodes = Vec::new();
    loop {
        let event = reader
            .read_event()
            .map_err(|e| Error::Malformed(e.to_string()))?;
        match event {
            Event::Start(e) => nodes.push(start(&e)),
            Event::Empty(e) => {
                let node = start(&e);
                if let Node::Start { name, .. } = &node {
                    let name = name.clone();
                    nodes.push(node);
                    nodes.push(Node::End { name });
                }
            }
            Event::End(e) => nodes.push(Node::End {
                name: e.local_name().as_ref().to_owned(),
            }),
            Event::Text(e) => nodes.push(Node::Text(e.into_inner().into_owned())),
            Event::CData(e) => nodes.push(Node::Text(e.into_inner().into_owned())),
            Event::GeneralRef(e) => {
                let resolved = match e.resolve_char_ref() {
                    Ok(Some(c)) => Some(c),
                    _ => match &*e {
                        "amp" => Some('&'),
                        "lt" => Some('<'),
                        "gt" => Some('>'),
                        "quot" => Some('"'),
                        "apos" => Some('\''),
                        _ => None,
                    },
                };
                if let Some(c) = resolved {
                    nodes.push(Node::Text(c.to_string()));
                }
            }
            Event::Eof => return Ok(nodes),
            _ => {}
        }
    }
}

fn start(e: &BytesStart) -> Node {
    let attrs = e
        .attributes()
        .flatten()
        .map(|a| {
            let value = a
                .normalized_value(XmlVersion::Implicit1_0)
                .unwrap_or(a.value)
                .into_owned();
            (a.key.local_name().as_ref().to_owned(), value)
        })
        .collect();
    Node::Start {
        name: e.local_name().as_ref().to_owned(),
        attrs,
    }
}

fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

/// Whether a style name is a scene heading style, such as `Scene Heading`,
/// `SceneHeading`, or `Slugline`.
fn is_heading_style(style: &str) -> bool {
    // OpenDocument writes spaces in style names as `_20_`.
    let style: String = style
        .replace("_20_", " ")
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_lowercase();
    style.contains("sceneheading") || style.contains("slugline") || style == "sceneheader"
}

/// How a paragraph style marks its paragraphs: as a scene heading, as
/// another element of a screenplay, or not at all.
fn style_kind(style: &str) -> Option<Kind> {
    if is_heading_style(style) {
        Some(Kind::Heading)
    } else {
        ElementKind::from_style(style).map(Kind::Element)
    }
}

/// Final Draft: `<Paragraph Type="Scene Heading" Number="12">` in the
/// script's `<Content>`, with the scene's summary in its `<SceneProperties>`.
/// The `<TitlePage>` after it has a `<Content>` too, which is no scene's.
pub fn final_draft(xml: &str) -> Result<Vec<Paragraph>> {
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut path: Vec<String> = Vec::new();
    let mut titles = 0usize;
    for node in nodes(xml)? {
        match node {
            Node::Start { name, .. } if name == "TitlePage" => titles += 1,
            Node::End { name } if name == "TitlePage" => titles = titles.saturating_sub(1),
            _ if titles > 0 => {}
            Node::Start { name, attrs } => {
                // Two characters speaking at once are paragraphs inside an
                // empty one, which is no paragraph of the script.
                if name == "DualDialogue"
                    && paragraphs.last().is_some_and(|p| p.text.trim().is_empty())
                {
                    paragraphs.pop();
                }
                if name == "Paragraph"
                    && (path.last()).is_some_and(|p| p == "Content" || p == "DualDialogue")
                {
                    let kind = match attr(&attrs, "Type") {
                        Some("Scene Heading") => Kind::Heading,
                        style => Kind::Element(
                            style
                                .and_then(ElementKind::from_style)
                                .unwrap_or(ElementKind::Action),
                        ),
                    };
                    paragraphs.push(Paragraph {
                        text: String::new(),
                        kind,
                        number: attr(&attrs, "Number")
                            .map(str::trim)
                            .filter(|n| !n.is_empty())
                            .map(str::to_owned),
                        synopsis: String::new(),
                    });
                }
                if name == "Paragraph"
                    && path.iter().any(|p| p == "Summary")
                    && let Some(p) = paragraphs.last_mut()
                    && !p.synopsis.is_empty()
                {
                    p.synopsis.push('\n');
                }
                path.push(name);
            }
            Node::End { .. } => {
                path.pop();
            }
            Node::Text(text) => {
                let in_content = path.iter().any(|p| p == "Content");
                let in_text = path.last().is_some_and(|p| p == "Text");
                if !in_content || !in_text {
                    continue;
                }
                let Some(paragraph) = paragraphs.last_mut() else {
                    continue;
                };
                if path.iter().any(|p| p == "Summary") {
                    paragraph.synopsis.push_str(&text);
                } else if !path.iter().any(|p| p == "SceneProperties") {
                    paragraph.text.push_str(&text);
                }
            }
        }
    }
    Ok(paragraphs)
}

/// Open Screenplay Format, used by Fade In: `<para>` elements whose `<style>`
/// names their base style, with their words in `<text>` elements.
pub fn open_screenplay(xml: &str) -> Result<Vec<Paragraph>> {
    let mut paragraphs = Vec::new();
    let mut path: Vec<String> = Vec::new();
    for node in nodes(xml)? {
        match node {
            Node::Start { name, attrs } => {
                if name == "para" {
                    paragraphs.push(Paragraph {
                        text: String::new(),
                        kind: Kind::Unmarked,
                        number: attr(&attrs, "number")
                            .map(str::trim)
                            .filter(|n| !n.is_empty())
                            .map(str::to_owned),
                        synopsis: String::new(),
                    });
                } else if name == "style"
                    && path.last().is_some_and(|p| p == "para")
                    && let Some(paragraph) = paragraphs.last_mut()
                {
                    let base = attrs
                        .iter()
                        .filter(|(key, _)| key.starts_with("base"))
                        .map(|(_, value)| value.as_str())
                        .next();
                    if let Some(base) = base {
                        paragraph.kind =
                            style_kind(base).unwrap_or(Kind::Element(ElementKind::Action));
                    }
                }
                path.push(name);
            }
            Node::End { .. } => {
                path.pop();
            }
            Node::Text(text) => {
                if path.last().is_some_and(|p| p == "text")
                    && path.iter().any(|p| p == "para")
                    && let Some(paragraph) = paragraphs.last_mut()
                {
                    paragraph.text.push_str(&text);
                }
            }
        }
    }
    Ok(paragraphs)
}

/// Word: `<w:p>` paragraphs, with their words in `<w:t>` runs. A paragraph
/// styled as a scene heading, character, dialogue, and so on is one, as
/// screenwriting software exports it; others are read as text.
pub fn word(xml: &str) -> Result<Vec<Paragraph>> {
    let mut paragraphs = Vec::new();
    let mut path: Vec<String> = Vec::new();
    let mut current: Option<Paragraph> = None;
    for node in nodes(xml)? {
        match node {
            Node::Start { name, attrs } => {
                let in_run = path.last().is_some_and(|p| p == "r");
                match name.as_str() {
                    "p" => {
                        current = Some(Paragraph {
                            text: String::new(),
                            kind: Kind::Unmarked,
                            number: None,
                            synopsis: String::new(),
                        });
                    }
                    "pStyle" => {
                        if let (Some(p), Some(kind)) =
                            (&mut current, attr(&attrs, "val").and_then(style_kind))
                        {
                            p.kind = kind;
                        }
                    }
                    "tab" if in_run => push(&mut current, "\t"),
                    "br" | "cr" if in_run => push(&mut current, "\n"),
                    _ => {}
                }
                path.push(name);
            }
            Node::End { name } => {
                path.pop();
                if name == "p"
                    && let Some(p) = current.take()
                {
                    paragraphs.push(p);
                }
            }
            Node::Text(text) => {
                if path.last().is_some_and(|p| p == "t") {
                    push(&mut current, &text);
                }
            }
        }
    }
    Ok(paragraphs)
}

/// OpenDocument text: `<text:p>` and `<text:h>` paragraphs.
pub fn open_document(xml: &str) -> Result<Vec<Paragraph>> {
    let mut paragraphs = Vec::new();
    let mut path: Vec<String> = Vec::new();
    let mut current: Option<Paragraph> = None;
    for node in nodes(xml)? {
        match node {
            Node::Start { name, attrs } => {
                let in_paragraph = current.is_some();
                match name.as_str() {
                    "p" | "h" if !in_paragraph => {
                        let kind = attr(&attrs, "style-name").and_then(style_kind);
                        current = Some(Paragraph {
                            text: String::new(),
                            kind: kind.unwrap_or(Kind::Unmarked),
                            number: None,
                            synopsis: String::new(),
                        });
                    }
                    "s" if in_paragraph => {
                        // The count comes from the file, so a huge one must
                        // not exhaust memory; no script needs a longer run.
                        const MOST_SPACES: usize = 1000;
                        let count = attr(&attrs, "c")
                            .and_then(|c| c.parse().ok())
                            .unwrap_or(1)
                            .min(MOST_SPACES);
                        push(&mut current, &" ".repeat(count));
                    }
                    "tab" if in_paragraph => push(&mut current, "\t"),
                    "line-break" if in_paragraph => push(&mut current, "\n"),
                    _ => {}
                }
                path.push(name);
            }
            Node::End { name } => {
                path.pop();
                let closes = !path.iter().any(|p| p == "p" || p == "h");
                if (name == "p" || name == "h")
                    && closes
                    && let Some(p) = current.take()
                {
                    paragraphs.push(p);
                }
            }
            Node::Text(text) => {
                let skipped = path.iter().any(|p| p == "annotation" || p == "note");
                if !skipped {
                    push(&mut current, &text);
                }
            }
        }
    }
    Ok(paragraphs)
}

fn push(paragraph: &mut Option<Paragraph>, text: &str) {
    if let Some(p) = paragraph {
        p.text.push_str(text);
    }
}

/// The text of an HTML page, one line for each block.
pub fn html_text(html: &str) -> String {
    let lines: Vec<String> = html_blocks(html).into_iter().map(|b| b.text).collect();
    lines.join("\n")
}

/// Celtx: an HTML page whose paragraphs have the class of the element they
/// are, such as `sceneheading`. Text of no such class is read as lines.
pub fn celtx(html: &str) -> Vec<Paragraph> {
    html_blocks(html)
        .into_iter()
        .map(|block| Paragraph {
            text: block.text,
            kind: style_kind(&block.class).unwrap_or(Kind::Unmarked),
            number: None,
            synopsis: String::new(),
        })
        .collect()
}

/// A run of an HTML page's text with no block's tag in it.
#[derive(Default)]
struct Block {
    /// The class of the paragraph it is in, or empty.
    class: String,
    text: String,
}

/// The value of `name` among a tag's attributes, or nothing.
fn html_attr<'a>(tag: &'a str, name: &str) -> &'a str {
    // Only ASCII is folded, so byte positions stay those of `tag`.
    let folded = tag.to_ascii_lowercase();
    let Some(at) = folded
        .match_indices(name)
        .map(|(at, _)| at)
        .find(|&at| at > 0 && folded.as_bytes()[at - 1].is_ascii_whitespace())
    else {
        return "";
    };
    let Some(value) = tag[at + name.len()..].trim_start().strip_prefix('=') else {
        return "";
    };
    let value = value.trim_start();
    match value.chars().next() {
        Some(quote @ ('"' | '\'')) => value[1..].split(quote).next().unwrap_or_default(),
        _ => value.split(char::is_whitespace).next().unwrap_or_default(),
    }
}

/// The blocks of text of an HTML page. Read without an XML parser, since
/// HTML need not be well formed.
fn html_blocks(html: &str) -> Vec<Block> {
    const BLOCKS: &[&str] = &[
        "p", "div", "br", "li", "tr", "h1", "h2", "h3", "h4", "h5", "h6", "pre", "table",
    ];
    let mut blocks = Vec::new();
    let mut block = Block::default();
    let mut rest = html;
    while let Some(open) = rest.find('<') {
        block.text.push_str(&decode_entities(&rest[..open]));
        // A tag left open runs to the end of the page.
        let (tag, tag_end) = match rest[open + 1..].find('>') {
            Some(close) => (&rest[open + 1..open + 1 + close], open + close + 2),
            None => (&rest[open + 1..], rest.len()),
        };
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect::<String>()
            .to_lowercase();
        rest = &rest[tag_end..];
        if (name == "script" || name == "style") && !tag.starts_with('/') {
            let close = format!("</{name}");
            // Only ASCII is folded, so byte positions stay those of `rest`.
            let end = rest.to_ascii_lowercase().find(&close).unwrap_or(rest.len());
            rest = &rest[end..];
        } else if name == "br" && matches!(style_kind(&block.class), Some(Kind::Heading)) {
            // Its lines are one heading, not one each.
            block.text.push(' ');
        } else if BLOCKS.contains(&name.as_str()) {
            // A line broken inside a paragraph is still that paragraph's.
            let class = match name.as_str() {
                "br" => block.class.clone(),
                "p" if !tag.starts_with('/') => html_attr(tag, "class").to_owned(),
                _ => String::new(),
            };
            let text = String::new();
            blocks.push(std::mem::replace(&mut block, Block { class, text }));
        }
    }
    block.text.push_str(&decode_entities(rest));
    blocks.push(block);
    blocks
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.find(';').filter(|&e| e <= 10);
        let decoded = end.and_then(|end| {
            let entity = &rest[1..end];
            let c = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                "ndash" => Some('–'),
                "mdash" => Some('—'),
                "lsquo" => Some('‘'),
                "rsquo" => Some('’'),
                "ldquo" => Some('“'),
                "rdquo" => Some('”'),
                "hellip" => Some('…'),
                _ => entity.strip_prefix('#').and_then(|n| {
                    let code = match n.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok(),
                        None => n.parse().ok(),
                    };
                    code.and_then(char::from_u32)
                }),
            };
            c.map(|c| (c, end))
        });
        match decoded {
            Some((c, end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

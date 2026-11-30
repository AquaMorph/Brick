//! Rich Text Format, which screenwriting software exports for exchange.

use super::windows_1252;

/// Destinations whose contents are not part of the document's text.
const SKIPPED: &[&str] = &[
    "fonttbl",
    "colortbl",
    "stylesheet",
    "info",
    "pict",
    "header",
    "headerl",
    "headerr",
    "headerf",
    "footer",
    "footerl",
    "footerr",
    "footerf",
    "listtable",
    "listoverridetable",
    "rsidtbl",
    "xmlnstbl",
    "generator",
    "themedata",
    "colorschememapping",
    "datastore",
    "latentstyles",
    "fldinst",
    "object",
    "footnote",
    "annotation",
];

#[derive(Clone, Copy)]
struct Group {
    skip: bool,
    /// How many characters stand in for a `\u` character in readers that do
    /// not understand it.
    fallback: usize,
}

/// The text of an RTF document, with paragraphs on their own lines.
pub fn text(bytes: &[u8]) -> String {
    let mut out = String::new();
    let mut group = Group {
        skip: false,
        fallback: 1,
    };
    let mut stack: Vec<Group> = Vec::new();
    // Fallback characters still to drop after a `\u` character.
    let mut drop = 0;
    let mut i = 0;

    while i < bytes.len() {
        let byte = bytes[i];
        i += 1;
        match byte {
            b'{' => {
                stack.push(group);
                drop = 0;
            }
            b'}' => {
                group = stack.pop().unwrap_or(group);
                drop = 0;
            }
            b'\r' | b'\n' => {}
            b'\\' => {
                let Some(&next) = bytes.get(i) else {
                    break;
                };
                if next.is_ascii_alphabetic() {
                    let start = i;
                    while bytes.get(i).is_some_and(u8::is_ascii_alphabetic) {
                        i += 1;
                    }
                    let word = String::from_utf8_lossy(&bytes[start..i]).into_owned();
                    let param_start = i;
                    if bytes.get(i) == Some(&b'-') {
                        i += 1;
                    }
                    while bytes.get(i).is_some_and(u8::is_ascii_digit) {
                        i += 1;
                    }
                    let param: Option<i32> = std::str::from_utf8(&bytes[param_start..i])
                        .ok()
                        .and_then(|p| p.parse().ok());
                    if bytes.get(i) == Some(&b' ') {
                        i += 1;
                    }
                    match word.as_str() {
                        "par" | "line" | "sect" | "page" | "row" => {
                            emit('\n', &group, &mut 0, &mut out);
                        }
                        "tab" | "cell" => emit('\t', &group, &mut 0, &mut out),
                        "emdash" => emit('—', &group, &mut drop, &mut out),
                        "endash" => emit('–', &group, &mut drop, &mut out),
                        "lquote" => emit('‘', &group, &mut drop, &mut out),
                        "rquote" => emit('’', &group, &mut drop, &mut out),
                        "ldblquote" => emit('“', &group, &mut drop, &mut out),
                        "rdblquote" => emit('”', &group, &mut drop, &mut out),
                        "bullet" => emit('•', &group, &mut drop, &mut out),
                        "uc" => group.fallback = param.unwrap_or(1).max(0) as usize,
                        "u" => {
                            // Negative values are the upper half of 16 bits.
                            let code = param.unwrap_or(0).rem_euclid(0x1_0000) as u32;
                            emit(
                                char::from_u32(code).unwrap_or('\u{FFFD}'),
                                &group,
                                &mut 0,
                                &mut out,
                            );
                            drop = group.fallback;
                        }
                        word if SKIPPED.contains(&word) => group.skip = true,
                        _ => {}
                    }
                } else {
                    i += 1;
                    match next {
                        b'\'' => {
                            let hex = bytes
                                .get(i..i + 2)
                                .and_then(|h| std::str::from_utf8(h).ok());
                            if let Some(byte) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                                emit(windows_1252(byte), &group, &mut drop, &mut out);
                            }
                            i += 2;
                        }
                        b'*' => group.skip = true,
                        b'~' => emit(' ', &group, &mut drop, &mut out),
                        b'_' => emit('-', &group, &mut drop, &mut out),
                        b'\r' | b'\n' => emit('\n', &group, &mut 0, &mut out),
                        b'-' => {}
                        other => emit(char::from(other), &group, &mut drop, &mut out),
                    }
                }
            }
            other => emit(windows_1252(other), &group, &mut drop, &mut out),
        }
    }
    out
}

/// Writes a character of text, unless it is a fallback being dropped or in a
/// skipped destination.
fn emit(c: char, group: &Group, drop: &mut usize, out: &mut String) {
    if *drop > 0 {
        *drop -= 1;
    } else if !group.skip {
        out.push(c);
    }
}

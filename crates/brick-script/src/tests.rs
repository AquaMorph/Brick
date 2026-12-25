use std::io::{Cursor, Write};

use super::*;

fn headings(scenes: &[ScriptScene]) -> Vec<&str> {
    scenes.iter().map(|s| s.heading.as_str()).collect()
}

fn numbers(scenes: &[ScriptScene]) -> Vec<Option<&str>> {
    scenes.iter().map(|s| s.number.as_deref()).collect()
}

fn zip(files: &[(&str, &str)]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, contents) in files {
        writer.start_file(*name, options).unwrap();
        writer.write_all(contents.as_bytes()).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

const FOUNTAIN: &str = "Title: The Brick
Credit: Written by
Author: Someone

/* An old scene, cut:

INT. CUT SCENE - DAY
*/

INT. KITCHEN - NIGHT #1#
= Ana finds the brick.
= It glows.

Ana opens the fridge. [[ make this funnier ]]

ANA
Int the fridge?

EXT. GARDEN - CONTINUOUS

.THE ATTIC

int./ext. car - moving #12A#

Exterior of a lie, not a heading.
EXT. NOT AFTER A BLANK LINE
";

#[test]
fn fountain_headings_numbers_and_synopses() {
    let scenes = fountain::parse(FOUNTAIN);
    assert_eq!(
        headings(&scenes),
        [
            "INT. KITCHEN - NIGHT",
            "EXT. GARDEN - CONTINUOUS",
            "THE ATTIC",
            "int./ext. car - moving"
        ]
    );
    assert_eq!(numbers(&scenes), [Some("1"), None, None, Some("12A")]);
    assert_eq!(scenes[0].synopsis, "Ana finds the brick.\nIt glows.");
    assert_eq!(scenes[1].synopsis, "");
}

#[test]
fn plain_text_falls_back_to_heading_lines() {
    // Text laid out like a printed script, with numbers both sides and no
    // blank lines.
    let text = "                                              1.
1   INT. KITCHEN - NIGHT   1
    Ana walks in.
2   EXT. GARDEN - DAY   2 *
    INT. ROOM 101 - DAY
    Interiors are hard.
";
    let scenes = parse("txt", text.as_bytes()).unwrap();
    assert_eq!(
        headings(&scenes),
        [
            "INT. KITCHEN - NIGHT",
            "EXT. GARDEN - DAY",
            "INT. ROOM 101 - DAY"
        ]
    );
    assert_eq!(numbers(&scenes), [Some("1"), Some("2"), None]);
}

#[test]
fn numbers_are_split_off_headings() {
    assert_eq!(
        split_number("12A  INT. HOUSE - DAY  12A"),
        (Some("12A".into()), "INT. HOUSE - DAY".into())
    );
    assert_eq!(
        split_number("3. EXT. ROAD"),
        (Some("3".into()), "EXT. ROAD".into())
    );
    assert_eq!(
        split_number("INT. ROOM 101"),
        (None, "INT. ROOM 101".into())
    );
    assert_eq!(
        split_number("12 Monkeys walk in"),
        (None, "12 Monkeys walk in".into())
    );
    assert!(is_heading("INTERIOR. HALL", true));
    assert!(is_heading("I/E VAN - NIGHT", true));
    assert!(!is_heading("INT.", true));
    assert!(!is_heading("Int. house", true));
    assert!(is_heading("Int. house", false));
    assert!(!is_heading("INTO THE NIGHT", true));
}

#[test]
fn final_draft() {
    let fdx = r#"<?xml version="1.0" encoding="UTF-8" standalone="no" ?>
<FinalDraft DocumentType="Script" Template="No" Version="5">
  <Content>
    <Paragraph Number="1" Type="Scene Heading">
      <SceneProperties Length="1" Page="1" Title="">
        <Summary>
          <Paragraph Type="General"><Text>Ana finds the brick.</Text></Paragraph>
        </Summary>
      </SceneProperties>
      <Text>INT. KITCHEN </Text><Text Style="Bold">- NIGHT</Text>
    </Paragraph>
    <Paragraph Type="Action"><Text>EXT. Not a heading, action.</Text></Paragraph>
    <Paragraph Type="Scene Heading"><Text>EXT. BARN &amp; FIELD - DAY</Text></Paragraph>
  </Content>
  <TitlePage><Content>
    <Paragraph Type="Scene Heading"><Text>INT. TITLE PAGE</Text></Paragraph>
    <Paragraph Type="Action"><Text>by the writer</Text></Paragraph>
  </Content></TitlePage>
</FinalDraft>"#;
    let scenes = parse("fdx", fdx.as_bytes()).unwrap();
    assert_eq!(
        headings(&scenes),
        ["INT. KITCHEN - NIGHT", "EXT. BARN & FIELD - DAY"]
    );
    // Nor are its other lines part of the last scene (DT13).
    assert!(scenes[1].body.is_empty(), "{:?}", scenes[1].body);
    assert_eq!(numbers(&scenes), [Some("1"), None]);
    assert_eq!(scenes[0].synopsis, "Ana finds the brick.");
}

#[test]
fn final_draft_dual_dialogue() {
    let line = |kind: &str, text: &str| {
        format!(r#"<Paragraph Type="{kind}"><Text>{text}</Text></Paragraph>"#)
    };
    let fdx = format!(
        "<FinalDraft><Content>{}<Paragraph><DualDialogue>{}{}{}{}</DualDialogue></Paragraph>{}</Content></FinalDraft>",
        line("Scene Heading", "INT. KITCHEN"),
        line("Character", "ANA"),
        line("Dialogue", "Look!"),
        line("Character", "BEN"),
        line("Dialogue", "Where?"),
        line("Action", "They run."),
    );
    let scenes = parse("fdx", fdx.as_bytes()).unwrap();
    let body: Vec<_> = (scenes[0].body.iter())
        .map(|e| (e.kind, e.text.as_str()))
        .collect();
    assert_eq!(
        body,
        [
            (ElementKind::Character, "ANA"),
            (ElementKind::Dialogue, "Look!"),
            (ElementKind::Character, "BEN"),
            (ElementKind::Dialogue, "Where?"),
            (ElementKind::Action, "They run."),
        ]
    );
}

#[test]
fn fade_in_and_open_screenplay_format() {
    let osf = r#"<?xml version="1.0" encoding="UTF-8"?>
<document type="Open Screenplay Format document" version="40">
  <paragraphs>
    <para number="4"><style basestylename="Scene Heading"/><text>INT. LAB - NIGHT</text></para>
    <para><style basestylename="Action"/><text>INT. not a heading</text></para>
    <para><style basestyle="Scene Heading"/><text>EXT. ROOF</text><text> - DAWN</text></para>
  </paragraphs>
</document>"#;
    let scenes = parse("osf", osf.as_bytes()).unwrap();
    assert_eq!(headings(&scenes), ["INT. LAB - NIGHT", "EXT. ROOF - DAWN"]);
    assert_eq!(numbers(&scenes), [Some("4"), None]);

    let fadein = zip(&[("document.xml", osf)]);
    assert_eq!(parse("fadein", &fadein).unwrap(), scenes);
}

#[test]
fn highland_and_celtx_archives() {
    let highland = zip(&[
        ("Script.textbundle/info.json", "{}"),
        (
            "Script.textbundle/text.md",
            "INT. BARN - DAY\n\nHay.\n\nEXT. FIELD - DAY\n",
        ),
    ]);
    let scenes = parse("highland", &highland).unwrap();
    assert_eq!(headings(&scenes), ["INT. BARN - DAY", "EXT. FIELD - DAY"]);

    let celtx = zip(&[(
        "script-1.html",
        "<html><head><style>p { x: y }</style></head><body>\
         <p class=\"sceneheading\">INT. MILL &ndash; DAY</p>\
         <p class=\"action\">Wheels turn.</p>\
         <p class=\"sceneheading\">EXT. RIVER&nbsp;- NIGHT</p></body></html>",
    )]);
    let scenes = parse("celtx", &celtx).unwrap();
    assert_eq!(headings(&scenes), ["INT. MILL – DAY", "EXT. RIVER - NIGHT"]);
}

/// DT10: Celtx says what each paragraph is, so a heading is one however it
/// starts, and a name in capitals is only one where it says so.
#[test]
fn celtx_paragraphs_are_what_their_class_says() {
    let celtx = zip(&[(
        "script-1.html",
        "<p class=\"sceneheading\">THE ATTIC<br>AT NIGHT<br></p>\
         <P CLASS='action'>INT. is short for interior.</P>\
         <p id=\"class\" class=character>ANA</p>\
         <p class=\"dialogue\">Who is<br/>there?</p>\
         <p>Loose words.</p>",
    )]);
    let scenes = parse("celtx", &celtx).unwrap();
    // One over two lines is still one.
    assert_eq!(headings(&scenes), ["THE ATTIC AT NIGHT"]);
    let elements: Vec<(ElementKind, &str)> = scenes[0]
        .body
        .iter()
        .map(|e| (e.kind, e.text.as_str()))
        .collect();
    assert_eq!(
        elements,
        [
            (ElementKind::Action, "INT. is short for interior."),
            (ElementKind::Character, "ANA"),
            (ElementKind::Dialogue, "Who is"),
            (ElementKind::Dialogue, "there?"),
            (ElementKind::Action, "Loose words."),
        ]
    );
}

/// B12: an archive that unpacks to more than any script is given up on
/// rather than read into memory.
#[test]
fn an_archive_that_unpacks_to_too_much_is_refused() {
    let endless = " ".repeat(MAX_SCRIPT as usize + 1);
    let docx = zip(&[("word/document.xml", &endless)]);
    assert!(matches!(parse("docx", &docx), Err(Error::TooLarge)));
}

#[test]
fn word_documents() {
    let document = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p><w:pPr><w:tabs><w:tab w:val="left" w:pos="720"/></w:tabs></w:pPr>
      <w:r><w:t>1</w:t></w:r><w:r><w:tab/><w:t xml:space="preserve">INT. KITCHEN - </w:t></w:r><w:r><w:t>NIGHT</w:t></w:r>
    </w:p>
    <w:p><w:r><w:t>Ana walks in.</w:t></w:r></w:p>
    <w:p><w:pPr><w:pStyle w:val="SceneHeading"/></w:pPr><w:r><w:t>The attic</w:t></w:r></w:p>
    <w:p><w:r><w:delText>EXT. DELETED</w:delText></w:r></w:p>
  </w:body>
</w:document>"#;
    let docx = zip(&[
        ("[Content_Types].xml", "<Types/>"),
        ("word/document.xml", document),
    ]);
    let scenes = parse("docx", &docx).unwrap();
    assert_eq!(headings(&scenes), ["INT. KITCHEN - NIGHT", "The attic"]);
    assert_eq!(numbers(&scenes), [Some("1"), None]);
}

#[test]
fn open_document_text() {
    let content = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
    xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0">
  <office:body><office:text>
    <text:p text:style-name="Scene_20_Heading">The attic</text:p>
    <text:p text:style-name="P1">EXT.<text:s/>YARD<text:s text:c="2"/>- <text:span>DAY</text:span></text:p>
    <text:p>Action.<text:line-break/>INT. SHED - NIGHT</text:p>
  </office:text></office:body>
</office:document-content>"#;
    let odt = zip(&[
        ("mimetype", "application/vnd.oasis.opendocument.text"),
        ("content.xml", content),
    ]);
    let scenes = parse("odt", &odt).unwrap();
    assert_eq!(
        headings(&scenes),
        ["The attic", "EXT. YARD - DAY", "INT. SHED - NIGHT"]
    );
}

#[test]
fn open_document_huge_space_run() {
    for count in ["99999999999999", "18446744073709551615"] {
        let content = format!(r#"<text:p>INT. SHED<text:s text:c="{count}"/>- NIGHT</text:p>"#);
        let odt = zip(&[("content.xml", content.as_str())]);
        let scenes = parse("odt", &odt).unwrap();
        assert_eq!(scenes.len(), 1);
    }
}

#[test]
fn rich_text_format() {
    let rtf = br"{\rtf1\ansi\ansicpg1252\uc1{\fonttbl{\f0 Courier;}}{\colortbl;\red0\green0\blue0;}
{\*\generator Some Writer;}{\info{\title INT. NOT A SCENE}}
\pard 1\tab INT. CAF\'c9 \endash  NIGHT\tab 1\par
\pard Ana sips \u8220?tea\u8221?.\par
\pard EXT. STREET {\b - DAY}\line Rain.\par}";
    let scenes = parse("rtf", rtf).unwrap();
    assert_eq!(
        headings(&scenes),
        ["INT. CAFÉ – NIGHT", "EXT. STREET - DAY"]
    );
    assert_eq!(numbers(&scenes), [Some("1"), None]);
    assert!(rtf::text(rtf).contains("Ana sips “tea”."));
}

/// A PDF with a page for each of `pages`, drawn by its content stream, with
/// `page` in each page's dictionary. Courier is `/F1`, not embedded.
fn pdf(page: &str, pages: &[&str]) -> Vec<u8> {
    let kids: Vec<String> = (0..pages.len())
        .map(|i| format!("{} 0 R", 4 + 2 * i))
        .collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} /MediaBox [0 0 612 792] \
             /Resources << /Font << /F1 3 0 R >> >> >>",
            kids.join(" "),
            pages.len()
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>".to_owned(),
    ];
    for (i, content) in pages.iter().enumerate() {
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /Contents {} 0 R {page} >>",
            5 + 2 * i
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ));
    }
    let mut pdf = "%PDF-1.4\n".to_owned();
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for (i, object) in objects.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", pdf.len());
        pdf += &format!("{} 0 obj\n{object}\nendobj\n", i + 1);
    }
    let start = pdf.len();
    pdf += &format!(
        "{table}trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n",
        objects.len() + 1
    );
    pdf.into_bytes()
}

#[test]
fn pdf_documents() {
    let read = pdf(
        "",
        &[
            "BT /F1 12 Tf 72 700 Td (1   INT. KITCHEN - NIGHT   1) Tj ET
             BT /F1 12 Tf 72 676 Td (Ana walks in and) Tj 0 -12 Td (sits.) Tj ET",
            "BT /F1 12 Tf 72 700 Td (2   EXT. GARDEN - DAY   2) Tj ET",
        ],
    );
    let scenes = parse("pdf", &read).unwrap();
    assert_eq!(
        headings(&scenes),
        ["INT. KITCHEN - NIGHT", "EXT. GARDEN - DAY"]
    );
    assert_eq!(numbers(&scenes), [Some("1"), Some("2")]);
    assert_eq!(scenes[0].body[0].text, "Ana walks in and sits.");

    assert!(matches!(
        parse("pdf", b"not a pdf"),
        Err(Error::Malformed(_))
    ));
}

#[test]
fn pdf_words_and_lines() {
    let text = |page, content| pdf::text(&pdf(page, &[content])).unwrap();
    // Words are often set apart by moving along rather than with a space,
    // and letters moved a little to fit each other.
    assert_eq!(
        text(
            "",
            "BT /F1 12 Tf 72 700 Td [(INT.) -600 (K) 40 (IT) -90 (CHEN)] TJ ET"
        ),
        "INT. KITCHEN"
    );
    assert_eq!(
        text(
            "",
            "BT /F1 12 Tf 72 700 Td (ANA) Tj 28.8 0 Td (WAITS) Tj ET"
        ),
        "ANA WAITS"
    );
    // Bold drawn by filling and outlining, or by drawing twice.
    assert_eq!(
        text("", "BT /F1 12 Tf 2 Tr 72 700 Td (INT. CAR) Tj ET"),
        "INT. CAR"
    );
    assert_eq!(
        text(
            "",
            "BT /F1 12 Tf 72 700 Td (INT. CAR) Tj 0 0 Td (INT. CAR) Tj ET"
        ),
        "INT. CAR"
    );
    // A page stored on its side.
    assert_eq!(
        text(
            "/Rotate 90",
            "BT /F1 12 Tf 0 1 -1 0 72 72 Tm (Ana) Tj 0 -12 Td (sits.) Tj ET"
        ),
        "Ana\nsits."
    );
}

#[test]
fn unknown_formats_and_scriptless_files_are_refused() {
    let read = |path: &str, bytes: &[u8]| read_bytes(Path::new(path), bytes);
    assert!(
        matches!(read("script.pages", b"INT. HOUSE - DAY"), Err(Error::Unsupported(e)) if e == "pages")
    );
    assert!(matches!(
        read("notes.fountain", b"Just some notes.\n"),
        Err(Error::NoScenes)
    ));
    assert_eq!(
        headings(&read("old.TXT", b"INT. CAF\xC9 - DAY\n").unwrap()),
        ["INT. CAFÉ - DAY"]
    );
}

// Scene text (DT12)

fn body(scene: &ScriptScene) -> Vec<(ElementKind, &str)> {
    scene
        .body
        .iter()
        .map(|e| (e.kind, e.text.as_str()))
        .collect()
}

#[test]
fn fountain_scenes_keep_their_text() {
    let scenes = fountain::parse(FOUNTAIN);
    assert_eq!(
        body(&scenes[0]),
        [
            (ElementKind::Action, "Ana opens the fridge."),
            (ElementKind::Character, "ANA"),
            (ElementKind::Dialogue, "Int the fridge?"),
        ]
    );
    assert!(body(&scenes[1]).is_empty());
    assert_eq!(
        body(&scenes[3]),
        [(
            ElementKind::Action,
            "Exterior of a lie, not a heading.\nEXT. NOT AFTER A BLANK LINE"
        )]
    );

    let speech = fountain::parse(
        "EXT. ROOF - DAWN

# Act one

BOB (V.O.) ^
(quietly)
It is *very* high.
~La la la

!LOUD NOISES.

CUT TO:

> THE END <
",
    );
    assert_eq!(
        body(&speech[0]),
        [
            (ElementKind::Character, "BOB (V.O.)"),
            (ElementKind::Parenthetical, "(quietly)"),
            (ElementKind::Dialogue, "It is very high.\nLa la la"),
            (ElementKind::Action, "LOUD NOISES."),
            (ElementKind::Transition, "CUT TO:"),
            (ElementKind::Action, "THE END"),
        ]
    );
}

#[test]
fn printed_scripts_are_told_apart_by_how_they_are_written() {
    let text = "                                              1.
    FADE IN:

1   INT. KITCHEN - NIGHT   1

    Ana walks in. She looks
    around.

                      ANA
                (whispering)
          Is anyone
          home?
    The fridge hums.

                                        CUT TO:
                                              2.
2   EXT. GARDEN - DAY   2 *
";
    let scenes = from_lines(text.lines(), true);
    assert_eq!(
        headings(&scenes),
        ["INT. KITCHEN - NIGHT", "EXT. GARDEN - DAY"]
    );
    assert_eq!(
        body(&scenes[0]),
        [
            (ElementKind::Action, "Ana walks in. She looks around."),
            (ElementKind::Character, "ANA"),
            (ElementKind::Parenthetical, "(whispering)"),
            (ElementKind::Dialogue, "Is anyone home?"),
            (ElementKind::Action, "The fridge hums."),
            (ElementKind::Transition, "CUT TO:"),
        ]
    );
    assert!(scenes[1].body.is_empty());

    // Formats that keep paragraphs end a speech with its dialogue.
    let html = "<p>INT. MILL - DAY</p><p>Wheels turn.</p><p>MILLER (O.S.)</p>\
        <p>(calling)</p><p>Lunch!</p><p>Nobody comes.</p>";
    let scenes = parse("html", html.as_bytes()).unwrap();
    assert_eq!(
        body(&scenes[0]),
        [
            (ElementKind::Action, "Wheels turn."),
            (ElementKind::Character, "MILLER (O.S.)"),
            (ElementKind::Parenthetical, "(calling)"),
            (ElementKind::Dialogue, "Lunch!"),
            (ElementKind::Action, "Nobody comes."),
        ]
    );
}

#[test]
fn marked_formats_keep_their_elements() {
    let fdx = r#"<FinalDraft><Content>
    <Paragraph Type="Scene Heading"><Text>INT. LAB - NIGHT</Text></Paragraph>
    <Paragraph Type="Action"><Text>Sparks.</Text></Paragraph>
    <Paragraph Type="Character"><Text>IDA</Text></Paragraph>
    <Paragraph Type="Parenthetical"><Text>(to herself)</Text></Paragraph>
    <Paragraph Type="Dialogue"><Text>It works.</Text></Paragraph>
    <Paragraph Type="Transition"><Text>SMASH CUT TO:</Text></Paragraph>
</Content></FinalDraft>"#;
    let expected = [
        (ElementKind::Action, "Sparks."),
        (ElementKind::Character, "IDA"),
        (ElementKind::Parenthetical, "(to herself)"),
        (ElementKind::Dialogue, "It works."),
        (ElementKind::Transition, "SMASH CUT TO:"),
    ];
    let scenes = parse("fdx", fdx.as_bytes()).unwrap();
    assert_eq!(body(&scenes[0]), expected);

    let paragraph = |style: &str, text: &str| {
        format!(
            r#"<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
        )
    };
    let document = format!(
        r#"<w:document xmlns:w="w"><w:body>{}{}{}{}{}{}</w:body></w:document>"#,
        paragraph("SceneHeading", "INT. LAB - NIGHT"),
        paragraph("Action", "Sparks."),
        paragraph("Character", "IDA"),
        paragraph("Parenthetical", "(to herself)"),
        paragraph("Dialogue", "It works."),
        paragraph("Transition", "SMASH CUT TO:"),
    );
    let docx = zip(&[("word/document.xml", &document)]);
    let scenes = parse("docx", &docx).unwrap();
    assert_eq!(body(&scenes[0]), expected);
}

// Malformed files (found by fuzzing)

#[test]
fn html_with_text_that_changes_length_in_lower_case_or_an_unclosed_tag() {
    // A tag left open at a character of several bytes.
    assert_eq!(xml::html_text("Û<jÕ"), "Û");
    assert!(matches!(parse("html", b"\xdb<j\xd5"), Ok(scenes) if scenes.is_empty()));
    // `İ` is longer in lower case, which moved where a script ends.
    let html = "<script>İİİ</SCRIPT><p>INT. MILL - DAY</p>";
    assert_eq!(xml::html_text(html).trim(), "INT. MILL - DAY");
    assert_eq!(xml::html_text("<style>İ<é"), "");
}

/// The fuzz targets start from these seeds, so each must be a script that is
/// read as one: a seed that fails early leaves the fuzzer guessing at the
/// format.
#[test]
fn fuzz_seeds_are_scripts() {
    let entries = [
        ("docx", "word/document.xml"),
        ("odt", "content.xml"),
        ("fadein", "document.xml"),
        ("highland", "script.fountain"),
        ("celtx", "script.html"),
    ];
    let seeds = Path::new(env!("CARGO_MANIFEST_DIR")).join("fuzz/seeds");
    let mut read = 0;
    for target in std::fs::read_dir(seeds).unwrap() {
        let target = target.unwrap().path();
        let extension = target.file_name().unwrap().to_str().unwrap().to_owned();
        let entry = entries.iter().find(|(e, _)| *e == extension).map(|e| e.1);
        for seed in std::fs::read_dir(&target).unwrap() {
            let seed = seed.unwrap().path();
            let data = std::fs::read(&seed).unwrap();
            // The first byte of an archive seed says whether the rest is the
            // archive or the file inside one (see `fuzz/src/lib.rs`).
            let data = match (entry, data.split_first()) {
                (Some(entry), Some((flag, rest))) if flag & 1 == 1 => {
                    zip(&[(entry, std::str::from_utf8(rest).unwrap())])
                }
                (Some(_), Some((_, rest))) => rest.to_vec(),
                _ => data,
            };
            let scenes =
                parse(&extension, &data).unwrap_or_else(|e| panic!("{}: {e:?}", seed.display()));
            assert!(scenes.len() >= 2, "{}: {scenes:?}", seed.display());
            read += 1;
        }
    }
    assert_eq!(read, 19);
}

#[test]
fn pdf_page_that_is_its_own_parent() {
    let seed = Path::new(env!("CARGO_MANIFEST_DIR")).join("fuzz/seeds/pdf/script.pdf");
    let pdf = std::fs::read_to_string(seed).unwrap();
    assert_eq!(parse("pdf", pdf.as_bytes()).unwrap().len(), 2);
    // Without a MediaBox of its own the page inherits one, from itself. Both
    // keep their length, so the cross reference table still holds.
    let cyclic = pdf
        .replace("/Parent 2 0 R", "/Parent 3 0 R")
        .replace("/MediaBox", "/MediaBoz");
    assert_ne!(cyclic, pdf);
    assert_eq!(parse("pdf", cyclic.as_bytes()).unwrap().len(), 2);
}

use std::io::{Cursor, Write};

use super::*;
use crate::project::{FrameRate, Project, ScriptLink};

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
  </Content></TitlePage>
</FinalDraft>"#;
    let scenes = parse("fdx", fdx.as_bytes()).unwrap();
    assert_eq!(
        headings(&scenes),
        [
            "INT. KITCHEN - NIGHT",
            "EXT. BARN & FIELD - DAY",
            "INT. TITLE PAGE"
        ]
    );
    assert_eq!(numbers(&scenes), [Some("1"), None, None]);
    assert_eq!(scenes[0].synopsis, "Ana finds the brick.");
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

#[test]
fn pdf_documents() {
    use pdf_extract::content::{Content, Operation};
    use pdf_extract::{Document, Object, Stream, dictionary};

    let lines = [
        "1   INT. KITCHEN - NIGHT   1",
        "Ana walks in.",
        "2   EXT. GARDEN - DAY   2",
    ];
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Courier",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! { "F1" => font_id },
    });
    let mut operations = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        operations.extend([
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 12.into()]),
            Operation::new("Td", vec![72.into(), (700 - 24 * i as i64).into()]),
            Operation::new("Tj", vec![Object::string_literal(*line)]),
            Operation::new("ET", vec![]),
        ]);
    }
    let content = Content { operations };
    let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "Contents" => content_id,
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
            "Resources" => resources_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    let mut pdf = Vec::new();
    doc.save_to(&mut pdf).unwrap();

    let scenes = parse("pdf", &pdf).unwrap();
    assert_eq!(
        headings(&scenes),
        ["INT. KITCHEN - NIGHT", "EXT. GARDEN - DAY"]
    );
    assert_eq!(numbers(&scenes), [Some("1"), Some("2")]);

    assert!(matches!(
        parse("pdf", b"not a pdf"),
        Err(Error::Unreadable(_))
    ));
}

#[test]
fn unknown_formats_and_scriptless_files_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let doc = dir.path().join("script.pages");
    std::fs::write(&doc, "INT. HOUSE - DAY").unwrap();
    assert!(matches!(read(&doc), Err(Error::Unsupported(e)) if e == "pages"));
    let empty = dir.path().join("notes.fountain");
    std::fs::write(&empty, "Just some notes.\n").unwrap();
    assert!(matches!(read(&empty), Err(Error::NoScenes)));
    let latin1 = dir.path().join("old.TXT");
    std::fs::write(&latin1, b"INT. CAF\xC9 - DAY\n").unwrap();
    assert_eq!(headings(&read(&latin1).unwrap()), ["INT. CAFÉ - DAY"]);
}

// Importing (DT11)

fn new_project() -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let project = Project::create(&dir.path().join("Film"), "Film", FrameRate::default()).unwrap();
    (dir, project)
}

fn scene(number: Option<&str>, heading: &str) -> ScriptScene {
    ScriptScene::new(number.map(str::to_owned), heading.to_owned())
}

fn names(project: &Project) -> Vec<&str> {
    project.scenes().iter().map(|s| s.name()).collect()
}

fn import(project: &mut Project, script: &[ScriptScene]) -> Plan {
    let plan = plan(project, script);
    apply(project, &plan).unwrap();
    plan
}

#[test]
fn import_builds_the_scene_list() {
    let (_dir, mut project) = new_project();
    let mut kitchen = scene(Some("1"), "INT. KITCHEN - NIGHT");
    kitchen.synopsis = "Ana finds the brick.".into();
    let script = [kitchen, scene(Some("2"), "EXT. GARDEN - DAY")];
    let plan = import(&mut project, &script);
    assert!(plan.scenes.iter().all(|s| s.change == Change::New));
    assert_eq!(
        names(&project),
        ["INT. KITCHEN - NIGHT", "EXT. GARDEN - DAY"]
    );
    assert_eq!(project.scenes()[0].notes(), "Ana finds the brick.");
    assert_eq!(
        project.scenes()[1].script(),
        Some(&ScriptLink {
            heading: "EXT. GARDEN - DAY".into(),
            number: Some("2".into()),
        })
    );
    assert!(
        project
            .root()
            .join("0001_INT__KITCHEN___NIGHT/scene.conf")
            .is_file()
    );

    // The link to the script is saved.
    let root = project.root().to_owned();
    drop(project);
    let project = Project::open(&root).unwrap();
    assert_eq!(
        project.scenes()[0].script().unwrap().number.as_deref(),
        Some("1")
    );

    // Importing the same script again changes nothing.
    assert!(plan_is_empty(&project, &script));
}

fn plan_is_empty(project: &Project, script: &[ScriptScene]) -> bool {
    plan(project, script).is_empty(project)
}

#[test]
fn import_updates_a_revised_script() {
    let (_dir, mut project) = new_project();
    import(
        &mut project,
        &[
            scene(Some("1"), "INT. KITCHEN - NIGHT"),
            scene(Some("2"), "EXT. GARDEN - DAY"),
            scene(Some("3"), "INT. ATTIC - NIGHT"),
            scene(Some("4"), "INT. KITCHEN - NIGHT"),
        ],
    );
    // The user works on the project: shots in the garden, a renamed attic,
    // and a scene of their own after the garden.
    let garden = project.add_shot(1, "Wide").unwrap();
    project.add_take(garden).unwrap();
    project.rename_scene(2, "Attic").unwrap();
    project.add_scene("Pickup").unwrap();
    project.move_scene(4, 2).unwrap();
    assert_eq!(
        names(&project),
        [
            "INT. KITCHEN - NIGHT",
            "EXT. GARDEN - DAY",
            "Pickup",
            "Attic",
            "INT. KITCHEN - NIGHT"
        ]
    );

    // The revision renumbers, changes the garden's time of day, moves the
    // attic first, cuts the second kitchen scene, and adds a new scene. The
    // cut scene stays after the attic it followed.
    let revision = [
        scene(Some("1"), "INT. ATTIC - NIGHT"),
        scene(Some("2"), "INT. KITCHEN - NIGHT"),
        scene(Some("3"), "EXT. GARDEN - DUSK"),
        scene(Some("4"), "EXT. STREET - NIGHT"),
    ];
    let plan = import(&mut project, &revision);
    let changes: Vec<(&str, &Change)> = plan
        .scenes
        .iter()
        .map(|s| (s.name.as_str(), &s.change))
        .collect();
    assert_eq!(
        changes,
        [
            ("Attic", &Change::Unchanged),
            ("INT. KITCHEN - NIGHT", &Change::NotInScript),
            ("INT. KITCHEN - NIGHT", &Change::Unchanged),
            (
                "EXT. GARDEN - DUSK",
                &Change::Renamed {
                    from: "EXT. GARDEN - DAY".into()
                }
            ),
            ("Pickup", &Change::NotInScript),
            ("EXT. STREET - NIGHT", &Change::New),
        ]
    );
    assert_eq!(
        names(&project),
        [
            "Attic",
            "INT. KITCHEN - NIGHT",
            "INT. KITCHEN - NIGHT",
            "EXT. GARDEN - DUSK",
            "Pickup",
            "EXT. STREET - NIGHT"
        ]
    );
    // The garden kept its shot and take through the rename and move.
    let shot = &project.scenes()[3].shots()[0];
    assert_eq!(shot.name(), "Wide");
    assert_eq!(shot.takes().len(), 1);
    assert_eq!(
        project.scenes()[2].script().unwrap().number.as_deref(),
        Some("2")
    );
    assert!(plan_is_empty(&project, &revision));
}

#[test]
fn import_adopts_scenes_named_like_the_script_and_keeps_the_active_take() {
    let (_dir, mut project) = new_project();
    project.add_scene("Opening").unwrap();
    let barn = project.add_scene("INT. BARN - DAY").unwrap();
    let shot = project.add_shot(barn, "Close").unwrap();
    let take = project.add_take(shot).unwrap();
    project.set_active(Some(take)).unwrap();

    import(
        &mut project,
        &[
            scene(None, "EXT. FIELD - DAY"),
            scene(None, "int. barn - day"),
        ],
    );
    // Opening came before the barn, which is now matched, so it stays
    // first.
    assert_eq!(
        names(&project),
        ["Opening", "EXT. FIELD - DAY", "INT. BARN - DAY"]
    );
    let active = project.active().unwrap();
    assert_eq!(active.scene, 2);
    assert_eq!(project.shot(active.shot_id()).unwrap().name(), "Close");
}

#[test]
fn long_headings_are_shortened_at_a_word() {
    let heading =
        "INT. THE VERY LONG AND WINDING CORRIDOR OF THE OLD ABANDONED BRICK FACTORY - CONTINUOUS";
    let name = import::scene_name(heading);
    assert!(name.chars().count() <= crate::project::MAX_NAME_LEN);
    assert_eq!(
        name,
        "INT. THE VERY LONG AND WINDING CORRIDOR OF THE OLD ABANDONED"
    );
    let (_dir, mut project) = new_project();
    import(&mut project, &[scene(None, heading)]);
    assert_eq!(names(&project), [name.as_str()]);
    assert_eq!(project.scenes()[0].script().unwrap().heading, heading);
    assert!(plan_is_empty(&project, &[scene(None, heading)]));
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

#[test]
fn imported_scenes_are_found_in_the_script() {
    let (_dir, mut project) = new_project();
    let script = [
        scene(Some("1"), "INT. KITCHEN - NIGHT"),
        scene(Some("2"), "EXT. GARDEN - DAY"),
        scene(Some("3"), "INT. KITCHEN - NIGHT"),
    ];
    import(&mut project, &script);
    project.add_scene("EXT. GARDEN - DAY").unwrap();
    assert_eq!(locate(&project, &script), [Some(0), Some(1), Some(2), None]);

    // A scene cut from a later draft is no longer found.
    let revision = [
        scene(Some("1"), "INT. KITCHEN - NIGHT"),
        scene(Some("2"), "EXT. GARDEN - DAY"),
    ];
    import(&mut project, &revision);
    assert_eq!(locate(&project, &revision), [Some(0), Some(1), None, None]);
}

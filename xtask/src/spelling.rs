//! Brick is written in American English (B13). `cargo xtask spelling`, the
//! `pre-commit` hook, and a test read every file git tracks, apart from
//! translations into other languages (L2) and third party files, and fail on any word spelled
//! the British way, in prose, identifiers, and file names alike.

use std::path::Path;
use std::process::Command;

/// This file lists the British spellings it looks for, so it is not read.
const SELF: &str = "xtask/src/spelling.rs";

/// Files that may spell words the British way: translations, which follow
/// their own language, all but the American English one (L2), and third party files kept as written.
fn exempt(path: &str) -> bool {
    path == SELF
        || (path.starts_with("crates/brick-i18n/locales/")
            && path.ends_with(".ftl")
            && !path.ends_with("/en-US.ftl"))
        || path.starts_with("crates/brick/fonts/")
        || path.starts_with("website/static/fonts/")
        || path == "crates/brick/third_party_licenses.tsv"
        || vendored(path)
        || path == "Cargo.lock"
}

/// Whether `path` is a published crate's source, kept as written. The notes
/// on what Brick changes in it are Brick's own.
pub fn vendored(path: &str) -> bool {
    path.starts_with("vendor/") && !path.ends_with("/BRICK.md")
}

/// Words in `-our` whose American spelling is `-or`, matched as the start
/// of a word so `colours`, `favourite`, and `neighbourhood` are caught too.
const OUR: &[&str] = &[
    "armour",
    "behaviour",
    "candour",
    "clamour",
    "colour",
    "endeavour",
    "favour",
    "flavour",
    "harbour",
    "honour",
    "humour",
    "labour",
    "neighbour",
    "odour",
    "parlour",
    "rigour",
    "rumour",
    "saviour",
    "savour",
    "splendour",
    "vapour",
    "vigour",
];

/// Stems spelled with `-ise` in British English and `-ize` in American.
const ISE: &[&str] = &[
    "author",
    "capital",
    "categor",
    "central",
    "character",
    "critic",
    "custom",
    "emphas",
    "final",
    "global",
    "initial",
    "local",
    "maxim",
    "memor",
    "minim",
    "normal",
    "optim",
    "organ",
    "priorit",
    "real",
    "recogn",
    "serial",
    "special",
    "standard",
    "summar",
    "synchron",
    "util",
    "visual",
];

/// Endings that follow an `ISE` stem.
const ISE_ENDINGS: &[&str] = &[
    "ise", "ised", "ises", "ising", "iser", "isers", "isation", "isations",
];

/// Verbs whose final `l` British English doubles before an ending.
const DOUBLE_L: &[&str] = &[
    "cancel", "channel", "counsel", "dial", "fuel", "funnel", "label", "level", "model", "panel",
    "quarrel", "rival", "shovel", "signal", "total", "travel", "tunnel",
];

/// Endings that follow a doubled `l`.
const DOUBLE_L_ENDINGS: &[&str] = &["led", "ling", "lings", "ler", "lers"];

/// Every other British spelling, with its American one.
const WORDS: &[(&str, &str)] = &[
    ("acknowledgement", "acknowledgment"),
    ("acknowledgements", "acknowledgments"),
    ("aeroplane", "airplane"),
    ("afterwards", "afterward"),
    ("ageing", "aging"),
    ("aluminium", "aluminum"),
    ("amongst", "among"),
    ("analyse", "analyze"),
    ("analysed", "analyzed"),
    ("analyser", "analyzer"),
    ("analysing", "analyzing"),
    ("analogue", "analog"),
    ("anticlockwise", "counterclockwise"),
    ("artefact", "artifact"),
    ("artefacts", "artifacts"),
    ("calibre", "caliber"),
    ("catalogue", "catalog"),
    ("catalogues", "catalogs"),
    ("centre", "center"),
    ("centred", "centered"),
    ("centres", "centers"),
    ("centring", "centering"),
    ("cheque", "check"),
    ("cosy", "cozy"),
    ("defence", "defense"),
    ("draught", "draft"),
    ("dreamt", "dreamed"),
    ("encyclopaedia", "encyclopedia"),
    ("enrol", "enroll"),
    ("enrolment", "enrollment"),
    ("fibre", "fiber"),
    ("focussed", "focused"),
    ("focusses", "focuses"),
    ("focussing", "focusing"),
    ("fulfil", "fulfill"),
    ("fulfilment", "fulfillment"),
    ("fulfils", "fulfills"),
    ("grey", "gray"),
    ("greyed", "grayed"),
    ("greying", "graying"),
    ("greyish", "grayish"),
    ("greyness", "grayness"),
    ("greys", "grays"),
    ("greyscale", "grayscale"),
    ("instalment", "installment"),
    ("jewellery", "jewelry"),
    ("judgement", "judgment"),
    ("kerb", "curb"),
    ("learnt", "learned"),
    ("licence", "license"),
    ("licenced", "licensed"),
    ("licences", "licenses"),
    ("litre", "liter"),
    ("litres", "liters"),
    ("lustre", "luster"),
    ("manoeuvre", "maneuver"),
    ("maths", "math"),
    ("metre", "meter"),
    ("metres", "meters"),
    ("mould", "mold"),
    ("offence", "offense"),
    ("orientated", "oriented"),
    ("paralyse", "paralyze"),
    ("plough", "plow"),
    ("practise", "practice"),
    ("practised", "practiced"),
    ("programme", "program"),
    ("programmes", "programs"),
    ("sceptical", "skeptical"),
    ("skilful", "skillful"),
    ("sombre", "somber"),
    ("speciality", "specialty"),
    ("spectre", "specter"),
    ("spelt", "spelled"),
    ("storey", "story"),
    ("sulphur", "sulfur"),
    ("theatre", "theater"),
    ("theatres", "theaters"),
    ("towards", "toward"),
    ("tyre", "tire"),
    ("tyres", "tires"),
    ("whilst", "while"),
    ("wilful", "willful"),
];

/// British phrases of more than one word, with their American ones.
const PHRASES: &[(&str, &str)] = &[("full stop", "period")];

/// The American spelling of `word`, written in lower case, when `word` is
/// a British one.
fn american(word: &str) -> Option<String> {
    if let Some(&(_, us)) = WORDS.iter().find(|(gb, _)| *gb == word) {
        return Some(us.to_owned());
    }
    if OUR.iter().any(|stem| word.starts_with(stem)) {
        return Some(word.replacen("our", "or", 1));
    }
    for stem in ISE {
        if let Some(ending) = word.strip_prefix(stem)
            && ISE_ENDINGS.contains(&ending)
        {
            return Some(format!("{stem}{}", ending.replacen("is", "iz", 1)));
        }
    }
    for stem in DOUBLE_L {
        if let Some(ending) = word.strip_prefix(stem)
            && DOUBLE_L_ENDINGS.contains(&ending)
        {
            return Some(format!("{stem}{}", &ending[1..]));
        }
    }
    None
}

/// The words of `text` in lower case. Identifiers are split into their
/// words too: `is_cancelling`, `DarkGrey`, and `LICENCE_RTF` are each two.
fn words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    for run in text.split(|c: char| !c.is_ascii_alphabetic()) {
        let chars: Vec<char> = run.chars().collect();
        let mut start = 0;
        for i in 1..chars.len() {
            let lower_then_upper =
                chars[i - 1].is_ascii_lowercase() && chars[i].is_ascii_uppercase();
            // The last capital of an acronym starts the next word: `HTMLParser`.
            let acronym_end = chars[i - 1].is_ascii_uppercase()
                && chars[i].is_ascii_uppercase()
                && chars.get(i + 1).is_some_and(char::is_ascii_lowercase);
            if lower_then_upper || acronym_end {
                words.push(chars[start..i].iter().collect::<String>().to_lowercase());
                start = i;
            }
        }
        if start < chars.len() {
            words.push(chars[start..].iter().collect::<String>().to_lowercase());
        }
    }
    words
}

/// Each British spelling in `text`, as `British -> American`.
fn british(text: &str) -> Vec<String> {
    let mut found: Vec<String> = words(text)
        .iter()
        .filter_map(|word| american(word).map(|us| format!("{word} -> {us}")))
        .collect();
    let lower = text.to_lowercase();
    for (gb, us) in PHRASES {
        if lower.contains(gb) {
            found.push(format!("{gb} -> {us}"));
        }
    }
    found
}

/// Runs git in `root` and returns what it prints.
pub fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(output.stdout)
}

/// Every British spelling in the files git tracks, one `path:line: ...`
/// line each, file names included. With `staged`, only the files staged
/// for the next commit are read, as they are staged rather than as they
/// are in the working tree, which is what the `pre-commit` hook commits.
fn british_in_repo(root: &Path, staged: bool) -> Result<Vec<String>, String> {
    let listing = if staged {
        git(
            root,
            &[
                "diff",
                "--cached",
                "--name-only",
                "-z",
                "--diff-filter=ACMR",
            ],
        )?
    } else {
        git(root, &["ls-files", "-z"])?
    };
    let listing =
        String::from_utf8(listing).map_err(|_| "a tracked path is not UTF-8".to_owned())?;

    let mut problems = Vec::new();
    for path in listing.split('\0').filter(|p| !p.is_empty() && !exempt(p)) {
        for found in british(path) {
            problems.push(format!("{path}: file name: {found}"));
        }
        let bytes = if staged {
            git(root, &["show", &format!(":{path}")])?
        } else {
            // A tracked file deleted but not yet staged has nothing to read.
            std::fs::read(root.join(path)).unwrap_or_default()
        };
        // Binary files, such as images and the zipped fuzz seeds, are not
        // English text.
        let Ok(text) = String::from_utf8(bytes) else {
            continue;
        };
        for (number, line) in text.lines().enumerate() {
            for found in british(line) {
                problems.push(format!("{path}:{}: {found}", number + 1));
            }
        }
    }
    Ok(problems)
}

/// Checks the files git tracks for British spellings (B13), or with
/// `staged` only the files staged for the next commit. Run by the
/// `pre-commit` hook.
pub fn run(staged: bool) -> Result<(), String> {
    let problems = british_in_repo(&crate::edsdk::workspace_root(), staged)?;
    if problems.is_empty() {
        return Ok(());
    }
    Err(format!(
        "British spellings found; use the American ones (B13):\n    {}",
        problems.join("\n    ")
    ))
}

#[test]
fn repo_is_written_in_american_english() {
    if let Err(report) = run(false) {
        panic!("{report}");
    }
}

#[test]
fn identifiers_split_into_words() {
    assert_eq!(words("is_cancelling"), ["is", "cancelling"]);
    assert_eq!(words("DarkGrey"), ["dark", "grey"]);
    assert_eq!(words("LICENCE_RTF"), ["licence", "rtf"]);
    assert_eq!(words("HTMLParser"), ["html", "parser"]);
    assert_eq!(
        words("theme-dark-grey = Dark Grey"),
        ["theme", "dark", "grey", "dark", "grey"]
    );
}

#[test]
fn british_spellings_are_found() {
    for (text, expected) in [
        ("The colour cast", "colour -> color"),
        ("fn colour_at()", "colour -> color"),
        ("neighbouring rulers", "neighbouring -> neighboring"),
        ("Favourites", "favourites -> favorites"),
        ("initialised", "initialised -> initialized"),
        ("organisation", "organisation -> organization"),
        ("Cancelled", "cancelled -> canceled"),
        ("labelling", "labelling -> labeling"),
        ("ThemeChoice::DarkGrey", "grey -> gray"),
        ("const LICENCE: &str", "licence -> license"),
        ("play_centre", "centre -> center"),
        ("must not end with a full stop", "full stop -> period"),
    ] {
        assert_eq!(british(text), [expected], "{text}");
    }
}

#[test]
fn american_and_shared_spellings_pass() {
    for text in [
        "The color cast is canceled and labeled gray at the center.",
        "a greyhound, otherwise precise, will rise and revise",
        "analyses of dialogue in a screenplay",
        "controlled, compelled, and installed",
        "license, licenses, licensed",
        "Unlicense OR MIT",
        "colorful neighborhood",
    ] {
        assert!(british(text).is_empty(), "{text}: {:?}", british(text));
    }
}

//! Text shown to the user, looked up by key from the translation files
//! (L1-L6).
//!
//! Text is written in the code as `t!("key")`, or `t!("key", name = value)`
//! for text holding values. The keys and the text for each language are in
//! `locales/<language>.ftl`, written in Project Fluent.

use std::sync::OnceLock;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource};
use unic_langid::LanguageIdentifier;

pub use fluent_bundle::FluentArgs as Args;

/// The reference language, holding every key (L3). Also used for text a
/// translation is missing (L4).
const FALLBACK: &str = "en-US";

/// Every translation built into the program, by language tag (L2). Adding a
/// language is adding its file and a line here.
const LANGUAGES: &[(&str, &str)] = &[("en-US", include_str!("../locales/en-US.ftl"))];

type Bundle = FluentBundle<FluentResource>;

/// Looks up `key` in the user's language, falling back to English (L4).
/// Shows the key itself if no translation has it, so a missing key is
/// noticed rather than shown as empty space.
pub fn text(key: &str, args: Option<&FluentArgs>) -> String {
    for bundle in bundles() {
        if let Some(pattern) = bundle.get_message(key).and_then(|m| m.value()) {
            let mut errors = Vec::new();
            return bundle
                .format_pattern(pattern, args, &mut errors)
                .into_owned();
        }
    }
    key.to_owned()
}

/// Looks up text by key (L1). Values are passed by name for the translation
/// to place: `t!("count-frames", count = frames.len())`.
#[macro_export]
macro_rules! t {
    ($key:literal) => {
        $crate::text($key, None)
    };
    ($key:literal, $($name:ident = $value:expr),+ $(,)?) => {{
        let mut args = $crate::Args::new();
        $(args.set(stringify!($name), $value);)+
        $crate::text($key, Some(&args))
    }};
}

/// The translations to look text up in, in order: the user's language,
/// then English.
fn bundles() -> &'static [Bundle] {
    static BUNDLES: OnceLock<Vec<Bundle>> = OnceLock::new();
    BUNDLES.get_or_init(|| {
        choose(sys_locale::get_locales())
            .into_iter()
            .map(|(tag, source)| bundle(tag, source))
            .collect()
    })
}

/// Picks the translations for the operating system's preferred languages,
/// most preferred first, ending with English (L4).
fn choose(preferred: impl IntoIterator<Item = String>) -> Vec<(&'static str, &'static str)> {
    let mut chosen: Vec<(&str, &str)> = Vec::new();
    for wanted in preferred {
        // Some systems name locales like `en_US.UTF-8`.
        let wanted = wanted
            .split('.')
            .next()
            .unwrap_or_default()
            .replace('_', "-");
        let Ok(wanted) = wanted.parse::<LanguageIdentifier>() else {
            continue;
        };
        let language = |tag: &str| tag.parse::<LanguageIdentifier>().ok();
        let exact = LANGUAGES
            .iter()
            .find(|(tag, _)| language(tag).as_ref() == Some(&wanted));
        let same_language = || {
            LANGUAGES.iter().find(|(tag, _)| {
                language(tag).is_some_and(|available| available.language == wanted.language)
            })
        };
        if let Some(found) = exact.or_else(same_language)
            && !chosen.contains(found)
        {
            chosen.push(*found);
        }
    }
    if let Some(fallback) = LANGUAGES.iter().find(|(tag, _)| *tag == FALLBACK)
        && !chosen.contains(fallback)
    {
        chosen.push(*fallback);
    }
    chosen
}

fn bundle(tag: &str, source: &str) -> Bundle {
    let language = tag.parse().unwrap_or_default();
    // A translation with mistakes keeps the messages that could be read; the
    // tests make sure the built in files have none.
    let resource = FluentResource::try_new(source.to_owned()).unwrap_or_else(|(res, _)| res);
    let mut bundle = FluentBundle::new_concurrent(vec![language]);
    // Fluent marks values with invisible Unicode isolation characters by
    // default, which egui draws as boxes.
    bundle.set_use_isolating(false);
    let _ = bundle.add_resource(resource);
    bundle
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use fluent_bundle::FluentResource;
    use fluent_syntax::ast::Entry;

    use super::*;

    fn keys(source: &str) -> BTreeSet<String> {
        let resource = FluentResource::try_new(source.to_owned()).expect("valid translation");
        resource
            .entries()
            .filter_map(|entry| match entry {
                Entry::Message(message) => Some(message.id.name.to_owned()),
                _ => None,
            })
            .collect()
    }

    /// Every `t!("key"` in the source of the program's crates.
    fn used_keys() -> BTreeSet<String> {
        let mut used = BTreeSet::new();
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut dirs: Vec<_> = std::fs::read_dir(crates)
            .unwrap()
            .map(|entry| entry.unwrap().path().join("src"))
            .filter(|src| src.is_dir())
            .collect();
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    dirs.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let source = std::fs::read_to_string(&path).unwrap();
                    for (at, call) in source.match_indices("t!(") {
                        // Not the end of another macro, like `assert!(`.
                        let before = source[..at].chars().next_back();
                        if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                            continue;
                        }
                        let rest = source[at + call.len()..].trim_start();
                        let key = rest
                            .strip_prefix('"')
                            .and_then(|key| Some(&key[..key.find('"')?]));
                        // Not this function's own search for `t!(`.
                        if let Some(key) = key
                            && !key.is_empty()
                            && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                        {
                            used.insert(key.to_owned());
                        }
                    }
                }
            }
        }
        // The macro's own documentation.
        used.remove("key");
        used
    }

    #[test]
    fn every_translation_is_valid() {
        for (tag, source) in LANGUAGES {
            assert!(tag.parse::<LanguageIdentifier>().is_ok(), "{tag}");
            if let Err((_, errors)) = FluentResource::try_new(source.to_string()) {
                panic!("{tag}: {errors:?}");
            }
            let mut bundle = FluentBundle::new_concurrent(vec![tag.parse().unwrap()]);
            if let Err(errors) =
                bundle.add_resource(FluentResource::try_new(source.to_string()).unwrap())
            {
                panic!("{tag} defines a key twice: {errors:?}");
            }
        }
    }

    #[test]
    fn english_has_every_key_used() {
        let english = keys(LANGUAGES[0].1);
        let missing: Vec<_> = used_keys().difference(&english).cloned().collect();
        assert!(missing.is_empty(), "missing from en-US.ftl: {missing:?}");
    }

    #[test]
    fn english_has_no_unused_keys() {
        let unused: Vec<_> = keys(LANGUAGES[0].1)
            .difference(&used_keys())
            .cloned()
            .collect();
        assert!(unused.is_empty(), "unused in en-US.ftl: {unused:?}");
    }

    #[test]
    fn translations_only_have_english_keys() {
        let english = keys(LANGUAGES[0].1);
        for (tag, source) in &LANGUAGES[1..] {
            let extra: Vec<_> = keys(source).difference(&english).cloned().collect();
            assert!(extra.is_empty(), "{tag} has keys English lacks: {extra:?}");
        }
    }

    #[test]
    fn english_is_the_fallback() {
        assert_eq!(LANGUAGES[0].0, FALLBACK);
        let tags = |preferred: &[&str]| -> Vec<&str> {
            choose(preferred.iter().map(std::string::ToString::to_string))
                .into_iter()
                .map(|(tag, _)| tag)
                .collect()
        };
        assert_eq!(tags(&[]), ["en-US"]);
        assert_eq!(tags(&["xx-YY"]), ["en-US"]);
        assert_eq!(tags(&["en-GB"]), ["en-US"]);
        assert_eq!(tags(&["en_US.UTF-8"]), ["en-US"]);
        assert_eq!(tags(&["not a tag", "en"]), ["en-US"]);
    }

    #[test]
    fn values_are_placed_without_isolation_marks() {
        let bundle = bundle("en-US", "greeting = Hello { $name }\n");
        let mut args = FluentArgs::new();
        args.set("name", "Brick");
        let pattern = bundle.get_message("greeting").unwrap().value().unwrap();
        let mut errors = Vec::new();
        assert_eq!(
            bundle.format_pattern(pattern, Some(&args), &mut errors),
            "Hello Brick"
        );
    }

    #[test]
    fn plurals_follow_the_count() {
        assert_eq!(t!("count-frames", count = 1), "1 frame");
        assert_eq!(t!("count-frames", count = 0), "0 frames");
        assert_eq!(t!("count-frames", count = 2), "2 frames");
        assert_eq!(
            t!("remove-take-body", frames = 1),
            "The take and its 1 frame move to the project trash."
        );
    }

    #[test]
    fn missing_keys_show_the_key() {
        assert_eq!(text("no-such-key", None), "no-such-key");
    }
}

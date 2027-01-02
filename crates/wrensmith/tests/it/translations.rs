// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The files in `locales` hold every text that the code asks for, and nothing else.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::{fs, io};

use gpui_kit::component as gpui_component;
use icu_locale_core::Locale;
use icu_plurals::{PluralCategory, PluralRules};
use rust_i18n::Backend;

const FORMS: [(&str, PluralCategory); 6] = [
    ("zero", PluralCategory::Zero),
    ("one", PluralCategory::One),
    ("two", PluralCategory::Two),
    ("few", PluralCategory::Few),
    ("many", PluralCategory::Many),
    ("other", PluralCategory::Other),
];

type Texts = BTreeMap<String, String>;

struct Translations {
    /// The keys that the code uses.
    code: BTreeSet<String>,
    languages: BTreeMap<String, Texts>,
    /// The English texts of GPUI Kit, which our files may replace.
    kit: Texts,
}

impl Translations {
    fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let english = &self.languages["en"];
        for key in &self.code {
            if !english.contains_key(key) && !is_counted(english, key) {
                problems.push(format!("en: {key} is missing"));
            }
        }
        for (language, texts) in &self.languages {
            for (key, text) in texts {
                if let Some(problem) = self.problem(texts, key, text) {
                    problems.push(format!("{language}: {key} {problem}"));
                }
            }
            problems.extend(wrong_forms(language, texts));
        }
        problems
    }

    fn problem(&self, texts: &Texts, key: &str, text: &str) -> Option<&'static str> {
        if text.trim().is_empty() {
            return Some("is empty, so nothing is shown. Leave it out to show English");
        }
        if text.contains("...") {
            return Some("has three dots in place of …");
        }
        let english = if let Some(key) = key.strip_prefix("gpui_component.") {
            let Some(english) = self.kit.get(key) else {
                return Some("is not a text of GPUI Kit");
            };
            english
        } else {
            let whole = whole_key(texts, key);
            if !self.code.contains(whole) {
                return Some("is not used");
            }
            let english = &self.languages["en"];
            if is_counted(texts, whole) != is_counted(english, whole)
                && (english.contains_key(whole) || is_counted(english, whole))
            {
                return Some("has forms for a number in one language only");
            }
            let other = format!("{whole}.other");
            // A missing English text is reported by its key.
            english.get(whole).or_else(|| english.get(&other))?
        };
        (names(text) != names(english)).then_some("has other placeholders than English")
    }
}

/// Says whether the key has a text for each form of a number.
fn is_counted(texts: &Texts, key: &str) -> bool {
    texts.contains_key(&format!("{key}.other"))
}

/// Returns the key that the code uses, which has no form of a number at its end.
fn whole_key<'a>(texts: &Texts, key: &'a str) -> &'a str {
    match key.rsplit_once('.') {
        Some((whole, form))
            if is_counted(texts, whole) && FORMS.iter().any(|(name, _)| *name == form) =>
        {
            whole
        }
        _ => key,
    }
}

/// Returns the names between `%{` and `}`. A form such as "One file" may leave the count out.
fn names(text: &str) -> BTreeSet<&str> {
    text.split("%{")
        .skip(1)
        .map(|rest| rest.split_once('}').map_or(rest, |(name, _)| name))
        .filter(|name| *name != "count")
        .collect()
}

/// Finds texts for a number that lack a form of their language, or have one too many.
fn wrong_forms(language: &str, texts: &Texts) -> Vec<String> {
    let locale = Locale::try_from_str(language).unwrap();
    let rules = PluralRules::try_new_cardinal((&locale).into()).unwrap();
    let needed: BTreeSet<_> = rules.categories().collect();
    let mut problems = Vec::new();
    for whole in texts.keys().filter_map(|key| key.strip_suffix(".other")) {
        for (name, form) in FORMS {
            let there = texts.contains_key(&format!("{whole}.{name}"));
            if there != needed.contains(&form) {
                let problem = if there { "is never used" } else { "is missing" };
                problems.push(format!("{language}: {whole}.{name} {problem}"));
            }
        }
    }
    problems
}

/// Returns the keys in the source, or the place where a key is no literal.
fn keys(source: &str) -> Result<BTreeSet<String>, String> {
    let parts: Vec<_> = source.split("Text::new").collect();
    let calls = parts.windows(2).filter_map(|pair| match pair {
        // `StyledText` of GPUI ends with the same letters.
        [before, after] if !before.ends_with(char::is_alphanumeric) => Some(*after),
        _ => None,
    });
    // The backtick is for a mention in a comment.
    calls
        .filter(|rest| !rest.starts_with('`'))
        .map(|rest| {
            let literal = rest.strip_prefix('(').map(str::trim_start);
            let literal = literal.and_then(|text| text.strip_prefix('"'));
            let key = literal.and_then(|text| text.split_once('"'));
            key.map(|(key, _)| key.to_owned())
                .ok_or_else(|| rest.chars().take(40).collect())
        })
        .collect()
}

fn read_source(folder: &Path, source: &mut String) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            read_source(&path, source)?;
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            source.push_str(&fs::read_to_string(path)?);
        }
    }
    Ok(())
}

fn texts(backend: &dyn Backend, language: &str) -> Texts {
    let texts = backend.messages_for_locale(language).unwrap_or_default();
    let owned = texts
        .into_iter()
        .map(|(key, text)| (key.into_owned(), text.into_owned()));
    owned.collect()
}

/// The menu of a text field and our menu Edit write it in one way.
#[gpui_kit::test]
fn gpui_kit_takes_our_word_for_select_all(cx: &mut gpui_kit::TestAppContext) {
    cx.update(wrensmith::start);
    let word = gpui_component::_rust_i18n_translate("en", "Input.Select All");
    assert_eq!(word, "Select all");
}

#[test]
fn the_files_and_the_code_belong_together() {
    let mut source = String::new();
    read_source(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut source,
    )
    .unwrap();
    let ours = wrensmith::_rust_i18n_backend();
    let languages = ours.available_locales().into_iter();
    let translations = Translations {
        code: keys(&source).unwrap(),
        // The test languages have no file.
        languages: languages
            .map(|language| (language.to_string(), texts(ours, &language)))
            .filter(|(_, texts)| !texts.is_empty())
            .collect(),
        kit: texts(gpui_component::_rust_i18n_backend(), "en"),
    };
    assert!(translations.code.len() > 30, "{:?}", translations.code);
    assert!(translations.kit.len() > 30, "{:?}", translations.kit);
    assert_eq!(translations.problems(), Vec::<String>::new());
}

/// Returns the problems when the code uses `title` and `files`.
fn problems(languages: &[(&str, &[(&str, &str)])]) -> Vec<String> {
    let map = |texts: &[(&str, &str)]| {
        let owned = texts
            .iter()
            .map(|(key, text)| ((*key).to_owned(), (*text).to_owned()));
        owned.collect()
    };
    let translations = Translations {
        code: ["title", "files"].map(str::to_owned).into(),
        languages: languages
            .iter()
            .map(|(language, texts)| ((*language).to_owned(), map(texts)))
            .collect(),
        kit: map(&[("Dialog.ok", "OK")]),
    };
    translations.problems()
}

const ENGLISH: (&str, &[(&str, &str)]) = (
    "en",
    &[
        ("title", "About %{name}"),
        ("files.one", "One file"),
        ("files.other", "%{count} files"),
    ],
);

#[test]
fn complete_files_have_no_problems() {
    let polish: &[_] = &[
        ("title", "%{name}: informacje"),
        ("files.one", "%{count} plik"),
        ("files.few", "%{count} pliki"),
        ("files.many", "%{count} plików"),
        ("files.other", "%{count} pliku"),
        ("gpui_component.Dialog.ok", "OK"),
    ];
    // Dutch shows the English text for what it lacks.
    let dutch: &[_] = &[("title", "Over %{name}")];
    let found = problems(&[ENGLISH, ("pl", polish), ("nl", dutch)]);
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn a_key_that_english_lacks_is_a_problem() {
    let found = problems(&[("en", &ENGLISH.1[1..])]);
    assert_eq!(found, ["en: title is missing"]);
}

#[test]
fn a_key_that_no_code_uses_is_a_problem() {
    let english = [ENGLISH.1, &[("old", "Old")]].concat();
    let dutch: &[_] = &[("titel", "Over"), ("gpui_component.Dialog.oke", "Oké")];
    let found = problems(&[("en", &english), ("nl", dutch)]);
    assert_eq!(
        found,
        [
            "en: old is not used",
            "nl: gpui_component.Dialog.oke is not a text of GPUI Kit",
            "nl: titel is not used"
        ]
    );
}

#[test]
fn a_placeholder_that_differs_is_a_problem() {
    let found = problems(&[ENGLISH, ("nl", &[("title", "Over %{naam}")])]);
    assert_eq!(found, ["nl: title has other placeholders than English"]);
}

#[test]
fn a_wrong_set_of_forms_is_a_problem() {
    let polish: &[_] = &[
        ("files.one", "%{count} plik"),
        ("files.two", "%{count} pliki"),
        ("files.many", "%{count} plików"),
        ("files.other", "%{count} pliku"),
    ];
    let found = problems(&[ENGLISH, ("pl", polish)]);
    assert_eq!(
        found,
        ["pl: files.two is never used", "pl: files.few is missing"]
    );
}

#[test]
fn an_empty_text_is_a_problem() {
    let found = problems(&[ENGLISH, ("nl", &[("title", " ")])]);
    let expected = "nl: title is empty, so nothing is shown. Leave it out to show English";
    assert_eq!(found, [expected]);
}

#[test]
fn forms_for_a_number_in_one_language_are_a_problem() {
    let found = problems(&[ENGLISH, ("ja", &[("files", "%{count}個")])]);
    let expected = "ja: files has forms for a number in one language only";
    assert_eq!(found, [expected]);
}

#[test]
fn three_dots_are_a_problem() {
    let found = problems(&[ENGLISH, ("nl", &[("title", "Over %{name}...")])]);
    assert_eq!(found, ["nl: title has three dots in place of …"]);
}

#[test]
fn a_key_in_the_code_is_always_a_literal() {
    let found = keys("Text::new(\"a.b\"), Text::new(\n    \"c\",\n)").unwrap();
    assert_eq!(found.into_iter().collect::<Vec<_>>(), ["a.b", "c"]);
    assert_eq!(keys("Text::new(key)"), Err("(key)".to_owned()));
    assert_eq!(keys("map(Text::new)"), Err(")".to_owned()));
}

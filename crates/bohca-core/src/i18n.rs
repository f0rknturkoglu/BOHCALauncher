//! Every text people read, in each language BOHCA speaks.
//!
//! The texts live in `locales/<code>.json`, one flat list of names and texts
//! per language. Code names a text with [`t!`](crate::t); it never holds the
//! words itself. A new language is one more file and one more [`Language`].

use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fmt::Display,
    sync::{
        OnceLock,
        atomic::{AtomicU8, Ordering},
    },
};

/// Marks the text to use when the first value is exactly one.
const ONE: &str = "#one";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Language {
    English,
    Turkish,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::English, Self::Turkish];

    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Turkish => "tr",
        }
    }

    /// The language's name, as its own speakers write it.
    pub fn name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Turkish => "Türkçe",
        }
    }

    /// The language for a tag such as `tr-TR`. English stands in for every
    /// language without a file of its own.
    pub fn from_tag(tag: &str) -> Self {
        let main = tag.split(['-', '_']).next().unwrap_or_default();
        if main.eq_ignore_ascii_case("tr") {
            Self::Turkish
        } else {
            Self::English
        }
    }

    fn source(self) -> &'static str {
        match self {
            Self::English => include_str!("../locales/en.json"),
            Self::Turkish => include_str!("../locales/tr.json"),
        }
    }

    fn texts(self) -> &'static HashMap<String, String> {
        static TEXTS: [OnceLock<HashMap<String, String>>; Language::ALL.len()] =
            [const { OnceLock::new() }; Language::ALL.len()];
        // A broken file cannot reach anyone: the tests below read them all.
        TEXTS[self as usize].get_or_init(|| serde_json::from_str(self.source()).unwrap_or_default())
    }
}

/// What the person chose in Settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LanguageChoice {
    /// The language Windows itself is shown in.
    #[default]
    System,
    English,
    Turkish,
}

impl LanguageChoice {
    pub const ALL: [Self; 3] = [Self::System, Self::English, Self::Turkish];

    pub fn label(self) -> &'static str {
        match self {
            Self::System => text("core.same_as_windows"),
            Self::English => Language::English.name(),
            Self::Turkish => Language::Turkish.name(),
        }
    }

    /// The language to show, given the one Windows uses.
    pub fn with(self, system: Language) -> Language {
        match self {
            Self::System => system,
            Self::English => Language::English,
            Self::Turkish => Language::Turkish,
        }
    }
}

impl From<Language> for LanguageChoice {
    fn from(language: Language) -> Self {
        match language {
            Language::English => Self::English,
            Language::Turkish => Self::Turkish,
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(Language::English as u8);
/// The language Windows is shown in, told once at the start.
static SYSTEM: OnceLock<Language> = OnceLock::new();

/// The language texts are shown in right now.
pub fn language() -> Language {
    let current = CURRENT.load(Ordering::Relaxed);
    Language::ALL
        .into_iter()
        .find(|language| *language as u8 == current)
        .unwrap_or(Language::English)
}

/// Starts in the language of Windows; the choice in Settings is read later.
pub fn start_in(system: Language) {
    follow(LanguageChoice::System.with(*SYSTEM.get_or_init(|| system)));
}

/// Shows every text from now on in the chosen language.
pub fn set_language(choice: LanguageChoice) {
    follow(choice.with(SYSTEM.get().copied().unwrap_or(Language::English)));
}

fn follow(language: Language) {
    CURRENT.store(language as u8, Ordering::Relaxed);
}

/// A number with `places` digits after the decimal sign of the language.
pub fn decimal(value: f64, places: usize) -> String {
    let number = format!("{value:.places$}");
    match language() {
        Language::English => number,
        Language::Turkish => number.replace('.', ","),
    }
}

/// The text called `key` in the current language.
pub fn text(key: &'static str) -> &'static str {
    text_in(language(), key)
}

/// The text called `key` in `language`, else in English, else its name.
pub fn text_in(language: Language, key: &'static str) -> &'static str {
    find(language, key).unwrap_or(key)
}

fn find(language: Language, key: &str) -> Option<&'static str> {
    language
        .texts()
        .get(key)
        .or_else(|| Language::English.texts().get(key))
        .map(String::as_str)
}

/// The text called `key` with `{name}` replaced by each value.
pub fn text_with(key: &'static str, values: &[(&str, &dyn Display)]) -> String {
    text_with_in(language(), key, values)
}

pub fn text_with_in(
    language: Language,
    key: &'static str,
    values: &[(&str, &dyn Display)],
) -> String {
    let mut one = None;
    if let Some((_, first)) = values.first()
        && first.to_string() == "1"
    {
        // Only this language's own form: Turkish has none and needs none.
        one = language
            .texts()
            .get(&format!("{key}{ONE}"))
            .map(String::as_str);
    }
    fill(one.unwrap_or_else(|| text_in(language, key)), values)
}

fn fill(text: &str, values: &[(&str, &dyn Display)]) -> String {
    use std::fmt::Write;
    let mut filled = String::with_capacity(text.len() + 16 * values.len());
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        filled.push_str(&rest[..start]);
        rest = &rest[start..];
        let Some(end) = rest.find('}') else { break };
        match values.iter().find(|(name, _)| *name == &rest[1..end]) {
            // Writing to a string cannot fail.
            Some((_, value)) => _ = write!(filled, "{value}"),
            None => filled.push_str(&rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    filled.push_str(rest);
    filled
}

/// A message kept from earlier, told in the current language. What BOHCA did
/// not write itself, such as an answer from a store, stays as it is.
pub fn retell(message: &str) -> String {
    retell_in(language(), message)
}

fn retell_in(language: Language, message: &str) -> String {
    let known = |texts: &HashMap<String, String>| texts.values().any(|text| text == message);
    if known(language.texts()) {
        return message.to_owned();
    }
    for other in Language::ALL {
        if other == language {
            continue;
        }
        // Several texts can fit; the one with the most words of its own is meant.
        let best = other
            .texts()
            .iter()
            .filter_map(|(key, text)| {
                let own = own_length(text);
                let values = (own >= MIN_OWN).then(|| values_of(text, message))??;
                Some((own, key, values))
            })
            .max_by_key(|(own, key, _)| (*own, std::cmp::Reverse(*key)));
        if let Some((_, key, values)) = best {
            let key = key.strip_suffix(ONE).unwrap_or(key);
            // A value can be a message itself, or the name of a kind of artwork.
            let values: Vec<(&str, String)> = values
                .into_iter()
                .map(|(name, value)| (name, retell_value(language, other, value)))
                .collect();
            let values: Vec<(&str, &dyn Display)> = values
                .iter()
                .map(|(name, value)| (*name, value as &dyn Display))
                .collect();
            if let Some(text) = find(language, key) {
                return fill(text, &values);
            }
        }
    }
    message.to_owned()
}

fn retell_value(language: Language, other: Language, value: &str) -> String {
    let kind = match value {
        // The names kinds had in messages of earlier versions.
        "grid" => Some("core.kind_cover"),
        "hero" => Some("core.kind_background"),
        _ => (other.texts().iter())
            .find(|(key, text)| key.starts_with("core.kind_") && *text == value)
            .map(|(key, _)| key.as_str()),
    };
    match kind.and_then(|key| find(language, key)) {
        Some(name) => name.to_owned(),
        None => retell_in(language, value),
    }
}

/// Shorter texts, such as `{source}: {error}`, would fit almost any message.
const MIN_OWN: usize = 12;

/// How much of a text is its own, without the values.
fn own_length(text: &str) -> usize {
    text.split('{')
        .enumerate()
        .map(|(at, part)| match part.split_once('}') {
            Some((_, after)) if at > 0 => after.len(),
            _ => part.len(),
        })
        .sum()
}

/// The values `message` was made with, if it was made from `text`.
fn values_of<'a>(text: &'a str, message: &'a str) -> Option<Vec<(&'a str, &'a str)>> {
    let mut parts = text.split('{');
    let mut rest = message.strip_prefix(parts.next()?)?;
    let mut values = Vec::new();
    let mut parts = parts.peekable();
    while let Some(part) = parts.next() {
        let (name, after) = part.split_once('}')?;
        let end = if parts.peek().is_none() {
            rest.strip_suffix(after)?.len()
        } else {
            rest.find(after)?
        };
        values.push((name, &rest[..end]));
        rest = &rest[end + after.len()..];
    }
    rest.is_empty().then_some(values)
}

/// The start of a text, up to its first value: enough to recognise a message
/// that was made from it.
pub fn text_start(key: &'static str) -> &'static str {
    let text = text(key);
    text.split('{').next().unwrap_or(text)
}

/// A text for people, in the language they chose.
///
/// `t!("common.play")` is a `&'static str`, and
/// `t!("hero.rate_score_10", score = 7)` a `String` with `{score}` filled in.
#[macro_export]
macro_rules! t {
    ($key:literal) => {
        $crate::i18n::text($key)
    };
    ($key:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::i18n::text_with(
            $key,
            &[$((stringify!($name), &$value as &dyn ::std::fmt::Display)),+],
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        collections::BTreeSet,
        path::{Path, PathBuf},
    };

    /// Words that are the same in both languages.
    const SAME: [&str; 3] = ["modals.logo", "core.kind_logo", "edits.status"];

    fn placeholders(text: &str) -> BTreeSet<&str> {
        text.split('{')
            .skip(1)
            .filter_map(|rest| rest.split_once('}').map(|(name, _)| name))
            .collect()
    }

    fn sources(folder: &Path, found: &mut Vec<PathBuf>) -> std::io::Result<()> {
        for entry in std::fs::read_dir(folder)? {
            let path = entry?.path();
            if path.is_dir() {
                sources(&path, found)?;
            } else if path.extension().is_some_and(|e| e == "rs") {
                found.push(path);
            }
        }
        Ok(())
    }

    /// The program's own code, without its tests.
    fn program() -> std::io::Result<Vec<(PathBuf, String)>> {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut files = Vec::new();
        for entry in std::fs::read_dir(crates)? {
            let folder = entry?.path().join("src");
            if folder.is_dir() {
                sources(&folder, &mut files)?;
            }
        }
        files
            .into_iter()
            .map(|path| {
                let code = std::fs::read_to_string(&path)?;
                let end = code.find("#[cfg(test)]\nmod ").unwrap_or(code.len());
                Ok((path, code[..end].to_owned()))
            })
            .collect()
    }

    /// Every `t!(…)`: its key and the names of the values it is given.
    fn uses(code: &str) -> Vec<(&str, BTreeSet<&str>)> {
        code.match_indices("t!(")
            .filter(|(at, _)| !code[..*at].ends_with(|c: char| c.is_alphanumeric() || c == '_'))
            .filter_map(|(at, _)| {
                let rest = code[at + 3..].trim_start().strip_prefix('"')?;
                let (key, mut rest) = rest.split_once('"')?;
                let mut names = BTreeSet::new();
                let mut depth = 1;
                let mut quoted = false;
                while let Some(c) = rest.chars().next() {
                    match c {
                        '\\' if quoted => rest = &rest[1..],
                        '"' => quoted = !quoted,
                        _ if quoted => {}
                        '(' | '[' | '{' => depth += 1,
                        ')' | ']' | '}' => depth -= 1,
                        ',' if depth == 1 => {
                            if let Some((name, _)) = rest[1..].split_once('=') {
                                let name = name.trim();
                                if name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                                    names.insert(name);
                                }
                            }
                        }
                        _ => {}
                    }
                    if depth == 0 {
                        break;
                    }
                    let next = rest.chars().next().map_or(0, char::len_utf8);
                    rest = &rest[next..];
                }
                Some((key, names))
            })
            .collect()
    }

    #[test]
    fn every_language_has_every_text_once() {
        let english = Language::English.texts();
        for language in Language::ALL {
            let texts = language.texts();
            let written = language
                .source()
                .lines()
                .filter(|line| line.trim_start().starts_with('"'))
                .count();
            assert_eq!(texts.len(), written, "{language:?} names a text twice");
            for key in english.keys().filter(|key| !key.ends_with(ONE)) {
                assert!(texts.contains_key(key), "{language:?} lacks {key}");
            }
            for (key, text) in texts {
                let plain = key.strip_suffix(ONE).unwrap_or(key);
                assert!(english.contains_key(plain), "only {language:?} has {key}");
                assert!(!text.trim().is_empty(), "{language:?} leaves {key} empty");
                assert_eq!(
                    placeholders(text),
                    placeholders(&english[plain]),
                    "{language:?} fills in other values in {key}"
                );
            }
        }
    }

    #[test]
    fn nothing_was_left_in_english() {
        let english = Language::English.texts();
        for (key, text) in Language::Turkish.texts() {
            assert!(
                SAME.contains(&key.as_str()) || text != &english[key],
                "{key} is still English"
            );
        }
    }

    #[test]
    fn code_and_languages_name_the_same_texts() -> std::io::Result<()> {
        let english = Language::English.texts();
        let program = program()?;
        for (path, code) in &program {
            for (key, names) in uses(code) {
                let Some(text) = english.get(key) else {
                    panic!("{} asks for {key}", path.display());
                };
                assert_eq!(
                    names,
                    placeholders(text),
                    "{} gives {key} other values",
                    path.display()
                );
            }
        }
        for key in english.keys().filter(|key| !key.ends_with(ONE)) {
            let quoted = format!("\"{key}\"");
            assert!(
                program.iter().any(|(_, code)| code.contains(&quoted)),
                "nothing shows {key}"
            );
        }
        Ok(())
    }

    #[test]
    fn values_are_filled_in_and_one_is_singular() {
        let count =
            |language, n: i64| text_with_in(language, "collections.count_games", &[("count", &n)]);
        assert_eq!(count(Language::English, 1), "1 game");
        assert_eq!(count(Language::English, 12), "12 games");
        assert_eq!(count(Language::Turkish, 1), "1 oyun");
        assert_eq!(count(Language::Turkish, 12), "12 oyun");
        // A value is never read as a template itself.
        assert_eq!(fill("{a}{b}!", &[("a", &"{b}"), ("b", &2)]), "{b}2!");
        assert_eq!(fill("{a} {gone} {", &[("a", &1)]), "1 {gone} {");
    }

    #[test]
    fn messages_from_earlier_are_told_in_the_current_language() {
        let told = |message| retell_in(Language::Turkish, message);
        assert_eq!(told("Settings saved"), "Ayarlar kaydedildi");
        assert_eq!(
            told("Epic installation unavailable or incomplete: Rust {1}"),
            "Epic kurulumu kullanılamıyor ya da eksik: Rust {1}"
        );
        assert_eq!(
            told("Saves backed up: 3 files, 1.5 MB"),
            "Kayıtlar yedeklendi: 3 dosya, 1.5 MB"
        );
        assert_eq!(
            told("No grid found across available sources. Choose another match in Edit game."),
            "Kullanılabilir kaynaklarda bulunamadı (kapak). Oyunu düzenle bölümünden başka bir eşleşme seç."
        );
        for kept in [
            "",
            "Ayarlar kaydedildi",
            "Steam: 503",
            "Something else went wrong",
        ] {
            assert_eq!(told(kept), kept);
        }
        let back = retell_in(Language::English, "Bu klasör yok: D:\\Oyun");
        assert_eq!(back, "This folder does not exist: D:\\Oyun");
    }

    #[test]
    fn languages_are_chosen_by_tag_and_by_hand() {
        for (tag, language) in [
            ("tr-TR", Language::Turkish),
            ("TR", Language::Turkish),
            ("en-GB", Language::English),
            ("de-DE", Language::English),
            ("trv-TW", Language::English),
            ("", Language::English),
        ] {
            assert_eq!(Language::from_tag(tag), language, "{tag}");
        }
        let turkish = Language::Turkish;
        assert_eq!(LanguageChoice::System.with(turkish), turkish);
        assert_eq!(LanguageChoice::English.with(turkish), Language::English);
        assert_eq!(text_in(turkish, "no.such_text"), "no.such_text");
    }
}

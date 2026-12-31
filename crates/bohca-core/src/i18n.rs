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

/// Marks the text to use when the first value is one, or counts as one in the language.
const ONE: &str = "#one";
/// Marks the text for a few, in languages that tell them from many. The plain text is for many.
const FEW: &str = "#few";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Language {
    English,
    Turkish,
    German,
    French,
    Spanish,
    PortugueseBrazil,
    Italian,
    Russian,
    Polish,
    Japanese,
    Korean,
    ChineseSimplified,
    ChineseTraditional,
    Dutch,
    Ukrainian,
    Czech,
    Swedish,
    Hungarian,
    Romanian,
    Vietnamese,
}

impl Language {
    pub const ALL: [Self; 20] = [
        Self::English,
        Self::Turkish,
        Self::German,
        Self::French,
        Self::Spanish,
        Self::PortugueseBrazil,
        Self::Italian,
        Self::Russian,
        Self::Polish,
        Self::Japanese,
        Self::Korean,
        Self::ChineseSimplified,
        Self::ChineseTraditional,
        Self::Dutch,
        Self::Ukrainian,
        Self::Czech,
        Self::Swedish,
        Self::Hungarian,
        Self::Romanian,
        Self::Vietnamese,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Turkish => "tr",
            Self::German => "de",
            Self::French => "fr",
            Self::Spanish => "es",
            Self::PortugueseBrazil => "pt-BR",
            Self::Italian => "it",
            Self::Russian => "ru",
            Self::Polish => "pl",
            Self::Japanese => "ja",
            Self::Korean => "ko",
            Self::ChineseSimplified => "zh-CN",
            Self::ChineseTraditional => "zh-TW",
            Self::Dutch => "nl",
            Self::Ukrainian => "uk",
            Self::Czech => "cs",
            Self::Swedish => "sv",
            Self::Hungarian => "hu",
            Self::Romanian => "ro",
            Self::Vietnamese => "vi",
        }
    }

    /// The language's name, as its own speakers write it.
    pub fn name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Turkish => "Türkçe",
            Self::German => "Deutsch",
            Self::French => "Français",
            Self::Spanish => "Español",
            Self::PortugueseBrazil => "Português (Brasil)",
            Self::Italian => "Italiano",
            Self::Russian => "Русский",
            Self::Polish => "Polski",
            Self::Japanese => "日本語",
            Self::Korean => "한국어",
            Self::ChineseSimplified => "简体中文",
            Self::ChineseTraditional => "繁體中文",
            Self::Dutch => "Nederlands",
            Self::Ukrainian => "Українська",
            Self::Czech => "Čeština",
            Self::Swedish => "Svenska",
            Self::Hungarian => "Magyar",
            Self::Romanian => "Română",
            Self::Vietnamese => "Tiếng Việt",
        }
    }

    /// Decimal separator used by this language.
    pub fn decimal_sign(self) -> &'static str {
        match self {
            Self::English
            | Self::Japanese
            | Self::Korean
            | Self::ChineseSimplified
            | Self::ChineseTraditional
            | Self::Vietnamese => ".",
            Self::Turkish
            | Self::German
            | Self::French
            | Self::Spanish
            | Self::PortugueseBrazil
            | Self::Italian
            | Self::Russian
            | Self::Polish
            | Self::Dutch
            | Self::Ukrainian
            | Self::Czech
            | Self::Swedish
            | Self::Hungarian
            | Self::Romanian => ",",
        }
    }

    /// Steam API language name (`l=` query parameter and VDF keys).
    pub fn steam_name(self) -> &'static str {
        match self {
            Self::English => "english",
            Self::Turkish => "turkish",
            Self::German => "german",
            Self::French => "french",
            Self::Spanish => "spanish",
            Self::PortugueseBrazil => "brazilian",
            Self::Italian => "italian",
            Self::Russian => "russian",
            Self::Polish => "polish",
            Self::Japanese => "japanese",
            Self::Korean => "koreana",
            Self::ChineseSimplified => "schinese",
            Self::ChineseTraditional => "tchinese",
            Self::Dutch => "dutch",
            Self::Ukrainian => "ukrainian",
            Self::Czech => "czech",
            Self::Swedish => "swedish",
            Self::Hungarian => "hungarian",
            Self::Romanian => "romanian",
            Self::Vietnamese => "vietnamese",
        }
    }

    /// Epic GraphQL locale tag.
    pub fn epic_locale(self) -> &'static str {
        match self {
            Self::English => "en-US",
            Self::Turkish => "tr",
            Self::German => "de",
            Self::French => "fr",
            Self::Spanish => "es-ES",
            Self::PortugueseBrazil => "pt-BR",
            Self::Italian => "it",
            Self::Russian => "ru",
            Self::Polish => "pl",
            Self::Japanese => "ja",
            Self::Korean => "ko",
            Self::ChineseSimplified => "zh-CN",
            Self::ChineseTraditional => "zh-Hant",
            Self::Dutch => "nl",
            Self::Ukrainian => "uk",
            Self::Czech => "cs",
            Self::Swedish => "sv",
            Self::Hungarian => "hu",
            Self::Romanian => "ro",
            Self::Vietnamese => "vi",
        }
    }

    /// GOG Galaxy SQLite language code prefix.
    pub fn galaxy_code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Turkish => "tr",
            Self::German => "de",
            Self::French => "fr",
            Self::Spanish => "es",
            Self::PortugueseBrazil => "pt",
            Self::Italian => "it",
            Self::Russian => "ru",
            Self::Polish => "pl",
            Self::Japanese => "ja",
            Self::Korean => "ko",
            Self::ChineseSimplified => "zh-Hans",
            Self::ChineseTraditional => "zh-Hant",
            Self::Dutch => "nl",
            Self::Ukrainian => "uk",
            Self::Czech => "cs",
            Self::Swedish => "sv",
            Self::Hungarian => "hu",
            Self::Romanian => "ro",
            Self::Vietnamese => "vi",
        }
    }

    /// Lowercase language names used by GOG offline installer editions.
    pub fn gog_names(self) -> &'static [&'static str] {
        match self {
            Self::English => &[],
            Self::Turkish => &["türkçe", "turkish"],
            Self::German => &["deutsch", "german"],
            Self::French => &["français", "french"],
            Self::Spanish => &["español", "spanish"],
            Self::PortugueseBrazil => &[
                "português do brasil",
                "português",
                "brazilian portuguese",
                "portuguese",
            ],
            Self::Italian => &["italiano", "italian"],
            Self::Russian => &["русский", "russian"],
            Self::Polish => &["polski", "polish"],
            Self::Japanese => &["日本語", "japanese"],
            Self::Korean => &["한국어", "korean"],
            Self::ChineseSimplified => &[
                "中文(简体)",
                "简体中文",
                "chinese (simplified)",
                "simplified chinese",
                "chinese",
            ],
            Self::ChineseTraditional => &[
                "中文(繁體)",
                "繁體中文",
                "chinese (traditional)",
                "traditional chinese",
            ],
            Self::Dutch => &["nederlands", "dutch"],
            Self::Ukrainian => &["українська", "ukrainian"],
            Self::Czech => &["čeština", "czech"],
            Self::Swedish => &["svenska", "swedish"],
            Self::Hungarian => &["magyar", "hungarian"],
            Self::Romanian => &["română", "romanian"],
            Self::Vietnamese => &["tiếng việt", "vietnamese"],
        }
    }

    /// The language for a tag such as `tr-TR` or `zh-Hant`. English stands in for every
    /// language without a file of its own.
    pub fn from_tag(tag: &str) -> Self {
        let mut parts = tag.split(['-', '_']);
        let main = parts.next().unwrap_or_default().to_ascii_lowercase();
        let rest: Vec<String> = parts.map(str::to_ascii_lowercase).collect();
        match main.as_str() {
            "tr" => Self::Turkish,
            "de" => Self::German,
            "fr" => Self::French,
            "es" => Self::Spanish,
            "pt" => Self::PortugueseBrazil,
            "it" => Self::Italian,
            "ru" => Self::Russian,
            "pl" => Self::Polish,
            "ja" => Self::Japanese,
            "ko" => Self::Korean,
            "zh" => {
                if rest
                    .iter()
                    .any(|p| matches!(p.as_str(), "tw" | "hk" | "mo" | "hant"))
                {
                    Self::ChineseTraditional
                } else {
                    Self::ChineseSimplified
                }
            }
            "nl" => Self::Dutch,
            "uk" => Self::Ukrainian,
            "cs" => Self::Czech,
            "sv" => Self::Swedish,
            "hu" => Self::Hungarian,
            "ro" => Self::Romanian,
            "vi" => Self::Vietnamese,
            _ => Self::English,
        }
    }

    fn source(self) -> &'static str {
        match self {
            Self::English => include_str!("../locales/en.json"),
            Self::Turkish => include_str!("../locales/tr.json"),
            Self::German => include_str!("../locales/de.json"),
            Self::French => include_str!("../locales/fr.json"),
            Self::Spanish => include_str!("../locales/es.json"),
            Self::PortugueseBrazil => include_str!("../locales/pt_br.json"),
            Self::Italian => include_str!("../locales/it.json"),
            Self::Russian => include_str!("../locales/ru.json"),
            Self::Polish => include_str!("../locales/pl.json"),
            Self::Japanese => include_str!("../locales/ja.json"),
            Self::Korean => include_str!("../locales/ko.json"),
            Self::ChineseSimplified => include_str!("../locales/zh_cn.json"),
            Self::ChineseTraditional => include_str!("../locales/zh_tw.json"),
            Self::Dutch => include_str!("../locales/nl.json"),
            Self::Ukrainian => include_str!("../locales/uk.json"),
            Self::Czech => include_str!("../locales/cs.json"),
            Self::Swedish => include_str!("../locales/sv.json"),
            Self::Hungarian => include_str!("../locales/hu.json"),
            Self::Romanian => include_str!("../locales/ro.json"),
            Self::Vietnamese => include_str!("../locales/vi.json"),
        }
    }

    /// Which form a counted thing takes, after the plural rules of Unicode's CLDR.
    fn form_of(self, count: u64) -> Option<&'static str> {
        let (ten, hundred) = (count % 10, count % 100);
        let is_few = (2..=4).contains(&ten) && !(12..=14).contains(&hundred);
        match self {
            Self::Russian | Self::Ukrainian if ten == 1 && hundred != 11 => Some(ONE),
            Self::French if count == 0 => Some(ONE),
            _ if count == 1 => Some(ONE),
            Self::Polish | Self::Russian | Self::Ukrainian if is_few => Some(FEW),
            Self::Czech if (2..=4).contains(&count) => Some(FEW),
            Self::Romanian if count == 0 || (1..=19).contains(&hundred) => Some(FEW),
            _ => None,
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
    German,
    French,
    Spanish,
    PortugueseBrazil,
    Italian,
    Russian,
    Polish,
    Japanese,
    Korean,
    ChineseSimplified,
    ChineseTraditional,
    Dutch,
    Ukrainian,
    Czech,
    Swedish,
    Hungarian,
    Romanian,
    Vietnamese,
}

impl LanguageChoice {
    pub const ALL: [Self; 21] = [
        Self::System,
        Self::English,
        Self::Turkish,
        Self::German,
        Self::French,
        Self::Spanish,
        Self::PortugueseBrazil,
        Self::Italian,
        Self::Russian,
        Self::Polish,
        Self::Japanese,
        Self::Korean,
        Self::ChineseSimplified,
        Self::ChineseTraditional,
        Self::Dutch,
        Self::Ukrainian,
        Self::Czech,
        Self::Swedish,
        Self::Hungarian,
        Self::Romanian,
        Self::Vietnamese,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::System => text("core.same_as_windows"),
            Self::English => Language::English.name(),
            Self::Turkish => Language::Turkish.name(),
            Self::German => Language::German.name(),
            Self::French => Language::French.name(),
            Self::Spanish => Language::Spanish.name(),
            Self::PortugueseBrazil => Language::PortugueseBrazil.name(),
            Self::Italian => Language::Italian.name(),
            Self::Russian => Language::Russian.name(),
            Self::Polish => Language::Polish.name(),
            Self::Japanese => Language::Japanese.name(),
            Self::Korean => Language::Korean.name(),
            Self::ChineseSimplified => Language::ChineseSimplified.name(),
            Self::ChineseTraditional => Language::ChineseTraditional.name(),
            Self::Dutch => Language::Dutch.name(),
            Self::Ukrainian => Language::Ukrainian.name(),
            Self::Czech => Language::Czech.name(),
            Self::Swedish => Language::Swedish.name(),
            Self::Hungarian => Language::Hungarian.name(),
            Self::Romanian => Language::Romanian.name(),
            Self::Vietnamese => Language::Vietnamese.name(),
        }
    }

    /// The language to show, given the one Windows uses.
    pub fn with(self, system: Language) -> Language {
        match self {
            Self::System => system,
            Self::English => Language::English,
            Self::Turkish => Language::Turkish,
            Self::German => Language::German,
            Self::French => Language::French,
            Self::Spanish => Language::Spanish,
            Self::PortugueseBrazil => Language::PortugueseBrazil,
            Self::Italian => Language::Italian,
            Self::Russian => Language::Russian,
            Self::Polish => Language::Polish,
            Self::Japanese => Language::Japanese,
            Self::Korean => Language::Korean,
            Self::ChineseSimplified => Language::ChineseSimplified,
            Self::ChineseTraditional => Language::ChineseTraditional,
            Self::Dutch => Language::Dutch,
            Self::Ukrainian => Language::Ukrainian,
            Self::Czech => Language::Czech,
            Self::Swedish => Language::Swedish,
            Self::Hungarian => Language::Hungarian,
            Self::Romanian => Language::Romanian,
            Self::Vietnamese => Language::Vietnamese,
        }
    }
}

impl From<Language> for LanguageChoice {
    fn from(language: Language) -> Self {
        match language {
            Language::English => Self::English,
            Language::Turkish => Self::Turkish,
            Language::German => Self::German,
            Language::French => Self::French,
            Language::Spanish => Self::Spanish,
            Language::PortugueseBrazil => Self::PortugueseBrazil,
            Language::Italian => Self::Italian,
            Language::Russian => Self::Russian,
            Language::Polish => Self::Polish,
            Language::Japanese => Self::Japanese,
            Language::Korean => Self::Korean,
            Language::ChineseSimplified => Self::ChineseSimplified,
            Language::ChineseTraditional => Self::ChineseTraditional,
            Language::Dutch => Self::Dutch,
            Language::Ukrainian => Self::Ukrainian,
            Language::Czech => Self::Czech,
            Language::Swedish => Self::Swedish,
            Language::Hungarian => Self::Hungarian,
            Language::Romanian => Self::Romanian,
            Language::Vietnamese => Self::Vietnamese,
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
    let sign = language().decimal_sign();
    if sign == "." {
        number
    } else {
        number.replace('.', sign)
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
    // Only this language's own form: Turkish has none and needs none.
    let form = values
        .first()
        .and_then(|(_, first)| first.to_string().parse().ok())
        .and_then(|count| language.form_of(count))
        .and_then(|form| language.texts().get(&format!("{key}{form}")));
    let text = form.map_or_else(|| text_in(language, key), String::as_str);
    fill(text, values)
}

/// The name of a text without the mark of its form.
fn plain(key: &str) -> &str {
    key.strip_suffix(ONE)
        .or_else(|| key.strip_suffix(FEW))
        .unwrap_or(key)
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
            let key = plain(key);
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
            if language.form_of(2) == Some(FEW) && language != Language::Russian {
                // Russian is worded so that it needs no form for a few.
                for key in english.keys().filter_map(|key| key.strip_suffix(ONE)) {
                    let few = format!("{key}{FEW}");
                    assert!(texts.contains_key(&few), "{language:?} lacks {few}");
                }
            }
            for (key, text) in texts {
                let plain = plain(key);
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
        for language in Language::ALL {
            if matches!(language, Language::English | Language::Turkish) {
                continue;
            }
            let texts = language.texts();
            let plain: Vec<_> = texts
                .iter()
                .filter(|(k, _)| plain(k) == k.as_str())
                .collect();
            let translated = plain
                .iter()
                .filter(|(k, v)| v.as_str() != english[*k].as_str())
                .count();
            assert!(
                translated * 100 >= plain.len() * 95,
                "{language:?}: only {translated}/{} texts differ from English",
                plain.len()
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
    fn counted_things_take_the_form_of_their_language() {
        let count =
            |language, n: i64| text_with_in(language, "collections.count_games", &[("count", &n)]);
        for (language, expected) in [
            (
                Language::Polish,
                ["1 gra", "2 gry", "5 gier", "12 gier", "22 gry", "21 gier"],
            ),
            (
                Language::Czech,
                ["1 hra", "2 hry", "5 her", "12 her", "22 her", "21 her"],
            ),
            (
                Language::Ukrainian,
                ["1 гра", "2 гри", "5 ігор", "12 ігор", "22 гри", "21 гра"],
            ),
            (
                Language::Romanian,
                [
                    "1 joc",
                    "2 jocuri",
                    "5 jocuri",
                    "12 jocuri",
                    "22 de jocuri",
                    "21 de jocuri",
                ],
            ),
            (
                Language::Russian,
                [
                    "1 игра",
                    "Игр: 2",
                    "Игр: 5",
                    "Игр: 12",
                    "Игр: 22",
                    "21 игра",
                ],
            ),
        ] {
            assert_eq!([1, 2, 5, 12, 22, 21].map(|n| count(language, n)), expected);
        }
        assert_eq!(count(Language::French, 0), "0 jeu");
        assert_eq!(count(Language::Romanian, 100), "100 de jocuri");
        assert_eq!(count(Language::Polish, 112), "112 gier");
        // Not a whole number, so none of the forms.
        let hours = |n: f64| text_with_in(Language::Czech, "wishes.hours", &[("count", &n)]);
        assert_eq!(hours(2.5), "2.5 hodin");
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
            ("de-DE", Language::German),
            ("fr-FR", Language::French),
            ("es-MX", Language::Spanish),
            ("pt-BR", Language::PortugueseBrazil),
            ("pt-PT", Language::PortugueseBrazil),
            ("it-IT", Language::Italian),
            ("ru-RU", Language::Russian),
            ("pl-PL", Language::Polish),
            ("ja-JP", Language::Japanese),
            ("ko-KR", Language::Korean),
            ("zh-CN", Language::ChineseSimplified),
            ("zh-Hans", Language::ChineseSimplified),
            ("zh-TW", Language::ChineseTraditional),
            ("zh-HK", Language::ChineseTraditional),
            ("zh-Hant", Language::ChineseTraditional),
            ("nl-NL", Language::Dutch),
            ("uk-UA", Language::Ukrainian),
            ("cs-CZ", Language::Czech),
            ("sv-SE", Language::Swedish),
            ("hu-HU", Language::Hungarian),
            ("ro-RO", Language::Romanian),
            ("vi-VN", Language::Vietnamese),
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

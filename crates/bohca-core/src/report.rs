//! Takes names, keys and addresses out of the log before the person gives it to anybody.

/// A whole path of the person's own folder, and words that only they have.
#[derive(Clone, Debug, Default)]
pub struct Cleaner {
    home: String,
    names: Vec<String>,
}

/// As long as the shortest keys; names of files and games are made of shorter words.
const KEY_LENGTH: usize = 24;
/// Numbers of accounts have more digits than those of games.
const ACCOUNT_DIGITS: usize = 9;

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '@' | '+' | '%' | '=')
}

/// Replaces `name` where it stands alone, whatever its capitals are.
fn without(text: &str, name: &str, put: &str) -> String {
    let (low, wanted) = (text.to_ascii_lowercase(), name.to_ascii_lowercase());
    let mut clean = String::with_capacity(text.len());
    let mut done = 0;
    for (at, _) in low.match_indices(&wanted) {
        let end = at + wanted.len();
        let alone = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
        if at < done || !alone(low[..at].chars().last()) || !alone(low[end..].chars().next()) {
            continue;
        }
        clean.push_str(&text[done..at]);
        clean.push_str(put);
        done = end;
    }
    clean.push_str(&text[done..]);
    clean
}

/// The address without what comes after the page, which may be a key.
fn short_address(text: &str) -> String {
    let mut clean = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("://") {
        let (before, address) = rest.split_at(at + 3);
        clean.push_str(before);
        let end = address
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ')' | '>' | '<'))
            .unwrap_or(address.len());
        let (address, after) = address.split_at(end);
        // Somebody's name and password may stand before the host.
        let host = address.find('/').unwrap_or(address.len());
        let address = match address[..host].rfind('@') {
            Some(at) => &address[at + 1..],
            None => address,
        };
        let page = address.find(['?', '#']);
        clean.push_str(&address[..page.unwrap_or(address.len())]);
        if page.is_some() {
            clean.push_str("?…");
        }
        rest = after;
    }
    clean.push_str(rest);
    clean
}

fn hidden(word: &str) -> Option<&'static str> {
    let word = word.trim_matches(['.', '-', '=']);
    if (word.split_once('@')).is_some_and(|(name, host)| !name.is_empty() && host.contains('.')) {
        return Some("<e-mail>");
    }
    // The part after a "name=" is looked at alone.
    let value = word.rsplit('=').next().unwrap_or(word);
    if value.len() >= ACCOUNT_DIGITS && value.bytes().all(|b| b.is_ascii_digit()) {
        return Some("<number>");
    }
    // A number of a game in this library: letters and digits in five groups, and no secret.
    let is_id = value.len() == 36
        && value.split('-').map(str::len).eq([8, 4, 4, 4, 12])
        && value.bytes().all(|b| b == b'-' || b.is_ascii_hexdigit());
    let has = |kind: fn(&u8) -> bool| value.as_bytes().iter().any(kind);
    // Long words without digits are names in the code.
    (value.len() >= KEY_LENGTH && !is_id && has(u8::is_ascii_digit) && has(u8::is_ascii_alphabetic))
        .then_some("<key>")
}

impl Cleaner {
    pub fn new(home: &str, names: impl IntoIterator<Item = String>) -> Self {
        let mut names: Vec<_> = (names.into_iter())
            .map(|name| name.trim().to_owned())
            // Two letters stand in too many words.
            .filter(|name| name.chars().count() >= 3)
            .collect();
        // A longer one may hold a shorter one.
        names.sort_by_key(|name| std::cmp::Reverse(name.len()));
        names.dedup();
        Self {
            home: home.trim_end_matches(['\\', '/']).to_owned(),
            names,
        }
    }

    pub fn clean(&self, line: &str) -> String {
        let mut line = short_address(line);
        if !self.home.is_empty() {
            // Also as it is written in quotes, and with the other strokes.
            for home in [
                self.home.replace('\\', "\\\\"),
                self.home.clone(),
                self.home.replace('\\', "/"),
            ] {
                line = without(&line, &home, "%USERPROFILE%");
            }
        }
        let mut clean = String::with_capacity(line.len());
        let mut word = String::new();
        for c in line.chars().map(Some).chain([None]) {
            match c {
                Some(c) if is_word(c) => word.push(c),
                _ => {
                    clean.push_str(hidden(&word).unwrap_or(&word));
                    word.clear();
                    clean.extend(c);
                }
            }
        }
        // Last, as a name inside an address or a key goes with the whole of it.
        for name in &self.names {
            clean = without(&clean, name, "<name>");
        }
        clean
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_keys_and_addresses_are_taken_out() {
        let cleaner = Cleaner::new(
            r"C:\Users\Ada",
            ["Ada".to_owned(), "ada_games".into(), "PC".into()],
        );
        for (line, expected) in [
            (
                r"open C:\Users\ada\Games\a.exe failed",
                r"open %USERPROFILE%\Games\a.exe failed",
            ),
            (r#""C:\\Users\\Ada\\x""#, r#""%USERPROFILE%\\x""#),
            ("hello ADA, not Adam", "hello <name>, not Adam"),
            ("as ada_games on PC", "as <name> on PC"),
            ("to ada@example.com.", "to <e-mail>"),
            (
                "GET https://a.example/b?key=c&d=e (404)",
                "GET https://a.example/b?… (404)",
            ),
            ("https://ada:pw@a.example/b", "https://a.example/b"),
            ("steam 76561198000000001 app 220", "steam <number> app 220"),
            ("key=0123456789abcdef0123456789abcdef", "<key>"),
            (
                "game d73e0ee2-64a5-4fce-b063-e78dba81b579",
                "game d73e0ee2-64a5-4fce-b063-e78dba81b579",
            ),
            (
                "bohca_platform_windows::process_monitor",
                "bohca_platform_windows::process_monitor",
            ),
        ] {
            assert_eq!(cleaner.clean(line), expected);
        }
    }

    #[test]
    fn letters_that_change_their_length_do_no_harm() {
        let cleaner = Cleaner::new("", ["şule".to_owned()]);
        assert_eq!(cleaner.clean("İ şule ẞ"), "İ <name> ẞ");
    }
}

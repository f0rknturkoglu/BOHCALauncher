//! Bounded Valve KeyValues reader, including quoted paths, comments and old library lists.
use anyhow::{Result, bail, ensure};
use bohca_core::t;
#[derive(Clone, Debug)]
pub enum Value {
    Text(String),
    Object(Vec<(String, Value)>),
}
impl Value {
    pub fn get(&self, key: &str) -> Option<&Self> {
        if let Self::Object(entries) = self {
            entries
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v)
        } else {
            None
        }
    }
    pub fn text(&self) -> Option<&str> {
        if let Self::Text(s) = self {
            Some(s)
        } else {
            None
        }
    }
    pub fn entries(&self) -> &[(String, Value)] {
        if let Self::Object(entries) = self {
            entries
        } else {
            &[]
        }
    }
}
#[derive(Debug)]
enum Token {
    Text(String),
    Open,
    Close,
}
pub fn parse(input: &str) -> Result<Value> {
    ensure!(
        input.len() <= 4 * 1024 * 1024,
        t!("connectors.vdf_file_exceeds_4_mib_limit")
    );
    let mut chars = input.trim_start_matches('\u{feff}').chars().peekable();
    let mut tokens = vec![];
    while let Some(c) = chars.next() {
        if c.is_whitespace() {
            continue;
        }
        if c == '/' && chars.peek() == Some(&'/') {
            while chars.next().is_some_and(|c| c != '\n') {}
            continue;
        }
        match c {
            '{' => tokens.push(Token::Open),
            '}' => tokens.push(Token::Close),
            '"' => {
                let mut value = String::new();
                let mut ended = false;
                while let Some(c) = chars.next() {
                    if c == '"' {
                        ended = true;
                        break;
                    }
                    if c == '\\' {
                        match chars.next() {
                            Some('\\') => value.push('\\'),
                            Some('"') => value.push('"'),
                            Some(other) => {
                                value.push('\\');
                                value.push(other);
                            }
                            None => bail!(t!("connectors.unterminated_vdf_escape")),
                        }
                    } else {
                        value.push(c);
                    }
                }
                ensure!(ended, t!("connectors.unterminated_quoted_vdf_string"));
                tokens.push(Token::Text(value));
            }
            _ => {
                let mut value = String::from(c);
                while chars
                    .peek()
                    .is_some_and(|c| !c.is_whitespace() && *c != '{' && *c != '}')
                {
                    if let Some(c) = chars.next() {
                        value.push(c);
                    }
                }
                tokens.push(Token::Text(value));
            }
        }
    }
    fn object(
        tokens: &[Token],
        pos: &mut usize,
        depth: usize,
        expect_close: bool,
    ) -> Result<Value> {
        ensure!(depth <= 32, t!("connectors.vdf_nesting_exceeds_32_levels"));
        let mut entries = vec![];
        while *pos < tokens.len() {
            if matches!(tokens[*pos], Token::Close) {
                ensure!(expect_close, t!("connectors.unexpected_vdf_closing_brace"));
                *pos += 1;
                return Ok(Value::Object(entries));
            }
            let key = match &tokens[*pos] {
                Token::Text(s) => s.clone(),
                _ => bail!(t!("connectors.expected_vdf_key")),
            };
            *pos += 1;
            let value = match tokens.get(*pos) {
                Some(Token::Text(s)) => {
                    *pos += 1;
                    Value::Text(s.clone())
                }
                Some(Token::Open) => {
                    *pos += 1;
                    object(tokens, pos, depth + 1, true)?
                }
                _ => bail!(t!("connectors.missing_value_for_vdf_key", key = key)),
            };
            entries.push((key, value));
        }
        ensure!(!expect_close, t!("connectors.missing_vdf_closing_brace"));
        Ok(Value::Object(entries))
    }
    object(&tokens, &mut 0, 0, false)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_comments_and_escaped_paths() -> Result<()> {
        let v = parse(
            r#"// comment
    "libraryfolders" { "0" { "path" "D:\\Steam Library" } "1" "E:\\Old Library" }"#,
        )?;
        assert_eq!(
            v.get("libraryfolders")
                .and_then(|v| v.get("0"))
                .and_then(|v| v.get("path"))
                .and_then(Value::text),
            Some("D:\\Steam Library")
        );
        Ok(())
    }
    #[test]
    fn malformed_is_not_an_empty_snapshot() {
        assert!(parse("\"AppState\" { \"appid\" \"10\"").is_err());
        assert!(parse("\"unfinished").is_err());
    }
}

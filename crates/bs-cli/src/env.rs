//! Pure, non-mutating `.env` file reader.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

/// Default Brawl Stars API proxy base URL.
pub const DEFAULT_API_BASE_URL: &str = "https://bsproxy.royaleapi.dev/v1";

pub const API_KEY_ENV: &str = "BS_API_KEY";
pub const API_BASE_URL_ENV: &str = "BS_API_BASE_URL";
pub const ALLOWED_ORIGINS_ENV: &str = "BS_ALLOWED_ORIGINS";

/// Errors while loading or parsing an optional `.env` file.
///
/// Error messages intentionally never echo raw line contents, so malformed
/// lines containing secret values cannot leak through diagnostics.
#[derive(Debug)]
pub enum EnvLoadError {
    Io {
        path: String,
        source: std::io::Error,
    },
    MalformedLine {
        line_number: usize,
    },
}

impl fmt::Display for EnvLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => {
                write!(f, "failed to read env file '{path}': {source}")
            }
            Self::MalformedLine { line_number } => {
                write!(
                    f,
                    "malformed .env entry on line {line_number}: expected KEY=VALUE"
                )
            }
        }
    }
}

impl std::error::Error for EnvLoadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::MalformedLine { .. } => None,
        }
    }
}

fn trim_ascii_start(value: &str) -> &str {
    value.trim_start_matches(|ch: char| ch.is_ascii_whitespace())
}

fn trim_ascii_end(value: &str) -> &str {
    value.trim_end_matches(|ch: char| ch.is_ascii_whitespace())
}

fn strip_unquoted_comment(value: &str) -> &str {
    let mut previous: Option<char> = None;
    for (index, ch) in value.char_indices() {
        if ch == '#' && previous.is_some_and(|prev| prev.is_ascii_whitespace()) {
            return trim_ascii_end(&value[..index]);
        }
        previous = Some(ch);
    }
    trim_ascii_end(value)
}

fn parse_value(raw_value: &str, line_number: usize) -> Result<String, EnvLoadError> {
    let stripped_leading = trim_ascii_start(raw_value);
    if let Some(quote) = stripped_leading
        .chars()
        .next()
        .filter(|ch| *ch == '\'' || *ch == '"')
    {
        let after_opening = &stripped_leading[quote.len_utf8()..];
        let Some(closing_index) = after_opening.find(quote) else {
            return Err(EnvLoadError::MalformedLine { line_number });
        };
        let inner = &after_opening[..closing_index];
        let after_closing = &after_opening[closing_index + quote.len_utf8()..];
        if !after_closing.is_empty() {
            if !after_closing.starts_with(|ch: char| ch.is_ascii_whitespace()) {
                return Err(EnvLoadError::MalformedLine { line_number });
            }
            let trailing = trim_ascii_start(after_closing);
            if !trailing.is_empty() && !trailing.starts_with('#') {
                return Err(EnvLoadError::MalformedLine { line_number });
            }
        }
        Ok(inner.to_string())
    } else {
        let value = strip_unquoted_comment(raw_value);
        Ok(trim_ascii_start(value).to_string())
    }
}

/// Parse simple `.env` contents into a key/value map.
///
/// Values are kept literal: matching outer single or double quotes are removed,
/// `$` is never expanded, and `=` characters inside values are preserved.
pub fn parse_dotenv(input: &str) -> Result<BTreeMap<String, String>, EnvLoadError> {
    let mut map = BTreeMap::new();

    for (index, raw_line) in input.lines().enumerate() {
        let line_number = index + 1;
        let line = trim_ascii_start(raw_line);

        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        let line = if let Some(rest) = line.strip_prefix("export") {
            if rest.starts_with(|ch: char| ch.is_ascii_whitespace()) {
                trim_ascii_start(rest)
            } else {
                line
            }
        } else {
            line
        };

        let Some((raw_key, raw_value)) = line.split_once('=') else {
            return Err(EnvLoadError::MalformedLine { line_number });
        };

        let key = trim_ascii_start(raw_key);
        let key = trim_ascii_end(key);
        if key.is_empty() {
            return Err(EnvLoadError::MalformedLine { line_number });
        }

        let value = parse_value(raw_value, line_number)?;
        map.insert(key.to_string(), value);
    }

    Ok(map)
}

/// Load a `.env` file if it exists; a missing file yields an empty map.
pub fn load_dotenv_optional(path: &Path) -> Result<BTreeMap<String, String>, EnvLoadError> {
    match std::fs::read_to_string(path) {
        Ok(contents) => parse_dotenv(&contents),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(source) => Err(EnvLoadError::Io {
            path: path.display().to_string(),
            source,
        }),
    }
}

/// Resolve a setting with a non-empty process environment value overriding the
/// `.env` file map.
pub fn resolve_setting(
    key: &str,
    env_lookup: impl FnOnce(&str) -> Option<String>,
    file_map: &BTreeMap<String, String>,
) -> Option<String> {
    if let Some(value) = env_lookup(key)
        && !value.is_empty()
    {
        return Some(value);
    }
    file_map.get(key).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_comments_export_quotes_equals_and_literal_dollars() {
        let input = r#"
# full-line comment
   # indented comment

PLAIN=value
export EXPORTED=from-export
SINGLE='hello $foo # keep'
DOUBLE="jwt.abc=def== $foo # keep"
UNQUOTED=jwt.abc=def==
UNQUOTED_DOLLAR=$foo
HASH_NO_SPACE=abc#def
HASH_COMMENT=abc # trailing comment
HASH_COMMENT_TAB=abc	# tab comment
QUOTED_WITH_COMMENT="quoted value" # comment after quote
SPACED = trimmed value
EMPTY=
"#;

        let map = parse_dotenv(input).expect("parse dotenv");
        assert_eq!(map.get("PLAIN").map(String::as_str), Some("value"));
        assert_eq!(map.get("EXPORTED").map(String::as_str), Some("from-export"));
        assert_eq!(
            map.get("SINGLE").map(String::as_str),
            Some("hello $foo # keep")
        );
        assert_eq!(
            map.get("DOUBLE").map(String::as_str),
            Some("jwt.abc=def== $foo # keep")
        );
        assert_eq!(
            map.get("UNQUOTED").map(String::as_str),
            Some("jwt.abc=def==")
        );
        assert_eq!(map.get("UNQUOTED_DOLLAR").map(String::as_str), Some("$foo"));
        assert_eq!(
            map.get("HASH_NO_SPACE").map(String::as_str),
            Some("abc#def")
        );
        assert_eq!(map.get("HASH_COMMENT").map(String::as_str), Some("abc"));
        assert_eq!(map.get("HASH_COMMENT_TAB").map(String::as_str), Some("abc"));
        assert_eq!(
            map.get("QUOTED_WITH_COMMENT").map(String::as_str),
            Some("quoted value")
        );
        assert_eq!(map.get("SPACED").map(String::as_str), Some("trimmed value"));
        assert_eq!(map.get("EMPTY").map(String::as_str), Some(""));
        assert!(!map.contains_key("# full-line comment"));
    }

    #[test]
    fn malformed_line_error_never_echoes_secret_canary() {
        let input = "GOOD=value\nSECRET_CANARY_999\n";
        let error = parse_dotenv(input).expect_err("malformed line must fail");
        let message = error.to_string();
        assert!(!message.contains("SECRET_CANARY_999"));
        assert!(message.contains("line 2"));
    }

    #[test]
    fn process_env_overrides_dotenv_when_non_empty() {
        let map = parse_dotenv("BS_API_KEY=file-key\nOTHER=file-other\n").expect("parse dotenv");

        let from_process = resolve_setting(
            "BS_API_KEY",
            |key| (key == "BS_API_KEY").then(|| "process-key".to_string()),
            &map,
        );
        assert_eq!(from_process.as_deref(), Some("process-key"));

        let empty_process_falls_back = resolve_setting("BS_API_KEY", |_| Some(String::new()), &map);
        assert_eq!(empty_process_falls_back.as_deref(), Some("file-key"));

        let missing = resolve_setting("MISSING", |_| None, &map);
        assert_eq!(missing, None);
    }

    #[test]
    fn missing_optional_dotenv_returns_empty_map() {
        let path = std::env::temp_dir().join(format!(
            "bs-cli-missing-dotenv-{}-does-not-exist",
            std::process::id()
        ));
        let map = load_dotenv_optional(&path).expect("missing file is optional");
        assert!(map.is_empty());
    }
}

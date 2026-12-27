use crate::error::CoreError;

/// Characters allowed in a Brawl Stars player tag (after `#` is removed).
pub const TAG_ALPHABET: &str = "0289PYLQGRJCUV";

/// Normalize a raw player tag.
///
/// Trims surrounding whitespace, strips a single optional leading `#`, uppercases
/// ASCII characters, and validates that the remaining tag is non-empty and uses
/// only the Brawl Stars tag alphabet. The returned tag has no leading `#`.
pub fn normalize_player_tag(raw: &str) -> Result<String, CoreError> {
    let trimmed = raw.trim();
    let without_hash = trimmed.strip_prefix('#').unwrap_or(trimmed);

    if without_hash.is_empty() {
        return Err(CoreError::InvalidTag(raw.to_string()));
    }

    let normalized = without_hash.to_ascii_uppercase();
    if !normalized.chars().all(|ch| TAG_ALPHABET.contains(ch)) {
        return Err(CoreError::InvalidTag(raw.to_string()));
    }

    Ok(normalized)
}

/// Percent-encode a normalized tag for use in a URL path segment.
pub fn encode_tag_for_url(normalized: &str) -> String {
    format!("%23{normalized}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_leading_hash_lowercase_and_whitespace() {
        assert_eq!(
            normalize_player_tag("  #8p2lq0y9r  "),
            Ok("8P2LQ0Y9R".to_string())
        );
        assert_eq!(normalize_player_tag("2vjc9"), Ok("2VJC9".to_string()));
    }

    #[test]
    fn rejects_empty_and_invalid_characters() {
        assert!(matches!(
            normalize_player_tag(""),
            Err(CoreError::InvalidTag(_))
        ));
        assert!(matches!(
            normalize_player_tag("   "),
            Err(CoreError::InvalidTag(_))
        ));
        assert!(matches!(
            normalize_player_tag("#"),
            Err(CoreError::InvalidTag(_))
        ));
        assert!(matches!(
            normalize_player_tag("8P2LQ0Y9O"),
            Err(CoreError::InvalidTag(_))
        ));
        assert!(matches!(
            normalize_player_tag("8P2LQ0Y9I"),
            Err(CoreError::InvalidTag(_))
        ));
        assert!(matches!(
            normalize_player_tag("8P2 LQ0"),
            Err(CoreError::InvalidTag(_))
        ));
    }

    #[test]
    fn rejects_double_hash() {
        assert!(matches!(
            normalize_player_tag("##8P2LQ0Y9R"),
            Err(CoreError::InvalidTag(_))
        ));
    }

    #[test]
    fn encodes_normalized_tag_for_url() {
        let normalized = normalize_player_tag("#8P2LQ0Y9R").expect("valid tag");
        assert_eq!(encode_tag_for_url(&normalized), "%238P2LQ0Y9R");
    }
}

use thiserror::Error;

/// Errors produced by the pure `bs-core` engine.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CoreError {
    /// A player tag was empty or contained characters outside the tag alphabet.
    #[error("invalid player tag: {0}")]
    InvalidTag(String),

    /// A meta catalog or configuration failed structural validation.
    #[error("invalid meta configuration: {0}")]
    InvalidMetaConfig(String),

    /// A score or weight was NaN or infinite.
    #[error("non-finite score: {0}")]
    NonFiniteScore(String),

    /// A referenced brawler was not present in the catalog.
    #[error("unknown brawler: {0}")]
    UnknownBrawler(String),
}

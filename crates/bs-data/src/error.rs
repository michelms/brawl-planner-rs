use bs_core::CoreError;
use thiserror::Error;

/// Errors produced by the `bs-data` I/O and API layer.
#[derive(Debug, Error)]
pub enum DataError {
    #[error(transparent)]
    Core(#[from] CoreError),

    /// Sanitized transport error; never contains request headers or API keys.
    #[error("HTTP error: {0}")]
    Http(String),

    #[error("disallowed host for {url}: {reason}")]
    DisallowedHost { url: String, reason: String },

    #[error("unauthorized IP (HTTP {status}): {hint}")]
    UnauthorizedIp { status: u16, hint: String },

    #[error("invalid API credentials (HTTP {status}): {hint}")]
    InvalidCredentials { status: u16, hint: String },

    #[error("player not found: {tag}")]
    PlayerNotFound { tag: String },

    #[error("icon not found")]
    IconNotFound,

    #[error("icon response exceeds maximum allowed size")]
    IconTooLarge,

    #[error("unsupported icon content type")]
    UnsupportedIconContentType,

    #[error("rate limited by upstream (retry after: {retry_after_secs:?} seconds)")]
    RateLimited { retry_after_secs: Option<u64> },

    #[error("upstream returned HTTP {status} for {url}")]
    UpstreamStatus { status: u16, url: String },

    #[error("invalid configuration: {0}")]
    InvalidConfig(String),

    #[error("I/O error for {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("JSON error ({context}): {source}")]
    Json {
        context: String,
        #[source]
        source: serde_json::Error,
    },

    #[error("TOML error for {path}: {source}")]
    Toml {
        path: String,
        #[source]
        source: toml::de::Error,
    },

    #[error("cache corruption: {0}")]
    CacheCorruption(String),
}

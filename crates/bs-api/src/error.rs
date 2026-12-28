use axum::Json;
use axum::http::HeaderValue;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use bs_core::CoreError;
use bs_data::DataError;
use serde::Serialize;
use thiserror::Error;

/// Sanitized API error returned as JSON by all routes.
#[derive(Debug, Error)]
pub enum ApiError {
    #[error("invalid player tag")]
    InvalidTag,

    #[error("{0}")]
    BadRequest(String),

    #[error("player not found")]
    PlayerNotFound,

    #[error("not found")]
    NotFound,

    #[error("rate limited")]
    RateLimited { retry_after_secs: Option<u64> },

    #[error("upstream game API authorization failed")]
    UpstreamAuth,

    #[error("upstream game API unavailable")]
    UpstreamUnavailable,

    #[error("internal server error")]
    Internal,
}

#[derive(Debug, Serialize)]
pub struct ErrorBody {
    pub error: String,
    pub code: &'static str,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code, message, retry_after) = match self {
            Self::InvalidTag => (
                StatusCode::BAD_REQUEST,
                "invalid_tag",
                "invalid player tag".to_string(),
                None,
            ),
            Self::BadRequest(message) => (StatusCode::BAD_REQUEST, "bad_request", message, None),
            Self::PlayerNotFound => (
                StatusCode::NOT_FOUND,
                "player_not_found",
                "player not found".to_string(),
                None,
            ),
            Self::NotFound => (
                StatusCode::NOT_FOUND,
                "not_found",
                "not found".to_string(),
                None,
            ),
            Self::RateLimited { retry_after_secs } => (
                StatusCode::TOO_MANY_REQUESTS,
                "rate_limited",
                "rate limited".to_string(),
                retry_after_secs,
            ),
            Self::UpstreamAuth => (
                StatusCode::BAD_GATEWAY,
                "upstream_auth_failed",
                "upstream game API authorization failed".to_string(),
                None,
            ),
            Self::UpstreamUnavailable => (
                StatusCode::BAD_GATEWAY,
                "upstream_unavailable",
                "upstream game API unavailable".to_string(),
                None,
            ),
            Self::Internal => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal_error",
                "internal server error".to_string(),
                None,
            ),
        };

        let body = Json(ErrorBody {
            error: message,
            code,
        });
        let mut response = (status, body).into_response();
        if let Some(seconds) = retry_after
            && let Ok(value) = HeaderValue::from_str(&seconds.to_string())
        {
            response.headers_mut().insert(header::RETRY_AFTER, value);
        }
        response
    }
}

impl From<CoreError> for ApiError {
    fn from(error: CoreError) -> Self {
        match error {
            CoreError::InvalidTag(_) => Self::InvalidTag,
            CoreError::InvalidMetaConfig(_)
            | CoreError::NonFiniteScore(_)
            | CoreError::UnknownBrawler(_) => Self::Internal,
        }
    }
}

impl From<DataError> for ApiError {
    fn from(error: DataError) -> Self {
        match error {
            DataError::Core(core) => Self::from(core),
            DataError::PlayerNotFound { .. } => Self::PlayerNotFound,
            DataError::IconNotFound => Self::NotFound,
            DataError::IconTooLarge | DataError::UnsupportedIconContentType => {
                Self::UpstreamUnavailable
            }
            DataError::RateLimited { retry_after_secs } => Self::RateLimited { retry_after_secs },
            DataError::UnauthorizedIp { .. } | DataError::InvalidCredentials { .. } => {
                Self::UpstreamAuth
            }
            DataError::UpstreamStatus { status, .. } => {
                if status == 403 {
                    Self::UpstreamAuth
                } else {
                    Self::UpstreamUnavailable
                }
            }
            DataError::Http(_)
            | DataError::DisallowedHost { .. }
            | DataError::InvalidConfig(_)
            | DataError::Io { .. }
            | DataError::Json { .. }
            | DataError::Toml { .. }
            | DataError::CacheCorruption(_) => Self::Internal,
        }
    }
}

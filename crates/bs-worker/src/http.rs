//! Worker HTTP glue: response builders with mandatory security headers and a
//! `worker::Fetch` outbound helper with manual, allowlist-checked redirects.

use bs_data::DataError;
use serde::Serialize;
use worker::{Fetch, Headers, Method, Request, RequestInit, RequestRedirect, Response, Url};

use crate::logic::{
    ApiError, ErrorBody, ICON_HIT_CACHE_CONTROL, ICON_MISS_CACHE_CONTROL, MAX_REDIRECT_HOPS,
    SECURITY_HEADERS,
};

const ERROR_INTERNAL_JSON: &str = r#"{"error":"internal server error","code":"internal_error"}"#;

/// Build a Worker response, always attaching the strict CSP and security
/// headers (Workers Static Assets `_headers` does not cover Worker responses).
pub fn build_response(status: u16, body: Vec<u8>, extra_headers: &[(&str, &str)]) -> Response {
    let headers = Headers::new();
    for (name, value) in extra_headers {
        let _ = headers.set(name, value);
    }
    for (name, value) in SECURITY_HEADERS {
        let _ = headers.set(name, value);
    }
    Response::builder()
        .with_status(status)
        .with_headers(headers)
        .fixed(body)
}

pub fn json_response<T: Serialize>(
    value: &T,
    status: u16,
    cache_control: Option<&str>,
) -> Response {
    match serde_json::to_vec(value) {
        Ok(body) => match cache_control {
            Some(cache_control) => build_response(
                status,
                body,
                &[
                    ("Content-Type", "application/json"),
                    ("Cache-Control", cache_control),
                ],
            ),
            None => build_response(status, body, &[("Content-Type", "application/json")]),
        },
        Err(_) => build_response(
            500,
            ERROR_INTERNAL_JSON.as_bytes().to_vec(),
            &[("Content-Type", "application/json")],
        ),
    }
}

pub fn error_response(error: &ApiError) -> Response {
    let parts = error.parts();
    let body = ErrorBody {
        error: parts.message,
        code: parts.code,
    };
    let retry_after = parts.retry_after_secs.map(|secs| secs.to_string());
    let mut headers: Vec<(&str, &str)> = vec![("Content-Type", "application/json")];
    if let Some(value) = retry_after.as_deref() {
        headers.push(("Retry-After", value));
    }
    match serde_json::to_vec(&body) {
        Ok(bytes) => build_response(parts.status, bytes, &headers),
        Err(_) => build_response(
            500,
            ERROR_INTERNAL_JSON.as_bytes().to_vec(),
            &[("Content-Type", "application/json")],
        ),
    }
}

pub fn icon_missing_response() -> Response {
    let body = ErrorBody {
        error: "not found".to_string(),
        code: "not_found",
    };
    match serde_json::to_vec(&body) {
        Ok(bytes) => build_response(
            404,
            bytes,
            &[
                ("Content-Type", "application/json"),
                ("Cache-Control", ICON_MISS_CACHE_CONTROL),
            ],
        ),
        Err(_) => build_response(
            500,
            ERROR_INTERNAL_JSON.as_bytes().to_vec(),
            &[("Content-Type", "application/json")],
        ),
    }
}

pub fn icon_found_response(bytes: Vec<u8>, content_type: &'static str) -> Response {
    build_response(
        200,
        bytes,
        &[
            ("Content-Type", content_type),
            ("Cache-Control", ICON_HIT_CACHE_CONTROL),
        ],
    )
}

pub fn no_content_response() -> Response {
    build_response(204, Vec::new(), &[])
}

fn is_redirect_status(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

pub struct UpstreamResponse {
    response: Response,
}

impl UpstreamResponse {
    pub fn status(&self) -> u16 {
        self.response.status_code()
    }

    pub fn header(&self, name: &str) -> Option<String> {
        self.response.headers().get(name).unwrap_or_default()
    }

    pub async fn into_bytes(mut self) -> Result<Vec<u8>, DataError> {
        self.response
            .bytes()
            .await
            .map_err(|_| DataError::Http("response body error".to_string()))
    }
}

/// Fetch with `redirect: "manual"`, following at most `MAX_REDIRECT_HOPS`
/// redirects and re-validating every `Location` against the host allowlist.
pub async fn fetch_with_redirects(
    initial_url: Url,
    headers: &[(&str, &str)],
    validate_redirect: fn(&Url) -> Result<(), DataError>,
) -> Result<UpstreamResponse, DataError> {
    let mut current = initial_url;
    for hop in 0..=MAX_REDIRECT_HOPS {
        let request_headers = Headers::new();
        for (name, value) in headers {
            request_headers
                .set(name, value)
                .map_err(|_| DataError::Http("request failed".to_string()))?;
        }

        let mut init = RequestInit::new();
        init.with_method(Method::Get);
        init.with_headers(request_headers);
        init.with_redirect(RequestRedirect::Manual);

        let request = Request::new_with_init(current.as_str(), &init)
            .map_err(|_| DataError::Http("request failed".to_string()))?;
        let response = Fetch::Request(request)
            .send()
            .await
            .map_err(|_| DataError::Http("request failed".to_string()))?;
        let status = response.status_code();

        if is_redirect_status(status) {
            if hop == MAX_REDIRECT_HOPS {
                return Err(DataError::Http("redirect blocked or failed".to_string()));
            }
            let location = match response.headers().get("Location") {
                Ok(Some(value)) if !value.trim().is_empty() => value,
                _ => return Err(DataError::Http("redirect blocked or failed".to_string())),
            };
            let next = current
                .join(location.trim())
                .map_err(|_| DataError::Http("redirect blocked or failed".to_string()))?;
            validate_redirect(&next)?;
            current = next;
            continue;
        }

        return Ok(UpstreamResponse { response });
    }

    Err(DataError::Http("redirect blocked or failed".to_string()))
}

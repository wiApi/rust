use reqwest::header::HeaderMap;
use serde_json::{Map, Value};
use thiserror::Error;

use crate::time::{parse_http_date, unix_now};

/// Stable `error.code` values documented by the API
/// (<https://docs.wi.api.br/api/errors/>). Branch on these, never on the
/// message. [`WiError::code`] is an open string: a newer server can add codes,
/// so keep a default arm.
pub mod codes {
    pub const UNAUTHORIZED: &str = "unauthorized";
    pub const API_KEY_EXPIRED: &str = "api_key_expired";
    pub const RATE_LIMITED: &str = "rate_limited";
    pub const SEND_RATE_EXCEEDED: &str = "send_rate_exceeded";
    pub const SENDING_FROZEN: &str = "sending_frozen";
    pub const PAYMENT_REQUIRED: &str = "payment_required";
    pub const KEY_FORBIDDEN: &str = "key_forbidden";
    pub const IP_NOT_ALLOWED: &str = "ip_not_allowed";
    pub const SESSION_FORBIDDEN: &str = "session_forbidden";
    pub const INSTANCE_LIMIT: &str = "instance_limit";
    pub const NO_ORGANIZATION: &str = "no_organization";
    pub const CHAT_REFUSED: &str = "chat_refused";
    pub const NOT_IN_GROUP: &str = "not_in_group";
    pub const GROUP_ADMINS_ONLY: &str = "group_admins_only";
    pub const SESSION_NOT_FOUND: &str = "session_not_found";
    pub const SESSION_NOT_IN_INSTALLATION: &str = "session_not_in_installation";
    pub const SESSION_NAME_AMBIGUOUS: &str = "session_name_ambiguous";
    pub const MISSING_SESSION: &str = "missing_session";
    pub const NOT_CONNECTED: &str = "not_connected";
    pub const LOGGED_OUT: &str = "logged_out";
    pub const ENGINE_UNREACHABLE: &str = "engine_unreachable";
    pub const ENGINE_ERROR: &str = "engine_error";
    pub const SERVICE_UNAVAILABLE: &str = "service_unavailable";
    pub const UPSTREAM_ERROR: &str = "upstream_error";
    pub const INVALID_INPUT: &str = "invalid_input";
    pub const INVALID_JID: &str = "invalid_jid";
    pub const INVALID_NAME: &str = "invalid_name";
    pub const INVALID_METADATA: &str = "invalid_metadata";
    pub const INVALID_EVENTS: &str = "invalid_events";
    pub const INVALID_IDEMPOTENCY_KEY: &str = "invalid_idempotency_key";
    pub const URL_NOT_ALLOWED: &str = "url_not_allowed";
    pub const NOT_FOUND: &str = "not_found";
    pub const NOT_ON_WHATSAPP: &str = "not_on_whatsapp";
    pub const NAME_TAKEN: &str = "name_taken";
    pub const CONFLICT: &str = "conflict";
    pub const IDEMPOTENCY_CONFLICT: &str = "idempotency_conflict";
    pub const IDEMPOTENCY_IN_PROGRESS: &str = "idempotency_in_progress";
    pub const INTERACTIVE_NOT_DELIVERED: &str = "interactive_not_delivered";
    pub const MEDIA_FAILED: &str = "media_failed";
    pub const UPLOAD_FAILED: &str = "upload_failed";
    pub const MEDIA_GONE: &str = "media_gone";
    pub const UNSUPPORTED: &str = "unsupported";
    pub const MEDIA_NOT_FOUND: &str = "media_not_found";
    pub const MEDIA_NOT_READY: &str = "media_not_ready";
    pub const MEDIA_TOO_LARGE: &str = "media_too_large";
    pub const UPLOAD_URL_INVALID: &str = "upload_url_invalid";
    pub const UPLOAD_URL_EXPIRED: &str = "upload_url_expired";
    pub const UPLOAD_ALREADY_USED: &str = "upload_already_used";
    pub const SIZE_MISMATCH: &str = "size_mismatch";
    pub const HASH_MISMATCH: &str = "hash_mismatch";
    pub const MIME_MISMATCH: &str = "mime_mismatch";
    pub const INTERNAL_ERROR: &str = "internal_error";
}

/// Errors of the SDK. Non-exhaustive: a `match` needs a `_` arm, so a future
/// variant does not break your build.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum WiError {
    /// The API answered with a non-2xx status.
    #[error("HTTP {status}: {message}")]
    Api {
        /// HTTP status of the response.
        status: u16,
        message: String,
        /// Stable error code (see [`codes`]), when the API sent one.
        code: Option<String>,
        /// Seconds to wait before retrying: the body's `retryAfterSeconds`,
        /// else the `Retry-After` header (delta-seconds or HTTP date). Set on
        /// `429` and on `service_unavailable` / `idempotency_in_progress`.
        retry_after_seconds: Option<u64>,
        /// The other fields of the error object (`requiredScope`, `reason`,
        /// `frozenAt`, ...). Empty when there are none.
        details: Map<String, Value>,
    },

    #[error("request error: {0}")]
    Request(#[from] reqwest::Error),

    #[error("serialize error: {0}")]
    Serialize(#[from] serde_json::Error),

    /// The system random number generator failed (needed to generate a
    /// webhook secret).
    #[error("could not read random bytes: {0}")]
    Random(String),
}

impl WiError {
    /// HTTP status of an API error.
    pub fn status(&self) -> Option<u16> {
        match self {
            Self::Api { status, .. } => Some(*status),
            _ => None,
        }
    }

    /// Stable error code of an API error (see [`codes`]).
    pub fn code(&self) -> Option<&str> {
        match self {
            Self::Api { code, .. } => code.as_deref(),
            _ => None,
        }
    }

    /// Seconds to wait before retrying, when the API said so.
    pub fn retry_after_seconds(&self) -> Option<u64> {
        match self {
            Self::Api {
                retry_after_seconds,
                ..
            } => *retry_after_seconds,
            _ => None,
        }
    }

    /// `true` for `429`: wait [`retry_after_seconds`](Self::retry_after_seconds) and repeat.
    pub fn is_rate_limited(&self) -> bool {
        self.status() == Some(429)
    }

    pub(crate) async fn from_response(res: reqwest::Response) -> WiError {
        let status = res.status().as_u16();
        let headers = res.headers().clone();
        let body = res.bytes().await.unwrap_or_default();
        Self::from_parts(status, &headers, &body, unix_now())
    }

    /// Current shape: `{"error":{"code","message",...extra}}`. The legacy flat
    /// shape `{"error":"...","message":"...","code":"..."}` is still read.
    pub(crate) fn from_parts(status: u16, headers: &HeaderMap, body: &[u8], now: i64) -> WiError {
        let mut message = format!("HTTP {status}");
        let mut code = None;
        let mut retry_after_seconds = None;
        let mut details = Map::new();

        if let Ok(Value::Object(body)) = serde_json::from_slice::<Value>(body) {
            let nested = body.get("error").and_then(Value::as_object);
            let source = nested.unwrap_or(&body);
            let text = |m: &Map<String, Value>, k: &str| {
                m.get(k).and_then(Value::as_str).map(str::to_owned)
            };
            if nested.is_some() {
                message = text(source, "message").unwrap_or(message);
                code = text(source, "code");
            } else {
                message = text(&body, "message").unwrap_or(message);
                message = text(&body, "error").unwrap_or(message);
                code = text(&body, "code");
            }
            for (k, v) in source {
                if !matches!(k.as_str(), "code" | "message" | "error") {
                    details.insert(k.clone(), v.clone());
                }
            }
            retry_after_seconds = source
                .get("retryAfterSeconds")
                .or_else(|| body.get("retryAfterSeconds"))
                .and_then(Value::as_f64)
                .filter(|s| s.is_finite() && *s >= 0.0)
                .map(|s| s.ceil() as u64);
        }

        if retry_after_seconds.is_none() {
            retry_after_seconds = headers
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| parse_retry_after(v, now));
        }

        WiError::Api {
            status,
            message,
            code,
            retry_after_seconds,
            details,
        }
    }
}

/// `Retry-After` is either delta-seconds or an HTTP date.
fn parse_retry_after(value: &str, now: i64) -> Option<u64> {
    let v = value.trim();
    if !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()) {
        return v.parse().ok();
    }
    parse_http_date(v).map(|at| (at - now).max(0) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn api(status: u16, headers: &[(&str, &str)], body: &str, now: i64) -> WiError {
        let mut h = HeaderMap::new();
        for (k, v) in headers {
            h.insert(
                reqwest::header::HeaderName::from_bytes(k.as_bytes()).unwrap(),
                v.parse().unwrap(),
            );
        }
        WiError::from_parts(status, &h, body.as_bytes(), now)
    }

    #[test]
    fn retry_after_header_accepts_seconds_and_http_dates() {
        let e = api(503, &[("retry-after", "7")], "", 0);
        assert_eq!(e.retry_after_seconds(), Some(7));

        // 784_111_777 = Sun, 06 Nov 1994 08:49:37 GMT
        let date = "Sun, 06 Nov 1994 08:49:37 GMT";
        let e = api(503, &[("retry-after", date)], "", 784_111_777 - 30);
        assert_eq!(e.retry_after_seconds(), Some(30));
        // A date in the past never goes negative.
        let e = api(503, &[("retry-after", date)], "", 784_111_777 + 30);
        assert_eq!(e.retry_after_seconds(), Some(0));

        let e = api(503, &[("retry-after", "soon")], "", 0);
        assert_eq!(e.retry_after_seconds(), None);
    }
}

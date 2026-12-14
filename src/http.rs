//! Transport shared by every route group. Internal: the public surface is
//! [`crate::Session`], [`crate::groups::Groups`], [`crate::webhooks_api::Webhooks`]
//! and [`crate::media::MediaClient`].

use bytes::Bytes;
use reqwest::{header::HeaderMap, Method};
use serde::{de::DeserializeOwned, Serialize};
use std::time::Duration;

use crate::error::WiError;

/// Percent-encodes one path segment: a session name may hold spaces, `/`, `?`,
/// `–` or emoji.
pub(crate) fn segment(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub(crate) struct Transport {
    pub(crate) http: reqwest::Client,
    pub(crate) base_url: String,
    pub(crate) api_key: String,
    pub(crate) timeout: Duration,
}

/// One request to the API.
pub(crate) struct Request {
    method: Method,
    /// Below the base URL, starting with `/`, already percent-encoded.
    path: String,
    query: Vec<(&'static str, String)>,
    body: Option<Vec<u8>>,
    idempotency_key: Option<String>,
    timeout: Option<Duration>,
}

impl Request {
    pub(crate) fn new(method: Method, path: impl Into<String>) -> Self {
        Self {
            method,
            path: path.into(),
            query: Vec::new(),
            body: None,
            idempotency_key: None,
            timeout: None,
        }
    }

    pub(crate) fn get(path: impl Into<String>) -> Self {
        Self::new(Method::GET, path)
    }

    pub(crate) fn post(path: impl Into<String>) -> Self {
        Self::new(Method::POST, path)
    }

    /// Routes outside `/sessions/{id}` (`/chat/*`, `/groups/*`, `/user/*`)
    /// name the session in `session_id`, which the API reads like the
    /// `x-instance` header: a header cannot carry a name outside Latin-1, a
    /// query can.
    pub(crate) fn instance(self, session: &str) -> Self {
        self.query("session_id", session)
    }

    pub(crate) fn query(mut self, key: &'static str, value: impl ToString) -> Self {
        self.query.push((key, value.to_string()));
        self
    }

    pub(crate) fn query_opt<V: ToString>(self, key: &'static str, value: Option<V>) -> Self {
        match value {
            Some(v) => self.query(key, v),
            None => self,
        }
    }

    pub(crate) fn json<B: Serialize + ?Sized>(mut self, body: &B) -> Result<Self, WiError> {
        self.body = Some(serde_json::to_vec(body)?);
        Ok(self)
    }

    pub(crate) fn idempotency_key(mut self, key: Option<&str>) -> Self {
        self.idempotency_key = key.map(str::to_owned);
        self
    }

    pub(crate) fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }
}

pub(crate) struct Reply {
    pub(crate) body: Bytes,
    pub(crate) headers: HeaderMap,
}

impl Reply {
    /// Decodes the JSON body; an empty 2xx body is the default value.
    pub(crate) fn json<R: DeserializeOwned + Default>(&self) -> Result<R, WiError> {
        if self.body.iter().all(u8::is_ascii_whitespace) {
            return Ok(R::default());
        }
        Ok(serde_json::from_slice(&self.body)?)
    }
}

impl Transport {
    /// Sends the request. A non-2xx answer is a [`WiError::Api`].
    pub(crate) async fn send(&self, req: Request) -> Result<Reply, WiError> {
        let mut rb = self
            .http
            .request(req.method, format!("{}{}", self.base_url, req.path))
            .header("x-api-key", &self.api_key)
            .timeout(req.timeout.unwrap_or(self.timeout));
        if !req.query.is_empty() {
            rb = rb.query(&req.query);
        }
        if let Some(key) = req.idempotency_key {
            rb = rb.header("idempotency-key", key);
        }
        if let Some(body) = req.body {
            rb = rb.header("content-type", "application/json").body(body);
        }
        let res = rb.send().await?;
        let status = res.status();
        let headers = res.headers().clone();
        if !status.is_success() {
            return Err(crate::error::WiError::from_response(res).await);
        }
        Ok(Reply {
            body: res.bytes().await?,
            headers,
        })
    }

    pub(crate) async fn json<R: DeserializeOwned + Default>(
        &self,
        req: Request,
    ) -> Result<R, WiError> {
        self.send(req).await?.json()
    }
}

//! Webhook registrations of a session (`/webhooks`). To verify the
//! deliveries you receive, see [`crate::webhook`].

use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::Arc, time::SystemTime};

use crate::{
    error::WiError,
    http::{segment, Request, Transport},
    time::format_rfc3339,
};
use reqwest::Method;

/// A registered webhook. `secret` only comes in the response of
/// [`Webhooks::create`]; `list` and `update` carry `has_secret` and
/// `secret_fingerprint`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Webhook {
    pub id: String,
    pub session_id: String,
    pub url: String,
    /// Only in the response of `create`. Store it.
    pub secret: Option<String>,
    pub has_secret: bool,
    /// First 8 hex characters of the SHA-256 of the secret.
    pub secret_fingerprint: Option<String>,
    pub label: Option<String>,
    pub created_by_key_id: Option<String>,
    pub events: Vec<String>,
    pub retry_count: u32,
    /// `true`: deliveries also carry the legacy body-only signature.
    pub legacy_signatures: Option<bool>,
    pub active: bool,
    /// `active`, `inactive`, `failed`, `paused`, ...
    pub status: Option<String>,
    pub paused_reason: Option<String>,
    pub paused_at: Option<String>,
    pub last_triggered_at: Option<String>,
    pub last_success_at: Option<String>,
    pub last_failure_at: Option<String>,
    pub consecutive_failures: Option<u32>,
    pub last_error: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

/// Parameters of [`Webhooks::create`].
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CreateWebhookParams {
    pub url: String,
    /// Key that signs each delivery. When omitted, the SDK generates a random
    /// 256-bit secret (64 hex characters) and returns it in the result's
    /// `secret`: a webhook without one is delivered unsigned and cannot be
    /// verified.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secret: Option<String>,
    /// Names from [`WEBHOOK_EVENTS`](crate::events::WEBHOOK_EVENTS). Without
    /// `events` the server subscribes `message`, `connected` and `disconnected`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub events: Option<Vec<String>>,
    /// Extra headers sent on each delivery.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headers: Option<HashMap<String, String>>,
    /// Retries after the first failure, 0 to 10 (default 3).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_count: Option<u8>,
    /// Free name, up to 100 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// `false` sends only `x-wi-signature-v2`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legacy_signatures: Option<bool>,
}

/// Parameters of [`Webhooks::update`]; unset fields stay as they are.
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UpdateWebhookParams {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secret: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub events: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headers: Option<HashMap<String, String>>,
    /// `false` pauses deliveries without deleting; `true` reactivates a paused webhook.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_count: Option<u8>,
    /// `Some(None)` clears the label.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legacy_signatures: Option<bool>,
}

/// Parameters of [`Webhooks::list`].
#[derive(Debug, Clone, Default)]
pub struct ListWebhooksParams {
    /// Only the webhooks created by this key.
    pub mine: bool,
    /// Items per page (1 to 500, default 200).
    pub limit: Option<u32>,
    /// `next_cursor` of the previous page.
    pub cursor: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ListWebhooksResult {
    pub webhooks: Vec<Webhook>,
    /// Cursor of the next page (`X-Next-Cursor`); `None` on the last page.
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct DeleteWebhookResult {
    pub deleted: bool,
    pub id: String,
}

/// One delivery attempt record.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WebhookDelivery {
    /// Same value as the `x-wi-delivery-id` header of the delivery.
    pub id: String,
    pub event: String,
    /// `delivered` or `failed`.
    pub status: String,
    pub status_code: Option<u16>,
    pub attempts: u32,
    pub error: Option<String>,
    pub created_at: String,
}

/// A point in time for [`ListDeliveriesParams::since`].
#[derive(Debug, Clone)]
pub enum Since {
    Time(SystemTime),
    /// An RFC 3339 / ISO 8601 string, sent as is.
    Rfc3339(String),
}

impl From<SystemTime> for Since {
    fn from(t: SystemTime) -> Self {
        Self::Time(t)
    }
}

impl From<String> for Since {
    fn from(s: String) -> Self {
        Self::Rfc3339(s)
    }
}

impl From<&str> for Since {
    fn from(s: &str) -> Self {
        Self::Rfc3339(s.to_owned())
    }
}

/// Parameters of [`Webhooks::deliveries`].
#[derive(Debug, Clone, Default)]
pub struct ListDeliveriesParams {
    /// Only deliveries created from this instant.
    pub since: Option<Since>,
    /// Only deliveries of this event.
    pub event: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ReplayDeliveryResult {
    pub id: String,
    pub replayed: bool,
    pub status_code: Option<u16>,
    pub error: Option<String>,
}

/// 256 random bits as 64 hex characters, from the operating system's CSPRNG.
/// [`Webhooks::create`] uses it when no `secret` is given.
pub fn generate_secret() -> Result<String, WiError> {
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes).map_err(|e| WiError::Random(e.to_string()))?;
    Ok(hex::encode(bytes))
}

/// Webhook registrations of one session. Obtain via
/// [`Session::webhooks`](crate::Session::webhooks).
#[derive(Clone)]
pub struct Webhooks {
    session: String,
    t: Arc<Transport>,
}

impl Webhooks {
    pub(crate) fn new(session: String, t: Arc<Transport>) -> Self {
        Self { session, t }
    }

    /// One page of the session's webhooks, newest first, without `secret`.
    pub async fn list(&self, params: ListWebhooksParams) -> Result<ListWebhooksResult, WiError> {
        let req = Request::get("/webhooks")
            .query("sessionId", &self.session)
            .query_opt("mine", params.mine.then_some("true"))
            .query_opt("limit", params.limit)
            .query_opt("cursor", params.cursor);
        let reply = self.t.send(req).await?;
        let next_cursor = reply
            .headers
            .get("x-next-cursor")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        Ok(ListWebhooksResult {
            webhooks: reply.json()?,
            next_cursor,
        })
    }

    /// Register a webhook. Without `secret` the SDK generates one, so every
    /// delivery is signed. `secret` is only returned here: store it.
    pub async fn create(&self, mut params: CreateWebhookParams) -> Result<Webhook, WiError> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Body<'a> {
            session_id: &'a str,
            #[serde(flatten)]
            params: &'a CreateWebhookParams,
        }
        if params.secret.is_none() {
            params.secret = Some(generate_secret()?);
        }
        let req = Request::post("/webhooks").json(&Body {
            session_id: &self.session,
            params: &params,
        })?;
        self.t.json(req).await
    }

    pub async fn update(
        &self,
        webhook_id: &str,
        params: UpdateWebhookParams,
    ) -> Result<Webhook, WiError> {
        let req = Request::new(Method::PATCH, format!("/webhooks/{}", segment(webhook_id)))
            .json(&params)?;
        self.t.json(req).await
    }

    pub async fn delete(&self, webhook_id: &str) -> Result<DeleteWebhookResult, WiError> {
        let req = Request::new(Method::DELETE, format!("/webhooks/{}", segment(webhook_id)));
        self.t.json(req).await
    }

    /// Recent deliveries of a webhook (the latest 50 that match the filters).
    /// After downtime, filter by `since` and replay what is missing.
    pub async fn deliveries(
        &self,
        webhook_id: &str,
        params: ListDeliveriesParams,
    ) -> Result<Vec<WebhookDelivery>, WiError> {
        let since = params.since.map(|s| match s {
            Since::Time(t) => format_rfc3339(t),
            Since::Rfc3339(s) => s,
        });
        let req = Request::get(format!("/webhooks/{}/deliveries", segment(webhook_id)))
            .query_opt("since", since)
            .query_opt("event", params.event);
        self.t.json(req).await
    }

    /// Send the original payload of a delivery again, with the same delivery ID.
    pub async fn replay(
        &self,
        webhook_id: &str,
        delivery_id: &str,
    ) -> Result<ReplayDeliveryResult, WiError> {
        let req = Request::post(format!(
            "/webhooks/{}/deliveries/{}/replay",
            segment(webhook_id),
            segment(delivery_id)
        ));
        self.t.json(req).await
    }
}

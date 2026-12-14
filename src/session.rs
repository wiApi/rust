use crate::{
    error::WiError,
    groups::Groups,
    http::{segment, Request, Transport},
    types::*,
    webhooks_api::Webhooks,
};
use std::{sync::Arc, time::Duration};

/// Extra time on top of `wait` before a long poll is aborted.
const LONG_POLL_MARGIN: Duration = Duration::from_secs(10);

/// A client scoped to a single WhatsApp session.
///
/// Obtain via [`crate::Wi::session`]. The sends live in [`crate::messages`]
/// (same `impl`), the group routes in [`Session::groups`] and the webhook
/// registrations in [`Session::webhooks`].
#[derive(Clone)]
pub struct Session {
    pub(crate) id: String,
    pub(crate) t: Arc<Transport>,
}

impl Session {
    /// The session ID or name this client was created with.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Group routes of this session.
    pub fn groups(&self) -> Groups {
        Groups::new(self.id.clone(), self.t.clone())
    }

    /// Webhook registrations of this session.
    pub fn webhooks(&self) -> Webhooks {
        Webhooks::new(self.id.clone(), self.t.clone())
    }

    /// `/sessions/{id}{path}`, the id percent-encoded as one segment.
    pub(crate) fn path(&self, path: &str) -> String {
        format!("/sessions/{}{}", segment(&self.id), path)
    }

    pub(crate) fn get(&self, path: &str) -> Request {
        Request::get(self.path(path))
    }

    pub(crate) fn post(&self, path: &str) -> Request {
        Request::post(self.path(path))
    }

    // ─── Session lifecycle ────────────────────────────────────────────────────

    /// Current session status.
    pub async fn status(&self) -> Result<SessionStatus, WiError> {
        self.status_with(StatusOptions::default()).await
    }

    /// Status as a long poll: with `wait` (1 to 50 s) it answers as soon as
    /// `status_version` passes `since` or the status changes, or at the end of
    /// the wait with `changed: false`. The request timeout is raised to
    /// `wait + 10 s` when the client timeout is shorter.
    ///
    /// ```rust,no_run
    /// # async fn f(session: wi_api::Session) -> Result<(), wi_api::WiError> {
    /// use wi_api::types::StatusOptions;
    /// let first = session.status().await?;
    /// let next = session
    ///     .status_with(StatusOptions { wait: Some(30), since: Some(first.status_version) })
    ///     .await?;
    /// # Ok(()) }
    /// ```
    pub async fn status_with(&self, options: StatusOptions) -> Result<SessionStatus, WiError> {
        let mut req = self
            .get("/status")
            .query_opt("wait", options.wait)
            .query_opt("since", options.since);
        if let Some(wait) = options.wait {
            let long = Duration::from_secs(u64::from(wait)) + LONG_POLL_MARGIN;
            req = req.timeout(long.max(self.t.timeout));
        }
        self.t.json(req).await
    }

    /// Current QR code (`qr` string and `qr_image` PNG data URI) and the connection state behind it.
    pub async fn qr(&self) -> Result<QRCode, WiError> {
        self.t.json(self.get("/qr")).await
    }

    /// Start the connection flow. Waits for the first QR when the number is not paired yet.
    pub async fn connect(&self) -> Result<ConnectResult, WiError> {
        self.t.json(self.post("/connect")).await
    }

    /// Disconnect from WhatsApp (keeps the session keys).
    pub async fn disconnect(&self) -> Result<SuccessResult, WiError> {
        self.t.json(self.post("/disconnect")).await
    }

    /// Logout and delete the session keys.
    pub async fn logout(&self) -> Result<SuccessResult, WiError> {
        self.t.json(self.post("/logout")).await
    }

    /// Durable pause: survives restarts and turns off automatic reconnection.
    pub async fn pause(&self) -> Result<PauseResult, WiError> {
        self.t.json(self.post("/pause")).await
    }

    /// Clear the pause and reconnect. `qr` only comes when the number needs pairing.
    pub async fn resume(&self) -> Result<ResumeResult, WiError> {
        self.t.json(self.post("/resume")).await
    }

    /// Pair with a phone number instead of scanning the QR: returns the
    /// 8-character code to type on the phone.
    pub async fn pair_phone(&self, phone: &str) -> Result<PairPhoneResult, WiError> {
        let req = self
            .post("/pairphone")
            .json(&serde_json::json!({ "phone": phone }))?;
        self.t.json(req).await
    }

    // ─── Chat ─────────────────────────────────────────────────────────────────

    pub async fn mark_read(&self, p: MarkReadParams) -> Result<(), WiError> {
        self.t.send(self.post("/chat/markread").json(&p)?).await?;
        Ok(())
    }

    pub async fn presence(&self, p: PresenceParams) -> Result<(), WiError> {
        self.t.send(self.post("/chat/presence").json(&p)?).await?;
        Ok(())
    }

    // ─── Contacts ─────────────────────────────────────────────────────────────

    /// Whether a number has a WhatsApp account, and under which JID.
    /// Brazilian numbers are checked with and without the 9th digit, like sends.
    pub async fn check_number(&self, phone: &str) -> Result<CheckNumberResult, WiError> {
        let req = Request::post("/user/check")
            .instance(&self.id)
            .json(&serde_json::json!({ "phone": phone }))?;
        self.t.json(req).await
    }
}

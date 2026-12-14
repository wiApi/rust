use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use serde_json::{Map, Value};

use crate::error::WiError;

// ─── Per-call options ─────────────────────────────────────────────────────────

/// Per-call options of the send methods (`send_text_with`, ...).
#[derive(Debug, Clone, Default)]
pub struct SendOptions {
    /// `Idempotency-Key` header (up to 255 characters). Repeating a send with
    /// the same key and body within 24 hours returns the first response
    /// without sending again (`MessageResponse::replayed`), so a send that
    /// timed out can be retried safely. The same key with another body fails
    /// with `422 idempotency_conflict`.
    pub idempotency_key: Option<String>,
}

impl SendOptions {
    pub fn idempotency_key(key: impl Into<String>) -> Self {
        Self {
            idempotency_key: Some(key.into()),
        }
    }
}

// ─── Session ──────────────────────────────────────────────────────────────────

open_enum! {
    /// Connection state of a session. A value a newer server adds decodes as
    /// `Unknown`.
    SessionConnectionStatus {
        Created => "created",
        Connecting => "connecting",
        Connected => "connected",
        Disconnected => "disconnected",
        LoggedOut => "logged_out",
        Paused => "paused",
    }
}

/// Which WhatsApp app the number uses, as reported by the phone at pairing.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SessionAccount {
    /// `business`, `personal` or `unknown` (not reported yet). Decide by this field.
    #[serde(rename = "type")]
    pub account_type: String,
    /// Raw platform name (`smba`, `smbi`, `android`, `iphone`...). `None` until reported.
    pub platform: Option<String>,
}

/// How the last pairing attempt (QR or code) ended.
#[derive(Debug, Clone, Deserialize)]
pub struct LastPairing {
    pub method: PairingMethod,
    /// `success` or `failed`.
    pub result: String,
    /// Only with `result: "failed"`.
    pub reason: Option<PairingFailureReason>,
    /// ISO 8601.
    pub at: String,
}

/// Last time the session went offline.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionLastDisconnect {
    pub reason: DisconnectReason,
    pub at: String,
    /// Failure code of the drop, the same `code` as the `disconnected` webhook.
    pub code: Option<i64>,
    /// The same `detail` as the webhook; `"local"` marks a logout you asked for.
    pub detail: Option<String>,
    /// Only on `temporary_ban`: seconds until the engine reconnects by itself.
    pub retry_after_seconds: Option<i64>,
}

/// Response of `GET /sessions/{id}/status`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SessionStatus {
    pub connected: bool,
    pub phone: Option<String>,
    pub push_name: Option<String>,
    pub status: SessionConnectionStatus,
    pub paused: bool,
    /// `true` when a send now has a chance to go out: connected, not paused,
    /// not `logged_out` and no restriction on the account.
    pub can_send: bool,
    /// Why `can_send` is false when the organization or the session blocks
    /// sends: `payment_required` or `sending_frozen`.
    pub can_send_reason: Option<String>,
    /// Grows by 1 on every status change. Pass it as `since` to wait for the next change.
    pub status_version: u64,
    /// `true` when `status_version` passed `since`, or `status` changed while waiting.
    pub changed: bool,
    pub account: Option<SessionAccount>,
    pub last_pairing: Option<LastPairing>,
    pub last_disconnect: Option<SessionLastDisconnect>,
}

/// Options of [`Session::status_with`](crate::Session::status_with): a long poll.
#[derive(Debug, Clone, Copy, Default)]
pub struct StatusOptions {
    /// Seconds (1 to 50) to wait for a change before answering. The request
    /// timeout is raised to cover the wait.
    pub wait: Option<u32>,
    /// Last `status_version` you know. Answers right away when the session has a newer one.
    pub since: Option<u64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct QRCode {
    /// Pairing string; empty before `connect` and after pairing.
    pub qr: Option<String>,
    /// PNG as a data URI.
    pub qr_image: Option<String>,
    /// Connection state at the moment of the QR.
    pub status: Option<SessionConnectionStatus>,
    /// `true` with an empty `qr`: the number is already paired.
    pub connected: Option<bool>,
    pub phone: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PairPhoneResult {
    pub success: Option<bool>,
    /// 8-character code to type on the phone.
    pub pair_code: Option<String>,
    /// Same value as `pair_code`.
    pub code: Option<String>,
}

/// Result of `connect`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ConnectResult {
    pub success: bool,
    /// Only when a QR was generated (the number is not paired yet).
    pub qr: Option<String>,
}

/// Result of `pause`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct PauseResult {
    pub success: bool,
    pub paused: bool,
}

/// Result of `resume`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ResumeResult {
    pub success: bool,
    pub paused: bool,
    /// Only when the number needs pairing.
    pub qr: Option<String>,
}

/// `{ "success": true }`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SuccessResult {
    pub success: bool,
}

/// Response of `POST /user/check`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CheckNumberResult {
    #[serde(rename = "isOnWhatsApp")]
    pub is_on_whatsapp: bool,
    /// Phone JID under which the account is registered.
    pub jid: Option<String>,
    pub phone: Option<String>,
}

// ─── Messages ─────────────────────────────────────────────────────────────────

/// Answer of every send. `id` and `message_id` carry the same value.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(from = "MessageResponseWire")]
pub struct MessageResponse {
    pub message_id: String,
    pub id: String,
    pub success: Option<bool>,
    /// `true` when this is the stored answer of an earlier send with the same
    /// idempotency key: nothing was sent again.
    pub replayed: Option<bool>,
}

#[derive(Deserialize)]
struct MessageResponseWire {
    #[serde(rename = "messageId")]
    message_id: Option<String>,
    messageid: Option<String>,
    id: Option<String>,
    success: Option<bool>,
    replayed: Option<bool>,
}

impl From<MessageResponseWire> for MessageResponse {
    fn from(w: MessageResponseWire) -> Self {
        let message_id = w.message_id.or(w.messageid).or_else(|| w.id.clone());
        let message_id = message_id.unwrap_or_default();
        Self {
            id: w.id.unwrap_or_else(|| message_id.clone()),
            message_id,
            success: w.success,
            replayed: w.replayed,
        }
    }
}

/// Moves the deprecated `quoted` into `reply_to` (the field of the API contract).
pub(crate) trait FoldQuoted {
    fn fold_quoted(&mut self) {}
}

// Media sends take exactly one source: `url` (public URL or base64 data URI)
// or `media_id` (a file uploaded with `wi.media().upload`). `url` is a plain
// `String` that stays off the wire while empty, so a send by `media_id` is
// `url: String::new()` (the default) plus `media_id: Some(..)`.

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SendTextParams {
    /// Phone number or JID (`@s.whatsapp.net`, `@g.us`, `@lid`, `@newsletter`).
    pub to: String,
    pub text: String,
    /// Message ID to quote.
    #[deprecated(note = "use `reply_to`; the SDK sends this value as `replyTo`")]
    #[serde(skip)]
    pub quoted: Option<String>,
    /// ID of the message being replied to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
    /// JIDs to mention. When omitted, each `@<phone>` written in the text
    /// becomes a mention in groups.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mentions: Option<Vec<String>>,
    /// `true` mentions the whole group (@all). Groups only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mention_all: Option<bool>,
    /// `false` disables the preview card of the first link.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link_preview: Option<bool>,
}

#[allow(deprecated)]
impl FoldQuoted for SendTextParams {
    fn fold_quoted(&mut self) {
        if self.reply_to.is_none() {
            self.reply_to = self.quoted.take();
        }
    }
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SendImageParams {
    pub to: String,
    /// Public URL or base64 data URI. Leave empty to send by `media_id`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    /// ID of a file uploaded with `wi.media().upload`, instead of `url`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
    /// Message ID to quote.
    #[deprecated(note = "use `reply_to`; the SDK sends this value as `replyTo`")]
    #[serde(skip)]
    pub quoted: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mentions: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mention_all: Option<bool>,
}

#[allow(deprecated)]
impl FoldQuoted for SendImageParams {
    fn fold_quoted(&mut self) {
        if self.reply_to.is_none() {
            self.reply_to = self.quoted.take();
        }
    }
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SendAudioParams {
    pub to: String,
    /// Public URL or base64 data URI. Leave empty to send by `media_id`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_id: Option<String>,
    /// Send as voice note. Default: false.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ptt: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SendVideoParams {
    pub to: String,
    /// Public URL or base64 data URI. Leave empty to send by `media_id`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
    /// Message ID to quote.
    #[deprecated(note = "use `reply_to`; the SDK sends this value as `replyTo`")]
    #[serde(skip)]
    pub quoted: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mentions: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mention_all: Option<bool>,
}

#[allow(deprecated)]
impl FoldQuoted for SendVideoParams {
    fn fold_quoted(&mut self) {
        if self.reply_to.is_none() {
            self.reply_to = self.quoted.take();
        }
    }
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SendDocumentParams {
    pub to: String,
    /// Public URL or base64 data URI. Leave empty to send by `media_id`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_id: Option<String>,
    /// File name shown to the recipient; the right extension is added when missing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
    /// Only used when the type cannot be detected from the content.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mimetype: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mentions: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mention_all: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SendLocationParams {
    pub to: String,
    pub latitude: f64,
    pub longitude: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SendContactParams {
    pub to: String,
    pub contact_name: String,
    pub contact_number: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SendStickerParams {
    pub to: String,
    /// Public URL or base64 data URI. Leave empty to send by `media_id`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_id: Option<String>,
    /// Up to 3 emojis, used by the recipient's sticker search.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emojis: Option<Vec<String>>,
    /// Accessibility text read by screen readers (up to 125 characters).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accessibility_label: Option<String>,
    /// Pack name shown when the sticker is opened.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pack_name: Option<String>,
    /// Publisher shown when the sticker is opened.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publisher: Option<String>,
    /// URL or base64 of a sound the sticker plays on the recipient's side (max 30 s).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
}

/// `poll` (default) or `quiz`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PollType {
    Poll,
    Quiz,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SendPollParams {
    pub to: String,
    pub question: String,
    /// At least 2 options.
    pub options: Vec<String>,
    /// `true` allows choosing all options (becomes `max_answers`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub multiple_answers: Option<bool>,
    /// Max answers per person (default 1).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_answers: Option<u32>,
    /// When the poll closes (unix seconds, in the future).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_time: Option<i64>,
    /// `true` hides who voted for each option.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hide_participant_name: Option<bool>,
    /// `true` lets members add options.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_add_option: Option<bool>,
    /// A quiz takes a single answer and requires `correct_answer`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poll_type: Option<PollType>,
    /// Index (from 0) of the right option. Only with [`PollType::Quiz`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub correct_answer: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SendLinkParams {
    pub to: String,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Voice settings of a text-to-speech send.
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct VoiceSettings {
    /// `elevenlabs`, `openai`, ...
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice_id: Option<String>,
}

/// Text to speech: sent as a voice note. Needs a voice key on the account.
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SendVoiceParams {
    pub to: String,
    /// Text to speak, up to 4000 characters.
    pub text: String,
    /// Without it, the session's voice (or the account default).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice: Option<VoiceSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SendReactionParams {
    pub to: String,
    pub message_id: String,
    /// Emoji character, or empty string to remove the reaction.
    pub emoji: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct EditMessageParams {
    /// Chat of the message (number or JID).
    pub to: String,
    /// ID of the message to edit; only messages this session sent.
    pub id: String,
    pub text: String,
    /// JIDs to mention; when omitted, each `@<phone>` in the text becomes a mention.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mentions: Option<Vec<String>>,
    /// `false` disables the preview card of the first link.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link_preview: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DeleteMessageParams {
    /// Chat of the message (number or JID).
    pub to: String,
    /// ID of the message to delete for everyone.
    pub id: String,
    /// `false` to delete someone else's message as a group admin. Default `true`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_me: Option<bool>,
    /// Author of the message, when deleting someone else's message in a group.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub participant: Option<String>,
}

// ─── Chat params ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct MarkReadParams {
    pub chat_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_message_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PresenceParams {
    pub chat_id: String,
    /// One of "composing", "recording", "paused"
    pub presence: String,
}

// ─── Webhooks ─────────────────────────────────────────────────────────────────

/// The session that produced an event.
#[derive(Debug, Clone, Deserialize)]
pub struct EventSession {
    pub id: String,
    pub name: String,
    pub phone: Option<String>,
}

/// Envelope of a webhook delivery. `data` stays raw: decode it with
/// [`Event::data_as`] or get every documented payload typed with [`Event::typed`].
#[derive(Debug, Clone, Deserialize)]
pub struct Event {
    /// Event name; see [`WEBHOOK_EVENTS`](crate::events::WEBHOOK_EVENTS).
    /// Names a newer server adds still decode.
    pub event: String,
    pub session_id: String,
    pub session: Option<EventSession>,
    /// The session's `metadata` (labels set on `POST /sessions` or `PATCH /sessions/{id}`) when
    /// the event was sent, so you can route on it without a lookup. Empty when the session has
    /// none, and also empty on a server older than this field.
    #[serde(default)]
    pub session_metadata: std::collections::HashMap<String, String>,
    pub data: Box<RawValue>,
    pub timestamp: String,
}

impl Event {
    /// Decode `data` as `T`, e.g. `event.data_as::<PollVote>()`.
    pub fn data_as<T: serde::de::DeserializeOwned>(&self) -> Result<T, WiError> {
        Ok(serde_json::from_str(self.data.get())?)
    }

    /// Decode `data` by event name. Events without a typed payload (and names
    /// this SDK version does not know) come back as [`EventData::Other`].
    pub fn typed(&self) -> Result<EventData, WiError> {
        Ok(match self.event.as_str() {
            "message" => EventData::Message(self.data_as()?),
            "message.sent" => EventData::MessageSent(self.data_as()?),
            "receipt" => EventData::Receipt(self.data_as()?),
            "connecting" => EventData::Connecting(self.data_as()?),
            "connected" => EventData::Connected(self.data_as()?),
            "disconnected" => EventData::Disconnected(self.data_as()?),
            "qr" => EventData::Qr(self.data_as()?),
            "pairing.failed" => EventData::PairingFailed(self.data_as()?),
            "pairing.succeeded" => EventData::PairingSucceeded(self.data_as()?),
            "poll.vote" => EventData::PollVote(self.data_as()?),
            "account.security" => EventData::AccountSecurity(self.data_as()?),
            "account.restricted" => EventData::AccountRestricted(self.data_as()?),
            _ => EventData::Other(self.data.clone()),
        })
    }
}

/// The payload of an [`Event`], decoded by name. `match` on it to route.
#[derive(Debug, Clone)]
pub enum EventData {
    Message(IncomingMessage),
    MessageSent(IncomingMessage),
    Receipt(Receipt),
    Connecting(Connecting),
    Connected(Connected),
    Disconnected(Disconnected),
    Qr(QrEvent),
    PairingFailed(PairingFailed),
    PairingSucceeded(PairingSucceeded),
    PollVote(PollVote),
    AccountSecurity(AccountSecurity),
    AccountRestricted(AccountRestricted),
    /// Any other event: the raw `data`.
    Other(Box<RawValue>),
}

/// Where the session is after a connection event (`connecting`, `qr`,
/// `connected`, `disconnected`), read after the change was stored. On a late
/// event, `status` shows the current state: compare `status_version`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebhookSessionState {
    pub status: SessionConnectionStatus,
    /// State before this event; equal to `status` when the event changed nothing.
    pub previous_status: SessionConnectionStatus,
    pub status_at: Option<String>,
    pub status_version: u64,
    pub account: SessionAccount,
}

/// Data payload of the `connecting` event.
#[derive(Debug, Clone, Deserialize)]
pub struct Connecting {
    /// Instant of the transition (engine clock, ISO 8601).
    pub at: Option<String>,
    pub session: Option<WebhookSessionState>,
}

/// Data payload of the `connected` event.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connected {
    pub phone: Option<String>,
    pub push_name: Option<String>,
    /// Raw platform name (`smba`, `android`, `iphone`...).
    pub platform: Option<String>,
    /// `business` or `personal`.
    pub account_type: Option<String>,
    pub at: Option<String>,
    pub session: Option<WebhookSessionState>,
    /// `true` when the connected number differs from the one the session had.
    pub phone_changed: Option<bool>,
    pub previous_phone: Option<String>,
}

/// Data payload of the `qr` event: a new QR code to scan (a fresh one about every 20 s).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QrEvent {
    /// Text of the QR code (the field is `code`, not `qr`).
    pub code: String,
    /// The same QR as a PNG data URI.
    pub qr_image: Option<String>,
    pub at: Option<String>,
    pub session: Option<WebhookSessionState>,
}

/// Data payload of the `poll.vote` event.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PollVote {
    pub chat: String,
    pub sender: String,
    /// ID of the poll message.
    pub poll_id: String,
    /// ID of the vote message.
    pub message_id: String,
    pub from_me: bool,
    pub timestamp: i64,
    /// Hex SHA-256 of each chosen option. Always present.
    #[serde(default)]
    pub selected_option_hashes: Vec<String>,
    /// Names of the chosen options, when the options of the poll are known.
    pub votes: Option<Vec<String>>,
    /// Only when the vote could not be decrypted.
    pub error: Option<String>,
}

/// Data payload of the `account.security` event: what changed on the
/// session's own WhatsApp account. Ignore `kind` values you do not know.
#[derive(Debug, Clone, Deserialize)]
pub struct AccountSecurity {
    /// `profile_picture_changed`, `profile_picture_removed`, `profile_name_changed`,
    /// `business_name_changed`, `about_changed`, `device_removed`, `session_replaced`,
    /// `device_linked`, `device_unlinked`; open.
    pub kind: String,
    /// Who made the change: `wi`, `other_device` or `whatsapp`; open.
    pub origin: String,
    /// ISO 8601 UTC.
    pub at: String,
    /// Depends on `kind`, e.g. `device`, `hosted`, `via` on `device_linked`.
    pub detail: Option<Map<String, Value>>,
}

/// Data payload of the `account.restricted` event. The server sends these
/// fields in snake_case.
#[derive(Debug, Clone, Deserialize)]
pub struct AccountRestricted {
    pub enforcement_type: Option<String>,
    /// `true` while the restriction holds; `false` when it is lifted.
    pub is_active: bool,
    /// Unix seconds of the end of the restriction; `0` when WhatsApp does not say.
    pub ends_at: Option<i64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The button a user tapped (`button_response`); `id` is the one you set when sending.
#[derive(Debug, Clone, Deserialize)]
pub struct ButtonReply {
    pub id: String,
    pub text: String,
}

/// The row a user chose (`list_response`).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListReply {
    pub row_id: String,
    pub title: String,
}

/// The message a reply quotes.
#[derive(Debug, Clone, Deserialize)]
pub struct QuotedMessage {
    pub id: String,
    /// Author of the original message.
    pub participant: Option<String>,
}

/// Data payload of the `message` and `message.sent` events. `msg_type` is open
/// (`text`, `image`, `audio`, `video`, `document`, `sticker`, `location`,
/// `contact`, `poll`, `poll_result`, `button_response`, `list_response`,
/// `group_invite`, `event`, `interactive`, `undecryptable`, `revoked`,
/// `unknown`, ...); fields this struct does not name are in `extra`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IncomingMessage {
    pub id: String,
    pub chat: String,
    /// Same as `chat`, for integrations written for other APIs.
    pub chat_id: Option<String>,
    /// Same as `chat`, for integrations written for other APIs.
    pub remote_jid: Option<String>,
    /// Who sent the message. Empty on some `message.sent` echoes.
    #[serde(default)]
    pub sender: String,
    /// Never sent by the server.
    #[deprecated(note = "never sent by the server; use `sender`")]
    pub from: Option<String>,
    /// Sender's profile name.
    pub push_name: Option<String>,
    #[serde(default)]
    pub from_me: bool,
    /// Only on `from_me`: device that sent it (`0` is the phone). Absent when sent through the API.
    pub sender_device: Option<i64>,
    pub is_group: Option<bool>,
    #[serde(rename = "type", default)]
    pub msg_type: String,
    pub text: Option<String>,
    pub caption: Option<String>,
    pub media_url: Option<String>,
    pub mimetype: Option<String>,
    pub filename: Option<String>,
    /// Audio: `true` for a voice note (push to talk).
    pub ptt: Option<bool>,
    /// Voice notes, when the session transcribes them.
    pub transcript: Option<String>,
    pub transcript_language: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    /// Unix seconds.
    #[serde(default)]
    pub timestamp: i64,
    /// ID of the quoted message, when this is a reply.
    pub reply_to: Option<String>,
    /// Author of the quoted message.
    pub reply_to_participant: Option<String>,
    pub mentions: Option<Vec<String>>,
    pub button: Option<ButtonReply>,
    pub list: Option<ListReply>,
    pub quoted: Option<QuotedMessage>,
    /// Fields the server sent that this struct does not name.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Why a session went offline. The set is closed, but a newer server may add a
/// value: it decodes as [`DisconnectReason::Unknown`] instead of failing, so
/// decide by [`Disconnected::will_reconnect`] when [`is_known`](Self::is_known)
/// is false.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DisconnectReason {
    /// Network or WhatsApp drop the engine retries by itself.
    Transient,
    /// A disconnect you asked for.
    Manual,
    /// A durable pause you asked for; resume it explicitly.
    Paused,
    /// The link was removed; pair again.
    LoggedOut,
    /// Another client took over the session.
    Replaced,
    /// Temporary ban; the engine reconnects after `retry_after_seconds`.
    TemporaryBan,
    /// WhatsApp refused the engine's client version.
    ClientOutdated,
    /// A connect error WhatsApp reported (see `code`).
    ConnectFailure,
    /// A value this SDK version does not know.
    Unknown(String),
}

impl DisconnectReason {
    /// Every reason the server publishes today.
    pub const KNOWN: [DisconnectReason; 8] = [
        DisconnectReason::Transient,
        DisconnectReason::Manual,
        DisconnectReason::Paused,
        DisconnectReason::LoggedOut,
        DisconnectReason::Replaced,
        DisconnectReason::TemporaryBan,
        DisconnectReason::ClientOutdated,
        DisconnectReason::ConnectFailure,
    ];

    /// The wire value.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Transient => "transient",
            Self::Manual => "manual",
            Self::Paused => "paused",
            Self::LoggedOut => "logged_out",
            Self::Replaced => "replaced",
            Self::TemporaryBan => "temporary_ban",
            Self::ClientOutdated => "client_outdated",
            Self::ConnectFailure => "connect_failure",
            Self::Unknown(other) => other,
        }
    }

    /// False for a reason a newer server added.
    pub fn is_known(&self) -> bool {
        !matches!(self, Self::Unknown(_))
    }
}

impl<'de> Deserialize<'de> for DisconnectReason {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(d)?;
        Ok(match raw.as_str() {
            "transient" => Self::Transient,
            "manual" => Self::Manual,
            "paused" => Self::Paused,
            "logged_out" => Self::LoggedOut,
            "replaced" => Self::Replaced,
            "temporary_ban" => Self::TemporaryBan,
            "client_outdated" => Self::ClientOutdated,
            "connect_failure" => Self::ConnectFailure,
            _ => Self::Unknown(raw),
        })
    }
}

/// Data payload of the `disconnected` event. `will_reconnect` is always
/// present: `true` means the engine reconnects by itself, `false` means the
/// session stays offline until you act (see `resume`).
/// Decode with `serde_json::from_str::<Disconnected>(event.data.get())`.
#[derive(Debug, Clone, Deserialize)]
pub struct Disconnected {
    pub reason: DisconnectReason,
    #[serde(rename = "willReconnect")]
    pub will_reconnect: bool,
    /// Call that brings the session back (`connect` or `resume`). Only with
    /// `will_reconnect: false`.
    pub resume: Option<String>,
    /// Code WhatsApp reported (`logged_out`, `temporary_ban`, `connect_failure`).
    pub code: Option<i64>,
    /// Diagnostic text; do not branch on it. `"local"` marks a logout you asked for.
    pub detail: Option<String>,
    /// `temporary_ban`: length of the ban, in seconds.
    #[serde(rename = "expireSeconds")]
    pub expire_seconds: Option<i64>,
    /// `temporary_ban`: seconds until the engine reconnects by itself.
    #[serde(rename = "retryAfterSeconds")]
    pub retry_after_seconds: Option<i64>,
    /// Instant of the transition (engine clock, ISO 8601).
    pub at: Option<String>,
    /// Where the session is after this event.
    pub session: Option<WebhookSessionState>,
}

/// How a pairing attempt links the device. A value a newer server adds decodes
/// as [`PairingMethod::Unknown`] instead of failing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PairingMethod {
    /// A scan of the QR code.
    Qr,
    /// A pairing code typed on the phone (`pair_phone`).
    Code,
    /// A value this SDK version does not know.
    Unknown(String),
}

impl PairingMethod {
    /// The wire value.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Qr => "qr",
            Self::Code => "code",
            Self::Unknown(other) => other,
        }
    }
}

impl<'de> Deserialize<'de> for PairingMethod {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(d)?;
        Ok(match raw.as_str() {
            "qr" => Self::Qr,
            "code" => Self::Code,
            _ => Self::Unknown(raw),
        })
    }
}

/// Why a pairing attempt ended without linking the number. The set is closed,
/// but a newer server may add a value: it decodes as
/// [`PairingFailureReason::Unknown`] instead of failing, so treat it like
/// [`PairingFailureReason::Error`] when [`is_known`](Self::is_known) is false.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PairingFailureReason {
    /// Nobody read the QR or typed the code in time (the QR channel lasts about 160 s).
    Timeout,
    /// WhatsApp refused the link.
    Rejected,
    /// `disconnect` or `pause` ended the attempt.
    Cancelled,
    /// WhatsApp refuses the connector's version.
    ClientOutdated,
    /// Any other failure.
    Error,
    /// A value this SDK version does not know.
    Unknown(String),
}

impl PairingFailureReason {
    /// Every reason the server publishes today.
    pub const KNOWN: [PairingFailureReason; 5] = [
        PairingFailureReason::Timeout,
        PairingFailureReason::Rejected,
        PairingFailureReason::Cancelled,
        PairingFailureReason::ClientOutdated,
        PairingFailureReason::Error,
    ];

    /// The wire value.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Timeout => "timeout",
            Self::Rejected => "rejected",
            Self::Cancelled => "cancelled",
            Self::ClientOutdated => "client_outdated",
            Self::Error => "error",
            Self::Unknown(other) => other,
        }
    }

    /// False for a reason a newer server added.
    pub fn is_known(&self) -> bool {
        !matches!(self, Self::Unknown(_))
    }
}

impl<'de> Deserialize<'de> for PairingFailureReason {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(d)?;
        Ok(match raw.as_str() {
            "timeout" => Self::Timeout,
            "rejected" => Self::Rejected,
            "cancelled" => Self::Cancelled,
            "client_outdated" => Self::ClientOutdated,
            "error" => Self::Error,
            _ => Self::Unknown(raw),
        })
    }
}

/// Data payload of the `pairing.failed` event: how a pairing attempt ended
/// without linking the number. `at` is the end of the attempt, ISO 8601.
/// Decode with `serde_json::from_str::<PairingFailed>(event.data.get())`.
#[derive(Debug, Clone, Deserialize)]
pub struct PairingFailed {
    pub method: PairingMethod,
    pub reason: PairingFailureReason,
    pub at: String,
}

/// Data payload of the `pairing.succeeded` event, sent just before `connected`.
/// Decode with `serde_json::from_str::<PairingSucceeded>(event.data.get())`.
#[derive(Debug, Clone, Deserialize)]
pub struct PairingSucceeded {
    pub method: PairingMethod,
    pub at: String,
}

/// Normalized delivery state of a [`Receipt`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReceiptStatus {
    Delivered,
    Read,
    Played,
}

/// Data payload of the `receipt` event. One receipt can acknowledge several
/// messages (`message_ids`); in groups there is one receipt per participant.
/// Decode with `serde_json::from_str::<Receipt>(event.data.get())`.
#[derive(Debug, Clone, Deserialize)]
pub struct Receipt {
    /// `None` for receipt types that say nothing about delivery
    /// (`retry`, `server-error`, `inactive`, `peer_msg`, `hist_sync`).
    pub status: Option<ReceiptStatus>,
    /// Raw WhatsApp type: `""` (delivered), `sender`, `read`, `read-self`,
    /// `played`, `played-self`, ... `type` carries the same value.
    #[serde(rename = "rawType")]
    pub raw_type: String,
    #[serde(rename = "type")]
    pub receipt_type: String,
    pub chat: String,
    /// Who produced the receipt: the contact, or a group participant.
    pub sender: String,
    #[serde(rename = "messageIds")]
    pub message_ids: Vec<String>,
    /// Unix seconds.
    pub timestamp: i64,
    /// The receipt came from another device of your own account.
    #[serde(rename = "isFromMe")]
    pub is_from_me: bool,
    /// The acknowledged messages were sent by you: only these update the
    /// status of sent messages.
    #[serde(rename = "messageFromMe")]
    pub message_from_me: bool,
    /// Author of the acknowledged messages when it is not you (group reads).
    #[serde(rename = "messageSender")]
    pub message_sender: Option<String>,
}

// ─── Interactive messages ─────────────────────────────────────────────────────
// Unofficial WhatsApp formats: WhatsApp may refuse them depending on the account
// and the recipient's app (`422 interactive_not_delivered`; retrying does not help).

#[derive(Debug, Clone, Serialize, Default)]
pub struct ReplyButton {
    /// Your ID for the button; comes back in the `button_response` message.
    pub id: String,
    /// Text shown on the button.
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SendButtonsParams {
    pub to: String,
    /// Main text.
    pub body: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub footer: Option<String>,
    /// Up to 3 quick-reply buttons.
    pub buttons: Vec<ReplyButton>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
}

/// A button of a CTA message.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum CtaButton {
    /// Opens a link.
    Url {
        text: String,
        /// Absolute `http` or `https` URL.
        url: String,
    },
    /// Copies a text (Pix code, coupon, ticket).
    Copy { text: String, code: String },
    /// Calls a number: 7 to 15 digits, `+` optional.
    Call { text: String, phone: String },
}

/// Media above the text of a CTA message: exactly one of image, video or document.
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum CtaHeader {
    Image {
        image: String,
    },
    Video {
        video: String,
    },
    Document {
        document: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        filename: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        mimetype: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SendCtaParams {
    pub to: String,
    pub body: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub footer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub header: Option<CtaHeader>,
    /// 1 to 3 buttons: open a link, copy a code or call a number.
    pub buttons: Vec<CtaButton>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ListRow {
    /// Your ID for the row; comes back in the `list_response` message.
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ListSection {
    pub title: String,
    pub rows: Vec<ListRow>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SendListParams {
    pub to: String,
    pub title: String,
    pub body: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub footer: Option<String>,
    /// Text of the button that opens the list.
    pub button_text: String,
    pub sections: Vec<ListSection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
}

# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.3.0] - 2026-12-13

`rust-version` is now `1.88`, the oldest toolchain that builds the dependency tree (measured with `cargo +1.88 check --locked`; 1.87 fails on `icu_collections` 2.3, pulled by `reqwest` through `url`). The `1.75` that 0.2.0 declared was already wrong: 0.2.0 did not build on 1.75 either. CI now checks 1.88.

Covers API 1.42. Every 0.2.0 method still exists. Check before upgrading:

- `verify_webhook` / `WebhookPayload::from_headers` now reject a delivery without `x-wi-signature-v2` (every current delivery has it). Only a receiver behind something that strips that header needs `VerifyOptions { allow_legacy_signature: true, .. }`, which gives up replay protection. `VerifyOptions` has a new field: build it with `..VerifyOptions::default()`. An empty secret never verifies.
- `WiError::Api` has two new fields (`retry_after_seconds`, `details`): patterns that list every field need `..`. `WiError` gained a `Random` variant and is now `#[non_exhaustive]`: an exhaustive `match` needs a `_` arm (once; later variants will not break it).
- Request bodies are camelCase on the wire (`contactName`, `contactNumber`, `messageId`, `chatId`, `lastMessageId`, `multipleAnswers`); the server accepted both. The send params gained fields, so a struct literal without `..Default::default()` stops compiling.
- `connect`, `disconnect` and `logout` return the `{ success }` result instead of `()` (`connect` also carries `qr`). `.await?;` call sites are unaffected.
- `PairPhoneResult::pair_code` is now filled (it read `pair_code` while the server sends `pairCode`, so it was always `None`); `QRCode` and `SessionStatus` gained fields and are `Default`.
- `IncomingMessage` follows what the server sends: `sender` is always present (empty on some `message.sent` echoes) and `from`, which the server never sends, is `Option` and deprecated; fields it does not name are kept in `extra`.
- Routes outside `/sessions/{id}` name the session in the `session_id` query parameter, not the `x-instance` header.
- `webhooks().create()` without `secret` generates one (64 hex characters from the OS CSPRNG), so that webhook's deliveries are signed. Store the returned `secret`.
- New dependency: `getrandom` 0.2 (already in the dependency tree through `ring`).

### Added
- Interactive sends: `send_buttons`, `send_cta` (`CtaButton::{Url, Copy, Call}`, `CtaHeader::{Image, Video, Document}`) and `send_list`
- `*_with(params, SendOptions)` twin on every send: the optional `Idempotency-Key` header; `MessageResponse::replayed`
- `send_link`, `send_voice` (text to speech), `edit_message`, `delete_message`, `check_number`, `pause` and `resume`
- Send params: `reply_to`, `mention_all`, `link_preview`, `media_id` in place of `url` (image, audio, video, document, sticker), sticker `emojis` / `accessibility_label` / `pack_name` / `publisher` / `audio`, poll `max_answers` / `end_time` / `hide_participant_name` / `allow_add_option` / `poll_type` / `correct_answer`, document `mimetype`
- `status_with(StatusOptions { wait, since })`: long poll, with the request timeout raised to `wait + 10 s`; `SessionStatus` gained `status`, `paused`, `can_send`, `can_send_reason`, `status_version`, `changed`, `push_name`, `account`, `last_pairing`, `last_disconnect`; `QRCode` gained `qr_image`, `status`, `connected`, `phone`
- `session.groups()`: `list` (`query`, `fields`, `participants`, `limit`, `offset`, `total` from `X-Total-Count`), `create`, `info`, `participants_detailed`, `update_participants` and `add_` / `remove_` / `promote_` / `demote_participants`, `invite_link`, `revoke_invite_link`, `invite_info`, `join`, `leave`, `set_name`, `set_topic`, `set_photo`, `remove_photo`, `set_announce`, `set_locked`, `set_ephemeral`, `send_invite`, `join_requests`, `update_join_requests`, `set_join_approval`, `set_member_add_mode`
- `session.webhooks()`: `list` (with `next_cursor`), `create`, `update`, `delete`, `deliveries` (`since`, `event`) and `replay`; `webhooks_api::generate_secret`
- `wi.media()`: `create_upload`, `complete` and `upload` (reserve, `PUT` the bytes with exactly the returned headers and no API key, confirm)
- `WiError`: `retry_after_seconds` (body `retryAfterSeconds` or `Retry-After` header, seconds or HTTP date), `details`, `status()` / `code()` / `retry_after_seconds()` / `is_rate_limited()` helpers and the `error::codes` constants of every documented code
- `events::WEBHOOK_EVENTS` (the 64 delivered event names) and `Event::typed()` → `types::EventData` (`Message`, `MessageSent`, `Receipt`, `Connecting`, `Connected`, `Disconnected`, `Qr`, `PairingFailed`, `PairingSucceeded`, `PollVote`, `AccountSecurity`, `AccountRestricted`, `Other`); payload types `Connecting`, `Connected`, `QrEvent`, `PollVote`, `AccountSecurity`, `AccountRestricted`, `WebhookSessionState`; envelope `Event::session`; `Disconnected::at` / `session`
- `VerifyOptions::allow_legacy_signature`

### Changed
- `quoted` on `send_text`, `send_image` and `send_video` is sent as `replyTo`, the field of the API contract (`reply_to` wins when both are set)
- The session ID is percent-encoded as one path segment, so names with spaces, `/`, `?`, `–` or emoji work; an empty 2xx body is not an error
- Webhook payload types follow the wire: the `qr` event's field is `code`; `account.restricted` keeps its snake_case fields (`is_active`, `enforcement_type`, `ends_at`)
- An empty secret never verifies (`verify_webhook`, `verify_signature`)

### Deprecated
- `quoted` on `SendTextParams`, `SendImageParams` and `SendVideoParams`: use `reply_to`
- `IncomingMessage::from`: never sent by the server; use `sender`
- `WebhookPayload::from_parts` (legacy body-only signature, no replay protection): use `WebhookPayload::from_headers`

## [0.2.0] - 2026-11-13

### Added
- `types::PairingFailed`, `PairingSucceeded`, `PairingMethod` and `PairingFailureReason` for the `pairing.failed` / `pairing.succeeded` events: `reason` is the closed set (`PairingFailureReason::KNOWN`) and a value a newer server adds decodes as `PairingFailureReason::Unknown` instead of failing; treat it like `Error`
- `types::Disconnected` and `DisconnectReason` for the `disconnected` event: `will_reconnect` is always present, `reason` is the closed set (`DisconnectReason::KNOWN`) and a value a newer server adds decodes as `DisconnectReason::Unknown` instead of failing
- `webhook::verify_webhook` / `VerifyOptions` / `WebhookPayload::from_headers`: verify `x-wi-signature-v2` (HMAC of `<t>.<body>`) with replay protection (default tolerance 300 s); fall back to the legacy `x-wi-signature` only when no v2 header is sent
- `types::Receipt` and `ReceiptStatus` for the `receipt` event

## [0.1.1] - 2026-09-03

### Added
- Integration test suite with 46 tests using `wiremock`
- Verification for all message types, error mapping, and webhook payloads

### Fixed
- Clippy warnings around error construction
- Corrected repository URL to point to `wiApi/rust`

## [0.1.0] - 2026-09-03

### Added
- Initial release of the official wi-api Rust SDK
- Asynchronous client powered by Tokio and Reqwest with rustls
- Strongly-typed WhatsApp session management and messaging models
- Webhook signature validation and parsing

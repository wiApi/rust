# wi-api Rust SDK

[![Crates.io](https://img.shields.io/crates/v/wi-api?style=flat-square)](https://crates.io/crates/wi-api)
[![docs.rs](https://img.shields.io/docsrs/wi-api?style=flat-square)](https://docs.rs/wi-api)
[![license](https://img.shields.io/crates/l/wi-api?style=flat-square)](LICENSE)

Rust SDK for [wi-api](https://wi.api.br). Async, fully typed, no OpenSSL dependency.

## Install

```toml
[dependencies]
wi-api = "0.1"
tokio = { version = "1", features = ["full"] }
```

Or with cargo-add:

```bash
cargo add wi-api
```

## Quick start

```rust
use wi_api::{Wi, types::SendTextParams};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let wi = Wi::new(std::env::var("WI_API_KEY")?);

    let msg = wi
        .session("my-instance")
        .send_text(SendTextParams {
            to: "5511999999999".into(),
            text: "Hello from wi-api".into(),
            ..Default::default()
        })
        .await?;

    println!("sent: {}", msg.message_id);
    Ok(())
}
```

## Sessions

```rust
let session = wi.session("my-instance"); // an ID or a name; any characters

session.connect().await?;                       // starts pairing, may return a QR
let qr = session.qr().await?;                   // qr string + qr_image (PNG data URI)
let code = session.pair_phone("5511999999999").await?; // 8-character code in code.pair_code
session.pause().await?;                         // durable pause (no auto reconnect)
session.resume().await?;
session.disconnect().await?;
session.logout().await?;

let check = session.check_number("5511999999999").await?;
println!("on WhatsApp: {} jid={:?}", check.is_on_whatsapp, check.jid);
```

### Status and long poll

```rust
use wi_api::types::StatusOptions;

let first = session.status().await?;
println!("{:?} can_send={} v{}", first.status, first.can_send, first.status_version);

// Waits up to 30 s for the next change (the request timeout is raised to wait + 10 s).
let next = session
    .status_with(StatusOptions { wait: Some(30), since: Some(first.status_version) })
    .await?;
if next.changed { /* ... */ }
```

## Sending messages

Every send takes camelCase on the wire and returns a `MessageResponse` (`message_id`,
`id`, `replayed`). Media sends take `url` **or** `media_id`; replies use `reply_to`
(the old `quoted` still works but is deprecated).

```rust
use wi_api::types::*;

session.send_text(SendTextParams {
    to: "5511999999999".into(),
    text: "Hello!".into(),
    reply_to: Some("3EB0...".into()),
    ..Default::default()
}).await?;

session.send_image(SendImageParams {
    to: "5511999999999".into(),
    url: "https://example.com/photo.jpg".into(),
    caption: Some("Look at this".into()),
    ..Default::default()
}).await?;

session.send_audio(SendAudioParams {
    to: "5511999999999".into(),
    url: "https://example.com/audio.ogg".into(),
    ptt: Some(true),
    ..Default::default()
}).await?;

session.send_poll(SendPollParams {
    to: "120363000000000000@g.us".into(),
    question: "Lunch?".into(),
    options: vec!["Pizza".into(), "Sushi".into()],
    poll_type: Some(PollType::Poll),
    ..Default::default()
}).await?;

session.send_voice(SendVoiceParams {   // text to speech
    to: "5511999999999".into(),
    text: "Your order is ready".into(),
    ..Default::default()
}).await?;

session.edit_message(EditMessageParams {
    to: "5511999999999".into(),
    id: message_id.clone(),
    text: "Hello, edited".into(),
    ..Default::default()
}).await?;
session.delete_message(DeleteMessageParams {
    to: "5511999999999".into(),
    id: message_id,
    ..Default::default()
}).await?;
```

Also: `send_document`, `send_video`, `send_location`, `send_contact`, `send_sticker`,
`send_link`, `react`, `mark_read`, `presence`.

### Idempotency

Every send has a `_with` twin that takes `SendOptions` (the `Idempotency-Key` header). Repeating a
send with the same key and body within 24 hours returns the first answer (`replayed: Some(true)`)
instead of sending again, so a send that timed out can be retried safely:

```rust
session
    .send_text_with(params, SendOptions::idempotency_key("order-1042-confirmation"))
    .await?;
```

### Interactive messages

Unofficial WhatsApp formats: a refusal is `422 interactive_not_delivered` and retrying does not help.

```rust
session.send_buttons(SendButtonsParams {
    to: "5511999999999".into(),
    body: "Confirm the order?".into(),
    buttons: vec![
        ReplyButton { id: "yes".into(), text: "Yes".into() },
        ReplyButton { id: "no".into(), text: "No".into() },
    ],
    ..Default::default()
}).await?;

session.send_cta(SendCtaParams {
    to: "5511999999999".into(),
    body: "Pay with Pix".into(),
    header: Some(CtaHeader::Image { image: "https://example.com/qr.png".into() }),
    buttons: vec![
        CtaButton::Copy { text: "Copy code".into(), code: "00020126...".into() },
        CtaButton::Url { text: "Open".into(), url: "https://example.com/pay".into() },
    ],
    ..Default::default()
}).await?;

session.send_list(SendListParams {
    to: "5511999999999".into(),
    title: "Menu".into(),
    body: "Pick one".into(),
    button_text: "Choose".into(),
    sections: vec![ListSection {
        title: "Mains".into(),
        rows: vec![ListRow { id: "r1".into(), title: "Pasta".into(), description: None }],
    }],
    ..Default::default()
}).await?;
```

## Groups

`session.groups()` (the routes name the session in `session_id`; `list` uses `GET /sessions/{id}/groups`).

```rust
use wi_api::groups::*;

let page = session.groups().list(ListGroupsParams {
    query: Some("family".into()),
    limit: Some(20),
    ..Default::default()
}).await?;
println!("{} of {:?}", page.groups.len(), page.total); // total = X-Total-Count

let created = session.groups().create(CreateGroupParams {
    name: "Team".into(),
    participants: vec!["5511999999999".into()],
    description: Some("Daily sync".into()),
}).await?;
let jid = created.group.jid;

let res = session.groups().add_participants(&jid, vec!["5511888888888".into()]).await?;
for p in res.participants.iter().filter(|p| !p.success) {
    eprintln!("{} failed with {:?}", p.jid, p.status);
}
session.groups().set_announce(&jid, true).await?;
session.groups().set_ephemeral(&jid, GroupEphemeral::Days7).await?;
let link = session.groups().invite_link(&jid).await?.link;
```

Also `info`, `participants_detailed`, `revoke_invite_link`, `invite_info`, `join`, `leave`,
`set_name`, `set_topic`, `set_photo` (URL/base64 or an uploaded `media_id`), `remove_photo`,
`set_locked`, `send_invite`, `join_requests`, `update_join_requests`, `set_join_approval`,
`set_member_add_mode`, and `promote_` / `demote_` / `remove_participants`.

## Webhook management

```rust
use wi_api::webhooks_api::*;

let hook = session.webhooks().create(CreateWebhookParams {
    url: "https://example.com/wi".into(),
    events: Some(vec!["message".into(), "receipt".into(), "poll.vote".into()]),
    ..Default::default()
}).await?;
// Without `secret` the SDK generates 32 random bytes (64 hex chars): the server never does, and an
// unsigned webhook cannot be verified. `secret` is only in this response: store it.
let secret = hook.secret.unwrap();

let page = session.webhooks().list(ListWebhooksParams::default()).await?;
// page.next_cursor is the X-Next-Cursor header; None on the last page.

let failed = session.webhooks().deliveries(&hook.id, ListDeliveriesParams {
    since: Some(std::time::SystemTime::now().into()),
    ..Default::default()
}).await?;
session.webhooks().replay(&hook.id, &failed[0].id).await?;
```

`update` takes only the fields to change (`label: Some(None)` clears the label), `delete` removes
the webhook. Valid `events` are the names in `wi_api::events::WEBHOOK_EVENTS` (`messages` and
`connection` are not names: `400 invalid_events`).

## Media

Upload a file once and send it by `media_id` instead of a public URL:

```rust
use wi_api::media::UploadMediaParams;

let media = wi.media().upload(bytes, UploadMediaParams {
    filename: "report.pdf".into(),
    mime_type: Some("application/pdf".into()),
    ..Default::default()
}).await?;

session.send_document(SendDocumentParams {
    to: "5511999999999".into(),
    media_id: Some(media.media_id),
    filename: Some("report.pdf".into()),
    ..Default::default()
}).await?;
```

`upload` reserves the upload, computes the SHA-256, `PUT`s the bytes to the signed URL with exactly
the headers the server returned and **without the API key**, then confirms it. A failed `PUT` is an
error and the upload is not confirmed. `create_upload` and `complete` are the two API calls on their
own.

## Webhooks

Verify over the **exact raw bytes** you received (never re-serialized JSON). Every current delivery
carries `x-wi-signature-v2`; a delivery without it is rejected, so nobody can strip v2 and replay a
captured delivery. Only a receiver behind something that removes that header needs
`allow_legacy_signature: true`, which gives up replay protection.

```rust
use wi_api::{
    types::EventData,
    webhook::{verify_webhook, VerifyOptions, WebhookPayload},
};

// Axum handler
async fn webhook(
    headers: axum::http::HeaderMap,
    body: axum::body::Bytes,
) -> axum::response::Response {
    use axum::{http::StatusCode, response::IntoResponse};

    let pairs: Vec<(&str, &str)> = headers
        .iter()
        .filter_map(|(k, v)| Some((k.as_str(), v.to_str().ok()?)))
        .collect();
    let secret = std::env::var("WI_WEBHOOK_SECRET").unwrap();

    // 5 minute replay tolerance by default (VerifyOptions::tolerance_seconds).
    let Some(parsed) =
        WebhookPayload::from_headers(body, &pairs, secret.as_bytes(), VerifyOptions::default())
    else {
        return (StatusCode::UNAUTHORIZED, "invalid signature").into_response();
    };
    let Ok(payload) = parsed else {
        return (StatusCode::BAD_REQUEST, "invalid json").into_response();
    };

    match payload.event.typed() {
        // `sender` is who sent it; there is no `from`.
        Ok(EventData::Message(m)) => println!("{} says {:?}", m.sender, m.text),
        Ok(EventData::Receipt(r)) => println!("{:?} {:?}", r.status, r.message_ids),
        Ok(EventData::Qr(qr)) => println!("scan {}", qr.code), // the field is `code`
        Ok(EventData::PollVote(v)) => println!("{} voted {:?}", v.sender, v.votes),
        Ok(EventData::AccountRestricted(a)) => println!("restricted: {}", a.is_active),
        Ok(other) => println!("{other:?}"),
        Err(e) => eprintln!("payload: {e}"),
    }

    StatusCode::NO_CONTENT.into_response()
}
```

`Event::typed()` decodes `message`, `message.sent`, `receipt`, `connecting`, `connected`,
`disconnected`, `qr`, `pairing.failed`, `pairing.succeeded`, `poll.vote`, `account.security`
and `account.restricted`; any other event (or a name a newer server adds) is `EventData::Other(raw)`.
`event.data_as::<T>()` decodes a payload yourself. The envelope has `session_id`, `session`
(`id`, `name`, `phone`) and `session_metadata`.

`verify_webhook(body, headers, secret, options)` is the plain boolean check (constant-time compare;
an empty secret never verifies).

## Error handling

```rust
use wi_api::error::{codes, WiError};

match session.send_text(params).await {
    Ok(msg) => println!("sent: {}", msg.message_id),
    Err(e) if e.is_rate_limited() => {
        // 429: retry_after_seconds comes from the body or the Retry-After header
        tokio::time::sleep(std::time::Duration::from_secs(e.retry_after_seconds().unwrap_or(1))).await;
    }
    Err(WiError::Api { status, code, message, details, .. }) => {
        // Branch on `code` (wi_api::error::codes), never on `message`.
        if code.as_deref() == Some(codes::NOT_ON_WHATSAPP) { /* ... */ }
        eprintln!("API {status}: {message} {details:?}");
    }
    Err(WiError::Request(e)) => eprintln!("network: {e}"),
    Err(e) => eprintln!("{e}"),
}
```

## Configuration

```rust
use std::time::Duration;

let wi = Wi::builder(api_key)
    .base_url("https://endpoint.wi.api.br")
    .timeout(Duration::from_secs(10))
    .build();
```

A long-poll `status_with(wait)` raises that timeout to `wait + 10 s`, and a media `upload` to at
least 5 minutes (`UploadMediaParams::upload_timeout`).

## Resources

- [crates.io](https://crates.io/crates/wi-api)
- [docs.rs](https://docs.rs/wi-api)
- [Dashboard](https://wi.api.br)
- [Docs](https://docs.wi.api.br)
- [Changelog](https://github.com/wiApi/rust/releases)

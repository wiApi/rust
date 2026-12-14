use serde_json::json;
use std::time::Duration;
use wi_api::{
    error::{codes, WiError},
    types::*,
    Wi,
};
use wiremock::{
    matchers::{body_json, header, header_exists, method, path, query_param},
    Mock, MockServer, Request, ResponseTemplate,
};

const NAME: &str = "Vendas – SP/1?";
const NAME_PATH: &str = "Vendas%20%E2%80%93%20SP%2F1%3F";

fn client(server: &MockServer) -> Wi {
    Wi::builder("test-key").base_url(server.uri()).build()
}

fn ok_message() -> ResponseTemplate {
    ResponseTemplate::new(200)
        .set_body_json(json!({"success": true, "messageId": "m1", "id": "m1"}))
}

fn has_no_header(name: &'static str) -> impl Fn(&Request) -> bool {
    move |req: &Request| !req.headers.contains_key(name)
}

// ─── Session path and `session_id` ────────────────────────────────────────────

#[tokio::test]
async fn session_name_is_one_percent_encoded_path_segment() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("/sessions/{NAME_PATH}/status")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"connected": true})))
        .expect(1)
        .mount(&server)
        .await;
    let status = client(&server).session(NAME).status().await.unwrap();
    assert!(status.connected);
    server.verify().await;
}

#[tokio::test]
async fn routes_outside_the_session_path_send_session_id_query_not_header() {
    let server = MockServer::start().await;
    for route in [
        "/chat/send/buttons",
        "/chat/send/cta",
        "/chat/send/list",
        "/chat/send/edit",
    ] {
        Mock::given(method("POST"))
            .and(path(route))
            .and(query_param("session_id", NAME))
            .and(has_no_header("x-instance"))
            .and(header("x-api-key", "test-key"))
            .respond_with(ok_message())
            .expect(1)
            .mount(&server)
            .await;
    }
    Mock::given(method("POST"))
        .and(path("/chat/delete"))
        .and(query_param("session_id", NAME))
        .and(body_json(
            json!({"to": "55", "id": "m1", "fromMe": false, "participant": "1@lid"}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"success": true})))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/user/check"))
        .and(query_param("session_id", NAME))
        .and(body_json(json!({"phone": "5511999999999"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "isOnWhatsApp": true, "jid": "5511999999999@s.whatsapp.net", "phone": "5511999999999"
        })))
        .expect(1)
        .mount(&server)
        .await;

    let s = client(&server).session(NAME);
    s.send_buttons(SendButtonsParams {
        to: "55".into(),
        body: "b".into(),
        buttons: vec![ReplyButton {
            id: "1".into(),
            text: "Yes".into(),
        }],
        ..Default::default()
    })
    .await
    .unwrap();
    s.send_cta(SendCtaParams {
        to: "55".into(),
        body: "b".into(),
        buttons: vec![CtaButton::Call {
            text: "Call".into(),
            phone: "5511999999999".into(),
        }],
        ..Default::default()
    })
    .await
    .unwrap();
    s.send_list(SendListParams {
        to: "55".into(),
        ..Default::default()
    })
    .await
    .unwrap();
    s.edit_message(EditMessageParams {
        to: "55".into(),
        id: "m1".into(),
        text: "new".into(),
        ..Default::default()
    })
    .await
    .unwrap();
    assert!(
        s.delete_message(DeleteMessageParams {
            to: "55".into(),
            id: "m1".into(),
            from_me: Some(false),
            participant: Some("1@lid".into()),
        })
        .await
        .unwrap()
        .success
    );
    let check = s.check_number("5511999999999").await.unwrap();
    assert!(check.is_on_whatsapp);
    assert_eq!(check.jid.as_deref(), Some("5511999999999@s.whatsapp.net"));
    server.verify().await;
}

// ─── Interactive bodies ───────────────────────────────────────────────────────

#[tokio::test]
async fn interactive_bodies_are_camel_case_and_tagged() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/send/cta"))
        .and(body_json(json!({
            "to": "55",
            "body": "Pay",
            "footer": "f",
            "header": {"document": "https://x/a.pdf", "filename": "a.pdf"},
            "buttons": [
                {"type": "url", "text": "Open", "url": "https://x"},
                {"type": "copy", "text": "Copy", "code": "123"},
                {"type": "call", "text": "Call", "phone": "+5511999999999"}
            ],
            "replyTo": "q1"
        })))
        .respond_with(ok_message())
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/chat/send/list"))
        .and(body_json(json!({
            "to": "55",
            "title": "T",
            "body": "B",
            "buttonText": "Choose",
            "sections": [{"title": "S", "rows": [{"id": "r1", "title": "Row", "description": "d"}, {"id": "r2", "title": "Row 2"}]}]
        })))
        .respond_with(ok_message())
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/chat/send/buttons"))
        .and(body_json(json!({
            "to": "55", "body": "B", "buttons": [{"id": "a", "text": "A"}]
        })))
        .respond_with(ok_message())
        .expect(1)
        .mount(&server)
        .await;

    let s = client(&server).session("s");
    s.send_cta(SendCtaParams {
        to: "55".into(),
        body: "Pay".into(),
        footer: Some("f".into()),
        header: Some(CtaHeader::Document {
            document: "https://x/a.pdf".into(),
            filename: Some("a.pdf".into()),
            mimetype: None,
        }),
        buttons: vec![
            CtaButton::Url {
                text: "Open".into(),
                url: "https://x".into(),
            },
            CtaButton::Copy {
                text: "Copy".into(),
                code: "123".into(),
            },
            CtaButton::Call {
                text: "Call".into(),
                phone: "+5511999999999".into(),
            },
        ],
        reply_to: Some("q1".into()),
    })
    .await
    .unwrap();
    s.send_list(SendListParams {
        to: "55".into(),
        title: "T".into(),
        body: "B".into(),
        footer: None,
        button_text: "Choose".into(),
        sections: vec![ListSection {
            title: "S".into(),
            rows: vec![
                ListRow {
                    id: "r1".into(),
                    title: "Row".into(),
                    description: Some("d".into()),
                },
                ListRow {
                    id: "r2".into(),
                    title: "Row 2".into(),
                    description: None,
                },
            ],
        }],
        reply_to: None,
    })
    .await
    .unwrap();
    s.send_buttons(SendButtonsParams {
        to: "55".into(),
        body: "B".into(),
        buttons: vec![ReplyButton {
            id: "a".into(),
            text: "A".into(),
        }],
        ..Default::default()
    })
    .await
    .unwrap();
    server.verify().await;
}

#[tokio::test]
async fn interactive_refusal_is_a_422_api_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/send/buttons"))
        .respond_with(ResponseTemplate::new(422).set_body_json(json!({
            "error": {"code": "interactive_not_delivered", "message": "refused"}
        })))
        .mount(&server)
        .await;
    let err = client(&server)
        .session("s")
        .send_buttons(SendButtonsParams::default())
        .await
        .unwrap_err();
    assert_eq!(err.status(), Some(422));
    assert_eq!(err.code(), Some(codes::INTERACTIVE_NOT_DELIVERED));
}

// ─── Send bodies ──────────────────────────────────────────────────────────────

#[tokio::test]
async fn send_bodies_use_camel_case_and_media_id() {
    let server = MockServer::start().await;
    let cases = [
        (
            "send-image",
            json!({"to": "55", "mediaId": "med_1", "caption": "c", "replyTo": "q", "mentions": ["1@s.whatsapp.net"], "mentionAll": true}),
        ),
        (
            "send-sticker",
            json!({"to": "55", "url": "https://x/s.webp", "emojis": ["😀"], "accessibilityLabel": "a", "packName": "p", "publisher": "q", "audio": "https://x/a.ogg", "replyTo": "q"}),
        ),
        (
            "send-poll",
            json!({"to": "55", "question": "?", "options": ["a", "b"], "multipleAnswers": false, "maxAnswers": 1, "endTime": 1800000000, "hideParticipantName": true, "allowAddOption": true, "pollType": "quiz", "correctAnswer": 1}),
        ),
        (
            "send-link",
            json!({"to": "55", "url": "https://x", "title": "t", "description": "d"}),
        ),
        (
            "send-voice",
            json!({"to": "55", "text": "hi", "voice": {"provider": "openai", "voiceId": "v"}, "replyTo": "q"}),
        ),
        (
            "send-text",
            json!({"to": "55", "text": "hi", "mentionAll": true, "linkPreview": false}),
        ),
    ];
    for (route, body) in &cases {
        Mock::given(method("POST"))
            .and(path(format!("/sessions/s/messages/{route}")))
            .and(body_json(body.clone()))
            .respond_with(ok_message())
            .expect(1)
            .mount(&server)
            .await;
    }

    let s = client(&server).session("s");
    s.send_image(SendImageParams {
        to: "55".into(),
        media_id: Some("med_1".into()),
        caption: Some("c".into()),
        reply_to: Some("q".into()),
        mentions: Some(vec!["1@s.whatsapp.net".into()]),
        mention_all: Some(true),
        ..Default::default()
    })
    .await
    .unwrap();
    s.send_sticker(SendStickerParams {
        to: "55".into(),
        url: "https://x/s.webp".into(),
        emojis: Some(vec!["😀".into()]),
        accessibility_label: Some("a".into()),
        pack_name: Some("p".into()),
        publisher: Some("q".into()),
        audio: Some("https://x/a.ogg".into()),
        reply_to: Some("q".into()),
        ..Default::default()
    })
    .await
    .unwrap();
    s.send_poll(SendPollParams {
        to: "55".into(),
        question: "?".into(),
        options: vec!["a".into(), "b".into()],
        multiple_answers: Some(false),
        max_answers: Some(1),
        end_time: Some(1_800_000_000),
        hide_participant_name: Some(true),
        allow_add_option: Some(true),
        poll_type: Some(PollType::Quiz),
        correct_answer: Some(1),
    })
    .await
    .unwrap();
    s.send_link(SendLinkParams {
        to: "55".into(),
        url: "https://x".into(),
        title: Some("t".into()),
        description: Some("d".into()),
    })
    .await
    .unwrap();
    s.send_voice(SendVoiceParams {
        to: "55".into(),
        text: "hi".into(),
        voice: Some(VoiceSettings {
            provider: Some("openai".into()),
            voice_id: Some("v".into()),
        }),
        reply_to: Some("q".into()),
    })
    .await
    .unwrap();
    s.send_text(SendTextParams {
        to: "55".into(),
        text: "hi".into(),
        mention_all: Some(true),
        link_preview: Some(false),
        ..Default::default()
    })
    .await
    .unwrap();
    server.verify().await;
}

#[tokio::test]
#[allow(deprecated)]
async fn reply_to_wins_over_deprecated_quoted() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/sessions/s/messages/send-video"))
        .and(body_json(json!({"to": "55", "url": "u", "replyTo": "new"})))
        .respond_with(ok_message())
        .expect(1)
        .mount(&server)
        .await;
    client(&server)
        .session("s")
        .send_video(SendVideoParams {
            to: "55".into(),
            url: "u".into(),
            quoted: Some("old".into()),
            reply_to: Some("new".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    server.verify().await;
}

#[tokio::test]
async fn message_response_fills_id_and_message_id_from_each_other() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/sessions/s/messages/send-text"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"id": "only-id", "replayed": true})),
        )
        .mount(&server)
        .await;
    let msg = client(&server)
        .session("s")
        .send_text(SendTextParams::default())
        .await
        .unwrap();
    assert_eq!(msg.message_id, "only-id");
    assert_eq!(msg.id, "only-id");
    assert_eq!(msg.replayed, Some(true));
}

// ─── Idempotency ──────────────────────────────────────────────────────────────

#[tokio::test]
async fn idempotency_key_goes_in_the_header_on_both_send_families() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/sessions/s/messages/send-text"))
        .and(header("idempotency-key", "k-1"))
        .respond_with(ok_message())
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/chat/send/list"))
        .and(header("idempotency-key", "k-2"))
        .respond_with(ok_message())
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/sessions/s/messages/send-image"))
        .and(has_no_header("idempotency-key"))
        .respond_with(ok_message())
        .expect(1)
        .mount(&server)
        .await;

    let s = client(&server).session("s");
    s.send_text_with(
        SendTextParams::default(),
        SendOptions::idempotency_key("k-1"),
    )
    .await
    .unwrap();
    s.send_list_with(
        SendListParams::default(),
        SendOptions::idempotency_key("k-2"),
    )
    .await
    .unwrap();
    s.send_image(SendImageParams::default()).await.unwrap();
    server.verify().await;
}

// ─── Status, long poll, lifecycle ─────────────────────────────────────────────

#[tokio::test]
async fn status_decodes_the_full_document() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/sessions/s/status"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "connected": true, "phone": "5511", "pushName": "Ana", "status": "connected",
            "paused": false, "canSend": true, "canSendReason": null, "statusVersion": 42,
            "changed": false,
            "account": {"type": "business", "platform": "smba"},
            "lastPairing": {"method": "qr", "result": "failed", "reason": "timeout", "at": "2026-12-13T10:00:00Z"},
            "lastDisconnect": {"reason": "temporary_ban", "at": "2026-12-13T10:00:00Z", "code": 403, "retryAfterSeconds": 60}
        })))
        .mount(&server)
        .await;
    let st = client(&server).session("s").status().await.unwrap();
    assert_eq!(st.status, SessionConnectionStatus::Connected);
    assert_eq!(st.status_version, 42);
    assert!(st.can_send && !st.paused);
    assert_eq!(st.push_name.as_deref(), Some("Ana"));
    assert_eq!(st.account.unwrap().account_type, "business");
    let pairing = st.last_pairing.unwrap();
    assert_eq!(pairing.reason, Some(PairingFailureReason::Timeout));
    let drop = st.last_disconnect.unwrap();
    assert_eq!(drop.reason, DisconnectReason::TemporaryBan);
    assert_eq!(drop.retry_after_seconds, Some(60));
}

#[tokio::test]
async fn long_poll_sends_wait_and_since_and_outlives_the_client_timeout() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/sessions/s/status"))
        .and(query_param("wait", "1"))
        .and(query_param("since", "7"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_delay(Duration::from_millis(400))
                .set_body_json(json!({"connected": true, "statusVersion": 8, "changed": true})),
        )
        .expect(1)
        .mount(&server)
        .await;

    // The client timeout (100 ms) is shorter than the server's answer (400 ms):
    // only the raised long-poll timeout (wait + 10 s) lets it through.
    let wi = Wi::builder("k")
        .base_url(server.uri())
        .timeout(Duration::from_millis(100))
        .build();
    let st = wi
        .session("s")
        .status_with(StatusOptions {
            wait: Some(1),
            since: Some(7),
        })
        .await
        .unwrap();
    assert!(st.changed);
    assert_eq!(st.status_version, 8);
    server.verify().await;
}

#[tokio::test]
async fn plain_status_still_honors_the_client_timeout() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/sessions/s/status"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_delay(Duration::from_millis(500))
                .set_body_json(json!({"connected": true})),
        )
        .mount(&server)
        .await;
    let wi = Wi::builder("k")
        .base_url(server.uri())
        .timeout(Duration::from_millis(100))
        .build();
    let err = wi.session("s").status().await.unwrap_err();
    assert!(matches!(err, WiError::Request(e) if e.is_timeout()));
}

#[tokio::test]
async fn lifecycle_routes_and_results() {
    let server = MockServer::start().await;
    let routes = [
        (
            "/sessions/s/connect",
            json!({"success": true, "qr": "2@abc"}),
        ),
        ("/sessions/s/disconnect", json!({"success": true})),
        ("/sessions/s/logout", json!({"success": true})),
        (
            "/sessions/s/pause",
            json!({"success": true, "paused": true}),
        ),
        (
            "/sessions/s/resume",
            json!({"success": true, "paused": false, "qr": "2@def"}),
        ),
    ];
    for (route, body) in routes {
        Mock::given(method("POST"))
            .and(path(route))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .expect(1)
            .mount(&server)
            .await;
    }
    Mock::given(method("GET"))
        .and(path("/sessions/s/qr"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "qr": "2@abc", "qrImage": "data:image/png;base64,AAA", "status": "connecting",
            "connected": false, "phone": "55"
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/sessions/s/pairphone"))
        .and(body_json(json!({"phone": "5511"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "success": true, "code": "ABCD1234", "pairCode": "ABCD1234"
        })))
        .expect(1)
        .mount(&server)
        .await;

    let s = client(&server).session("s");
    assert_eq!(s.connect().await.unwrap().qr.as_deref(), Some("2@abc"));
    assert!(s.disconnect().await.unwrap().success);
    assert!(s.logout().await.unwrap().success);
    assert!(s.pause().await.unwrap().paused);
    let resumed = s.resume().await.unwrap();
    assert!(!resumed.paused);
    assert_eq!(resumed.qr.as_deref(), Some("2@def"));
    let qr = s.qr().await.unwrap();
    assert_eq!(qr.qr_image.as_deref(), Some("data:image/png;base64,AAA"));
    assert_eq!(qr.status, Some(SessionConnectionStatus::Connecting));
    let pair = s.pair_phone("5511").await.unwrap();
    assert_eq!(pair.code.as_deref(), Some("ABCD1234"));
    assert_eq!(pair.pair_code.as_deref(), Some("ABCD1234"));
    server.verify().await;
}

#[tokio::test]
async fn empty_success_body_is_not_an_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/sessions/s/disconnect"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/sessions/s/chat/react"))
        .and(header_exists("x-api-key"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    let s = client(&server).session("s");
    assert!(!s.disconnect().await.unwrap().success);
    s.react(SendReactionParams::default()).await.unwrap();
}

// ─── Errors ───────────────────────────────────────────────────────────────────

async fn error_of(template: ResponseTemplate) -> WiError {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/sessions/s/qr"))
        .respond_with(template)
        .mount(&server)
        .await;
    client(&server).session("s").qr().await.unwrap_err()
}

#[tokio::test]
async fn nested_error_exposes_code_details_and_retry_after_from_body() {
    let err = error_of(ResponseTemplate::new(429).set_body_json(json!({
        "error": {
            "code": "send_rate_exceeded",
            "message": "slow down",
            "retryAfterSeconds": 12,
            "limit": 30
        }
    })))
    .await;
    assert!(err.is_rate_limited());
    assert_eq!(err.code(), Some(codes::SEND_RATE_EXCEEDED));
    assert_eq!(err.retry_after_seconds(), Some(12));
    match err {
        WiError::Api {
            message, details, ..
        } => {
            assert_eq!(message, "slow down");
            assert_eq!(details.get("limit"), Some(&json!(30)));
            assert!(!details.contains_key("code") && !details.contains_key("message"));
        }
        other => panic!("unexpected: {other:?}"),
    }
}

#[tokio::test]
async fn flat_error_is_still_read() {
    let err = error_of(
        ResponseTemplate::new(403)
            .set_body_json(json!({"error": "forbidden thing", "code": "key_forbidden"})),
    )
    .await;
    assert!(!err.is_rate_limited());
    assert_eq!(err.code(), Some("key_forbidden"));
    assert_eq!(err.to_string(), "HTTP 403: forbidden thing");
}

#[tokio::test]
async fn retry_after_header_seconds_and_http_date() {
    let err = error_of(
        ResponseTemplate::new(503)
            .insert_header("retry-after", "9")
            .set_body_json(json!({"error": {"code": "service_unavailable", "message": "later"}})),
    )
    .await;
    assert_eq!(err.retry_after_seconds(), Some(9));

    // A date in the future: about 120 s ahead of now, formatted as IMF-fixdate.
    let at = std::time::SystemTime::now() + Duration::from_secs(120);
    let secs = at.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let date = imf_fixdate(secs);
    let err =
        error_of(ResponseTemplate::new(503).insert_header("retry-after", date.as_str())).await;
    let wait = err.retry_after_seconds().unwrap();
    assert!((115..=121).contains(&wait), "{wait}");

    // The body wins over the header.
    let err = error_of(
        ResponseTemplate::new(429)
            .insert_header("retry-after", "99")
            .set_body_json(
                json!({"error": {"code": "rate_limited", "message": "m", "retryAfterSeconds": 3}}),
            ),
    )
    .await;
    assert_eq!(err.retry_after_seconds(), Some(3));
}

/// `Sun, 06 Nov 1994 08:49:37 GMT` for unix seconds.
fn imf_fixdate(secs: i64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{}, {d:02} {} {y} {:02}:{:02}:{:02} GMT",
        DAYS[days.rem_euclid(7) as usize],
        MONTHS[m as usize - 1],
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

#[tokio::test]
async fn non_json_error_body_falls_back_to_the_status() {
    let err =
        error_of(ResponseTemplate::new(502).set_body_string("<html>bad gateway</html>")).await;
    assert_eq!(err.to_string(), "HTTP 502: HTTP 502");
    assert_eq!(err.code(), None);
}

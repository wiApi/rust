use serde_json::json;
use std::time::{Duration, UNIX_EPOCH};
use wi_api::webhooks_api::*;
use wi_api::Wi;
use wiremock::{
    matchers::{header, method, path, query_param, query_param_is_missing},
    Mock, MockServer, Request, ResponseTemplate,
};

const NAME: &str = "Vendas – SP";

fn client(server: &MockServer) -> Wi {
    Wi::builder("test-key").base_url(server.uri()).build()
}

fn body_of(req: &Request) -> serde_json::Value {
    serde_json::from_slice(&req.body).unwrap()
}

fn webhook_json() -> serde_json::Value {
    json!({
        "id": "wh_1", "sessionId": "sess", "url": "https://x/hook", "hasSecret": true,
        "secretFingerprint": "abcd1234", "label": "prod", "createdByKeyId": "key_1",
        "events": ["message"], "retryCount": 3, "legacySignatures": true, "active": true,
        "status": "active", "consecutiveFailures": 0,
        "createdAt": "2026-12-13T10:00:00Z", "updatedAt": "2026-12-13T10:00:00Z"
    })
}

#[tokio::test]
async fn list_sends_session_id_and_follows_the_cursor_header() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/webhooks"))
        .and(query_param("sessionId", NAME))
        .and(query_param("mine", "true"))
        .and(query_param("limit", "1"))
        .and(query_param("cursor", "c0"))
        .and(header("x-api-key", "test-key"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("x-next-cursor", "c1")
                .set_body_json(json!([webhook_json()])),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/webhooks"))
        .and(query_param_is_missing("mine"))
        .and(query_param_is_missing("cursor"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([])))
        .expect(1)
        .mount(&server)
        .await;

    let hooks = client(&server).session(NAME).webhooks();
    let page = hooks
        .list(ListWebhooksParams {
            mine: true,
            limit: Some(1),
            cursor: Some("c0".into()),
        })
        .await
        .unwrap();
    assert_eq!(page.next_cursor.as_deref(), Some("c1"));
    let w = &page.webhooks[0];
    assert_eq!(w.id, "wh_1");
    assert!(w.has_secret && w.secret.is_none());
    assert_eq!(w.secret_fingerprint.as_deref(), Some("abcd1234"));
    assert_eq!(w.legacy_signatures, Some(true));

    let last = hooks.list(ListWebhooksParams::default()).await.unwrap();
    assert!(last.webhooks.is_empty());
    assert_eq!(last.next_cursor, None);
    server.verify().await;
}

#[tokio::test]
async fn create_generates_a_csprng_secret_when_none_is_given() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/webhooks"))
        .respond_with(ResponseTemplate::new(201).set_body_json(webhook_json()))
        .mount(&server)
        .await;
    let hooks = client(&server).session(NAME).webhooks();
    for _ in 0..2 {
        hooks
            .create(CreateWebhookParams {
                url: "https://x/hook".into(),
                events: Some(vec!["message".into(), "poll.vote".into()]),
                retry_count: Some(5),
                label: Some("prod".into()),
                legacy_signatures: Some(false),
                headers: Some([("x-env".to_string(), "prod".to_string())].into()),
                ..Default::default()
            })
            .await
            .unwrap();
    }
    hooks
        .create(CreateWebhookParams {
            url: "https://x/hook".into(),
            secret: Some("my-own-secret".into()),
            ..Default::default()
        })
        .await
        .unwrap();

    let bodies: Vec<_> = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(body_of)
        .collect();
    let generated: Vec<&str> = bodies[..2]
        .iter()
        .map(|b| b["secret"].as_str().unwrap())
        .collect();
    for s in &generated {
        assert_eq!(s.len(), 64);
        assert!(
            s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
            "{s}"
        );
    }
    assert_ne!(generated[0], generated[1]);
    assert_eq!(bodies[0]["sessionId"], NAME);
    assert_eq!(bodies[0]["url"], "https://x/hook");
    assert_eq!(bodies[0]["events"], json!(["message", "poll.vote"]));
    assert_eq!(bodies[0]["retryCount"], 5);
    assert_eq!(bodies[0]["label"], "prod");
    assert_eq!(bodies[0]["legacySignatures"], false);
    assert_eq!(bodies[0]["headers"], json!({"x-env": "prod"}));
    // A secret the caller gives is kept as is, and the minimal body has no extras.
    assert_eq!(
        bodies[2],
        json!({"sessionId": NAME, "url": "https://x/hook", "secret": "my-own-secret"})
    );
}

#[tokio::test]
async fn create_returns_the_secret_only_the_server_sends_once() {
    let server = MockServer::start().await;
    let mut created = webhook_json();
    created["secret"] = json!("echoed");
    Mock::given(method("POST"))
        .and(path("/webhooks"))
        .respond_with(ResponseTemplate::new(201).set_body_json(created))
        .mount(&server)
        .await;
    let w = client(&server)
        .session("s")
        .webhooks()
        .create(CreateWebhookParams {
            url: "https://x".into(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(w.secret.as_deref(), Some("echoed"));
}

#[tokio::test]
async fn update_patches_only_set_fields_and_null_clears_the_label() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path("/webhooks/wh%2F1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(webhook_json()))
        .mount(&server)
        .await;
    let hooks = client(&server).session("s").webhooks();
    hooks
        .update(
            "wh/1",
            UpdateWebhookParams {
                active: Some(false),
                label: Some(None),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    hooks
        .update(
            "wh/1",
            UpdateWebhookParams {
                label: Some(Some("x".into())),
                retry_count: Some(0),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    hooks
        .update("wh/1", UpdateWebhookParams::default())
        .await
        .unwrap();
    let bodies: Vec<_> = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(body_of)
        .collect();
    assert_eq!(bodies[0], json!({"active": false, "label": null}));
    assert_eq!(bodies[1], json!({"label": "x", "retryCount": 0}));
    assert_eq!(bodies[2], json!({}));
}

#[tokio::test]
async fn delete_deliveries_and_replay() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/webhooks/wh_1"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"deleted": true, "id": "wh_1"})),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/webhooks/wh_1/deliveries"))
        .and(query_param("since", "2026-12-13T10:00:00.250Z"))
        .and(query_param("event", "message"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {"id": "d1", "event": "message", "status": "failed", "statusCode": 500, "attempts": 4,
             "error": "boom", "createdAt": "2026-12-13T10:01:00Z"},
            {"id": "d2", "event": "message", "status": "delivered", "statusCode": 200, "attempts": 1,
             "createdAt": "2026-12-13T10:02:00Z"}
        ])))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/webhooks/wh_1/deliveries"))
        .and(query_param("since", "2026-01-01T00:00:00Z"))
        .and(query_param_is_missing("event"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([])))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/webhooks/wh_1/deliveries/d1/replay"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "d1", "replayed": true, "statusCode": 200
        })))
        .expect(1)
        .mount(&server)
        .await;

    let hooks = client(&server).session("s").webhooks();
    let del = hooks.delete("wh_1").await.unwrap();
    assert!(del.deleted);
    assert_eq!(del.id, "wh_1");
    let deliveries = hooks
        .deliveries(
            "wh_1",
            ListDeliveriesParams {
                since: Some((UNIX_EPOCH + Duration::from_millis(1_797_156_000_250)).into()),
                event: Some("message".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!(deliveries[0].status, "failed");
    assert_eq!(deliveries[0].status_code, Some(500));
    assert_eq!(deliveries[0].error.as_deref(), Some("boom"));
    assert_eq!(deliveries[1].attempts, 1);
    hooks
        .deliveries(
            "wh_1",
            ListDeliveriesParams {
                since: Some("2026-01-01T00:00:00Z".into()),
                event: None,
            },
        )
        .await
        .unwrap();
    let replay = hooks.replay("wh_1", "d1").await.unwrap();
    assert!(replay.replayed);
    assert_eq!(replay.status_code, Some(200));
    server.verify().await;
}

#[test]
fn generated_secrets_are_64_hex_and_unique() {
    let a = generate_secret().unwrap();
    let b = generate_secret().unwrap();
    assert_eq!(a.len(), 64);
    assert!(a
        .bytes()
        .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
    assert_ne!(a, b);
}

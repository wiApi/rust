use serde_json::json;
use sha2::{Digest, Sha256};
use wi_api::{error::WiError, media::*, types::SendDocumentParams, Wi};
use wiremock::{
    matchers::{body_bytes, body_json, header, method, path},
    Mock, MockServer, Request, ResponseTemplate,
};

fn client(server: &MockServer) -> Wi {
    Wi::builder("test-key").base_url(server.uri()).build()
}

fn has_no_header(name: &'static str) -> impl Fn(&Request) -> bool {
    move |req: &Request| !req.headers.contains_key(name)
}

fn reservation(server: &MockServer, headers: Option<serde_json::Value>) -> serde_json::Value {
    let mut r = json!({
        "mediaId": "med_1", "status": "pending_upload", "filename": "report.pdf",
        "mimeType": "application/pdf", "sizeBytes": 5,
        "uploadUrl": format!("{}/storage/signed?sig=abc", server.uri()),
        "uploadHost": "storage.example", "method": "PUT",
        "expiresAt": "2026-12-13T10:15:00Z"
    });
    if let Some(h) = headers {
        r["headers"] = h;
    }
    r
}

#[tokio::test]
async fn upload_reserves_puts_without_api_key_with_exact_headers_and_completes() {
    let server = MockServer::start().await;
    let bytes = b"hello".to_vec();
    let sha = hex::encode(Sha256::digest(&bytes));

    Mock::given(method("POST"))
        .and(path("/media/uploads"))
        .and(header("x-api-key", "test-key"))
        .and(body_json(json!({
            "filename": "report.pdf", "mimeType": "application/pdf", "sizeBytes": 5,
            "sha256": sha, "purpose": "message", "ttlSeconds": 3600
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(reservation(
            &server,
            Some(json!({"content-type": "application/pdf", "x-amz-meta": "1"})),
        )))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path("/storage/signed"))
        .and(header("content-type", "application/pdf"))
        .and(header("x-amz-meta", "1"))
        .and(has_no_header("x-api-key"))
        .and(has_no_header("authorization"))
        .and(body_bytes(bytes.clone()))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/media/med_1/complete"))
        .and(header("x-api-key", "test-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "mediaId": "med_1", "status": "ready", "detectedMime": "application/pdf",
            "sizeBytes": 5, "sha256": sha, "source": "upload", "downloadUrl": "https://dl/x", "extra": 1
        })))
        .expect(1)
        .mount(&server)
        .await;

    let media = client(&server)
        .media()
        .upload(
            bytes,
            UploadMediaParams {
                filename: "report.pdf".into(),
                mime_type: Some("application/pdf".into()),
                purpose: Some(MediaPurpose::Message),
                ttl_seconds: Some(3600),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(media.media_id, "med_1");
    assert_eq!(media.status, "ready");
    assert_eq!(media.sha256.as_deref(), Some(sha.as_str()));
    assert_eq!(media.extra.get("extra"), Some(&json!(1)));
    server.verify().await;

    // The media id plugs into a send.
    let send = Mock::given(method("POST"))
        .and(path("/sessions/s/messages/send-document"))
        .and(body_json(
            json!({"to": "55", "mediaId": "med_1", "filename": "report.pdf"}),
        ))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"messageId": "m", "id": "m"})),
        );
    send.expect(1).mount(&server).await;
    client(&server)
        .session("s")
        .send_document(SendDocumentParams {
            to: "55".into(),
            media_id: Some(media.media_id),
            filename: Some("report.pdf".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    server.verify().await;
}

#[tokio::test]
async fn upload_falls_back_to_content_type_only_when_the_server_sent_no_headers() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/media/uploads"))
        .and(body_json(json!({
            "filename": "a.bin", "mimeType": "application/octet-stream", "sizeBytes": 3
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(reservation(&server, None)))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path("/storage/signed"))
        .and(header("content-type", "application/octet-stream"))
        .and(has_no_header("x-api-key"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/media/med_1/complete"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"mediaId": "med_1", "status": "ready"})),
        )
        .expect(1)
        .mount(&server)
        .await;

    // `checksum: Some(false)` leaves `sha256` out of the reservation.
    client(&server)
        .media()
        .upload(
            vec![1u8, 2, 3],
            UploadMediaParams {
                filename: "a.bin".into(),
                checksum: Some(false),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    server.verify().await;
}

#[tokio::test]
async fn failed_put_is_an_error_and_complete_is_not_called() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/media/uploads"))
        .respond_with(ResponseTemplate::new(201).set_body_json(reservation(&server, None)))
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path("/storage/signed"))
        .respond_with(ResponseTemplate::new(403).set_body_json(json!({
            "error": {"code": "upload_url_expired", "message": "expired"}
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/media/med_1/complete"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"mediaId": "med_1"})))
        .expect(0)
        .mount(&server)
        .await;

    let err = client(&server)
        .media()
        .upload(
            b"hello".to_vec(),
            UploadMediaParams {
                filename: "r.pdf".into(),
                ..Default::default()
            },
        )
        .await
        .unwrap_err();
    match err {
        WiError::Api { status, code, .. } => {
            assert_eq!(status, 403);
            assert_eq!(code.as_deref(), Some("upload_url_expired"));
        }
        other => panic!("unexpected: {other:?}"),
    }
    server.verify().await;
}

#[tokio::test]
async fn create_upload_and_complete_are_available_on_their_own() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/media/uploads"))
        .and(body_json(json!({
            "filename": "p.jpg", "mimeType": "image/jpeg", "sizeBytes": 10,
            "sha256": "a".repeat(64), "purpose": "group_photo"
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(reservation(&server, None)))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/media/med_1/complete"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "mediaId": "med_1", "status": "failed", "error": {"code": "hash_mismatch", "message": "bad"}
        })))
        .expect(1)
        .mount(&server)
        .await;

    let m = client(&server).media();
    let up = m
        .create_upload(CreateMediaUploadParams {
            filename: "p.jpg".into(),
            mime_type: "image/jpeg".into(),
            size_bytes: 10,
            sha256: Some("a".repeat(64)),
            purpose: Some(MediaPurpose::GroupPhoto),
            ttl_seconds: None,
        })
        .await
        .unwrap();
    assert_eq!(up.media_id, "med_1");
    assert_eq!(up.upload_host.as_deref(), Some("storage.example"));
    assert!(up.upload_url.ends_with("/storage/signed?sig=abc"));
    let done = m.complete("med_1").await.unwrap();
    assert_eq!(done.error.unwrap().code, "hash_mismatch");
    server.verify().await;
}

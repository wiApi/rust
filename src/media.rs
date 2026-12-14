//! Upload files once and send them by `media_id` instead of a public URL
//! (`POST /media/uploads` → `PUT upload_url` → `POST /media/{id}/complete`).

use bytes::Bytes;
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, ops::Deref, sync::Arc, time::Duration};

use crate::{
    error::WiError,
    http::{segment, Request, Transport},
};

/// Large videos take longer than one API call to upload.
const DEFAULT_UPLOAD_TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// What a file is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaPurpose {
    Message,
    Status,
    ProfilePhoto,
    GroupPhoto,
    Channel,
    ChatbotAsset,
}

/// Parameters of [`MediaClient::create_upload`].
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CreateMediaUploadParams {
    pub filename: String,
    pub mime_type: String,
    /// Exact size in bytes.
    pub size_bytes: u64,
    /// Hex SHA-256 of the bytes (64 characters); checked on upload when sent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub purpose: Option<MediaPurpose>,
    /// How long the file stays available (60 s to 7 days, default 24 h).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ttl_seconds: Option<u32>,
}

/// Why a media failed.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct MediaError {
    pub code: String,
    pub message: String,
}

/// A media file. Unknown fields are kept in `extra`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Media {
    pub media_id: String,
    /// `pending_upload`, `ready`, `failed` or `deleted`; open.
    pub status: String,
    pub filename: Option<String>,
    pub mime_type: Option<String>,
    pub detected_mime: Option<String>,
    pub size_bytes: Option<u64>,
    pub sha256: Option<String>,
    pub purpose: Option<String>,
    /// `upload` or `import`; open.
    pub source: Option<String>,
    pub created_at: Option<String>,
    pub uploaded_at: Option<String>,
    pub upload_expires_at: Option<String>,
    pub expires_at: Option<String>,
    pub error: Option<MediaError>,
    /// Temporary (15 min) download URL.
    pub download_url: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A reserved upload: the media plus where to `PUT` the bytes.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MediaUpload {
    #[serde(flatten)]
    pub media: Media,
    /// Single-use URL (15 min) for the bytes. No API key: the URL is the credential.
    pub upload_url: String,
    /// Host of `upload_url`, for an egress allowlist.
    pub upload_host: Option<String>,
    /// HTTP method of the upload; `PUT` when absent.
    pub method: Option<String>,
    /// Headers the upload must carry, exactly.
    pub headers: Option<HashMap<String, String>>,
    pub curl_example: Option<String>,
    pub max_size_bytes: Option<u64>,
}

impl Deref for MediaUpload {
    type Target = Media;

    fn deref(&self) -> &Media {
        &self.media
    }
}

/// Parameters of [`MediaClient::upload`].
#[derive(Debug, Clone, Default)]
pub struct UploadMediaParams {
    pub filename: String,
    /// Declared type; defaults to `application/octet-stream`.
    pub mime_type: Option<String>,
    pub purpose: Option<MediaPurpose>,
    pub ttl_seconds: Option<u32>,
    /// `Some(false)` skips the SHA-256 the server uses to check the bytes. Default: on.
    pub checksum: Option<bool>,
    /// Timeout of the byte upload. Default: 5 minutes or the client timeout,
    /// whichever is longer.
    pub upload_timeout: Option<Duration>,
}

/// Media routes. Obtain via [`Wi::media`](crate::Wi::media).
#[derive(Clone)]
pub struct MediaClient {
    t: Arc<Transport>,
}

impl MediaClient {
    pub(crate) fn new(t: Arc<Transport>) -> Self {
        Self { t }
    }

    /// Reserve a `media_id` and a single-use upload URL (valid 15 minutes).
    pub async fn create_upload(
        &self,
        params: CreateMediaUploadParams,
    ) -> Result<MediaUpload, WiError> {
        self.t
            .json(Request::post("/media/uploads").json(&params)?)
            .await
    }

    /// Confirm the upload and get the media metadata. Idempotent.
    pub async fn complete(&self, media_id: &str) -> Result<Media, WiError> {
        self.t
            .json(Request::post(format!(
                "/media/{}/complete",
                segment(media_id)
            )))
            .await
    }

    /// Upload bytes in one call: reserves the upload, `PUT`s the bytes to the
    /// signed URL (no API key is sent there) and confirms it. Returns the
    /// media, whose `media_id` goes in any media send. A failed `PUT` is an
    /// error and the upload is not confirmed.
    ///
    /// ```rust,no_run
    /// # async fn f(wi: wi_api::Wi, bytes: Vec<u8>) -> Result<(), wi_api::WiError> {
    /// use wi_api::{media::UploadMediaParams, types::SendDocumentParams};
    /// let media = wi.media().upload(bytes, UploadMediaParams {
    ///     filename: "report.pdf".into(),
    ///     mime_type: Some("application/pdf".into()),
    ///     ..Default::default()
    /// }).await?;
    /// wi.session("my-instance").send_document(SendDocumentParams {
    ///     to: "5511999999999".into(),
    ///     media_id: Some(media.media_id),
    ///     filename: Some("report.pdf".into()),
    ///     ..Default::default()
    /// }).await?;
    /// # Ok(()) }
    /// ```
    pub async fn upload(
        &self,
        body: impl Into<Bytes>,
        params: UploadMediaParams,
    ) -> Result<Media, WiError> {
        let bytes: Bytes = body.into();
        let mime_type = params
            .mime_type
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| "application/octet-stream".to_owned());

        let create = CreateMediaUploadParams {
            filename: params.filename,
            mime_type: mime_type.clone(),
            size_bytes: bytes.len() as u64,
            sha256: (params.checksum != Some(false)).then(|| hex::encode(Sha256::digest(&bytes))),
            purpose: params.purpose,
            ttl_seconds: params.ttl_seconds,
        };
        let upload = self.create_upload(create).await?;

        let method = match upload.method.as_deref() {
            Some(m) => Method::from_bytes(m.as_bytes()).unwrap_or(Method::PUT),
            None => Method::PUT,
        };
        // No API key here: the signed URL is the credential.
        let mut put = self
            .t
            .http
            .request(method, &upload.upload_url)
            .timeout(
                params
                    .upload_timeout
                    .unwrap_or_else(|| DEFAULT_UPLOAD_TIMEOUT.max(self.t.timeout)),
            )
            .body(bytes);
        match &upload.headers {
            // Exactly the headers the server asks for; they already name the type.
            Some(headers) => {
                for (k, v) in headers {
                    put = put.header(k, v);
                }
            }
            None => put = put.header("content-type", mime_type),
        }
        let res = put.send().await?;
        if !res.status().is_success() {
            return Err(WiError::from_response(res).await);
        }

        self.complete(&upload.media.media_id).await
    }
}

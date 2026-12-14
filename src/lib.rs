//! Official Rust SDK for the [wi-api](https://wi.api.br) WhatsApp platform.
//!
//! # Quick start
//!
//! ```rust,no_run
//! use wi_api::{Wi, types::SendTextParams};
//!
//! #[tokio::main]
//! async fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     let wi = Wi::new("YOUR_API_KEY");
//!     let session = wi.session("my-instance");
//!
//!     let msg = session.send_text(SendTextParams {
//!         to: "5511999999999".into(),
//!         text: "Hello from wi-api".into(),
//!         ..Default::default()
//!     }).await?;
//!
//!     println!("sent: {}", msg.message_id);
//!     Ok(())
//! }
//! ```

#[macro_use]
mod macros;

pub mod error;
pub mod events;
pub mod groups;
mod http;
pub mod media;
mod messages;
pub mod session;
mod time;
pub mod types;
pub mod webhook;
pub mod webhooks_api;

pub use error::WiError;
pub use session::Session;

use std::sync::Arc;
use std::time::Duration;

const DEFAULT_BASE_URL: &str = "https://endpoint.wi.api.br";

/// The wi-api client. Create with [`Wi::new`] or [`Wi::builder`].
#[derive(Clone)]
pub struct Wi {
    t: Arc<http::Transport>,
}

impl Wi {
    /// Create a client with the given API key and default settings.
    pub fn new(api_key: impl Into<String>) -> Self {
        Self::builder(api_key).build()
    }

    /// Create a [`WiBuilder`] for custom configuration.
    pub fn builder(api_key: impl Into<String>) -> WiBuilder {
        WiBuilder {
            api_key: api_key.into(),
            base_url: DEFAULT_BASE_URL.to_string(),
            timeout: Duration::from_secs(30),
        }
    }

    /// Return a [`Session`] scoped to the given session ID or name.
    pub fn session(&self, id: impl Into<String>) -> Session {
        Session {
            id: id.into(),
            t: self.t.clone(),
        }
    }

    /// Media uploads: send files by `media_id` instead of a public URL.
    pub fn media(&self) -> media::MediaClient {
        media::MediaClient::new(self.t.clone())
    }
}

/// Builder for [`Wi`].
pub struct WiBuilder {
    api_key: String,
    base_url: String,
    timeout: Duration,
}

impl WiBuilder {
    /// Override the API base URL. Default: `https://endpoint.wi.api.br`.
    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = url.into().trim_end_matches('/').to_string();
        self
    }

    /// Set the per-request timeout. Default: 30s. A long-poll `status` raises
    /// it to cover its `wait`, and a media upload to at least 5 minutes.
    pub fn timeout(mut self, d: Duration) -> Self {
        self.timeout = d;
        self
    }

    pub fn build(self) -> Wi {
        let http = reqwest::Client::builder()
            .build()
            .expect("failed to build HTTP client");

        Wi {
            t: Arc::new(http::Transport {
                http,
                base_url: self.base_url,
                api_key: self.api_key,
                timeout: self.timeout,
            }),
        }
    }
}

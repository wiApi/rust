//! Sends, interactive messages and message edits of a [`Session`].
//!
//! Every send has a `*_with` twin taking [`SendOptions`] (the optional
//! `Idempotency-Key`).

use crate::{error::WiError, http::Request, session::Session, types::*};

/// A send by `POST /sessions/{id}/messages/send-<kind>`: the plain method and
/// its `_with` twin that takes [`SendOptions`].
macro_rules! sends {
    ($($(#[$meta:meta])* $name:ident, $with:ident, $params:ty, $path:literal);+ $(;)?) => {
        $(
            $(#[$meta])*
            pub async fn $name(&self, p: $params) -> Result<MessageResponse, WiError> {
                self.$with(p, SendOptions::default()).await
            }

            #[doc = concat!("Like [`", stringify!($name), "`](Self::", stringify!($name), ") with per-call [`SendOptions`].")]
            pub async fn $with(
                &self,
                #[allow(unused_mut)] mut p: $params,
                options: SendOptions,
            ) -> Result<MessageResponse, WiError> {
                p.fold_quoted();
                let req = self.post($path).json(&p)?;
                self.send_message(req, &options).await
            }
        )+
    };
}

/// Params without a deprecated `quoted` keep their body as is.
macro_rules! no_fold_for {
    ($($t:ty),+) => { $(impl FoldQuoted for $t {})+ };
}
no_fold_for!(
    SendAudioParams,
    SendDocumentParams,
    SendLocationParams,
    SendContactParams,
    SendStickerParams,
    SendPollParams,
    SendLinkParams,
    SendVoiceParams,
    SendButtonsParams,
    SendCtaParams,
    SendListParams,
    EditMessageParams
);

impl Session {
    async fn send_message(
        &self,
        req: Request,
        options: &SendOptions,
    ) -> Result<MessageResponse, WiError> {
        self.t
            .json(req.idempotency_key(options.idempotency_key.as_deref()))
            .await
    }

    sends! {
        /// Send a text message.
        send_text, send_text_with, SendTextParams, "/messages/send-text";
        /// Send an image by `url` or `media_id`.
        send_image, send_image_with, SendImageParams, "/messages/send-image";
        /// Send an audio by `url` or `media_id`; `ptt: Some(true)` sends a voice note.
        send_audio, send_audio_with, SendAudioParams, "/messages/send-audio";
        /// Send a video by `url` or `media_id`.
        send_video, send_video_with, SendVideoParams, "/messages/send-video";
        /// Send a document by `url` or `media_id`.
        send_document, send_document_with, SendDocumentParams, "/messages/send-document";
        send_location, send_location_with, SendLocationParams, "/messages/send-location";
        send_contact, send_contact_with, SendContactParams, "/messages/send-contact";
        send_sticker, send_sticker_with, SendStickerParams, "/messages/send-sticker";
        send_poll, send_poll_with, SendPollParams, "/messages/send-poll";
        /// Send a link preview card.
        send_link, send_link_with, SendLinkParams, "/messages/send-link";
        /// Turn `text` into speech with the session's voice (or `voice`) and send
        /// it as a voice note. Needs a voice key on the account.
        send_voice, send_voice_with, SendVoiceParams, "/messages/send-voice";
    }

    pub async fn react(&self, p: SendReactionParams) -> Result<(), WiError> {
        self.t.send(self.post("/chat/react").json(&p)?).await?;
        Ok(())
    }

    /// `/chat/*` routes: the session goes in `session_id` (same as `x-instance`).
    async fn send_instance<P: serde::Serialize>(
        &self,
        path: &'static str,
        p: &P,
        options: &SendOptions,
    ) -> Result<MessageResponse, WiError> {
        let req = Request::post(path).instance(&self.id).json(p)?;
        self.send_message(req, options).await
    }

    /// Replace the text of a message this session sent (`POST /chat/send/edit`).
    pub async fn edit_message(&self, p: EditMessageParams) -> Result<MessageResponse, WiError> {
        self.edit_message_with(p, SendOptions::default()).await
    }

    /// Like [`edit_message`](Self::edit_message) with per-call [`SendOptions`].
    pub async fn edit_message_with(
        &self,
        p: EditMessageParams,
        options: SendOptions,
    ) -> Result<MessageResponse, WiError> {
        self.send_instance("/chat/send/edit", &p, &options).await
    }

    /// Delete a message for everyone (`POST /chat/delete`). In groups an admin
    /// can delete someone else's message: pass `from_me: Some(false)` and `participant`.
    pub async fn delete_message(&self, p: DeleteMessageParams) -> Result<SuccessResult, WiError> {
        let req = Request::post("/chat/delete").instance(&self.id).json(&p)?;
        self.t.json(req).await
    }

    // ─── Interactive ──────────────────────────────────────────────────────────
    // Unofficial WhatsApp formats: a refusal comes back as
    // `422 interactive_not_delivered`, and retrying does not help.

    /// Up to 3 quick-reply buttons (`POST /chat/send/buttons`).
    pub async fn send_buttons(&self, p: SendButtonsParams) -> Result<MessageResponse, WiError> {
        self.send_buttons_with(p, SendOptions::default()).await
    }

    /// Like [`send_buttons`](Self::send_buttons) with per-call [`SendOptions`].
    pub async fn send_buttons_with(
        &self,
        p: SendButtonsParams,
        options: SendOptions,
    ) -> Result<MessageResponse, WiError> {
        self.send_instance("/chat/send/buttons", &p, &options).await
    }

    /// 1 to 3 action buttons (open a link, copy a code, call a number), with an
    /// optional image, video or document header (`POST /chat/send/cta`).
    pub async fn send_cta(&self, p: SendCtaParams) -> Result<MessageResponse, WiError> {
        self.send_cta_with(p, SendOptions::default()).await
    }

    /// Like [`send_cta`](Self::send_cta) with per-call [`SendOptions`].
    pub async fn send_cta_with(
        &self,
        p: SendCtaParams,
        options: SendOptions,
    ) -> Result<MessageResponse, WiError> {
        self.send_instance("/chat/send/cta", &p, &options).await
    }

    /// A list of options in sections (`POST /chat/send/list`).
    pub async fn send_list(&self, p: SendListParams) -> Result<MessageResponse, WiError> {
        self.send_list_with(p, SendOptions::default()).await
    }

    /// Like [`send_list`](Self::send_list) with per-call [`SendOptions`].
    pub async fn send_list_with(
        &self,
        p: SendListParams,
        options: SendOptions,
    ) -> Result<MessageResponse, WiError> {
        self.send_instance("/chat/send/list", &p, &options).await
    }
}

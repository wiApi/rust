//! Event names the server delivers (<https://docs.wi.api.br/api/webhooks/#eventos>).

/// Every event name the server delivers, for `events` on
/// [`Webhooks::create`](crate::webhooks_api::Webhooks::create) and `update`.
/// Any other name is `400 invalid_events` (`messages` and `connection` are
/// not names). `message.history`, `history.chats` and `history.contacts` are
/// only delivered to webhooks that list them by name.
pub const WEBHOOK_EVENTS: [&str; 64] = [
    "message",
    "message.sent",
    "receipt",
    "message.edit",
    "message.delete",
    "message.reaction",
    "poll.vote",
    "ai.generation.completed",
    "ai.image",
    "message.star",
    "message.delete_for_me",
    "message.undecryptable",
    "message.history",
    "history.sync",
    "history.chats",
    "history.contacts",
    "offline.sync",
    "connecting",
    "connected",
    "disconnected",
    "qr",
    "pairing.failed",
    "pairing.succeeded",
    "call_offer",
    "call_outgoing",
    "call_active",
    "call_terminate",
    "call_reject",
    "presence",
    "chat_presence",
    "contact.update",
    "picture.update",
    "contact.about",
    "user.status_mute",
    "pushname.self",
    "blocklist.update",
    "identity.change",
    "privacy.update",
    "chat.update",
    "group.update",
    "label.chat",
    "label.message",
    "label.edit",
    "newsletter.join",
    "newsletter.leave",
    "newsletter.mute",
    "newsletter.update",
    "account.restricted",
    "account.security",
    "appstate.error",
    "appstate.recovered",
    "connection.unstable",
    "connection.error",
    "call",
    "call_accepted",
    "call_accept_failed",
    "event.response",
    "event.response.failed",
    "passkey.request",
    "passkey.confirmation",
    "passkey.error",
    "call.transcript",
    "call.agent_state",
    "call.agent_result",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_no_duplicates() {
        let mut sorted = WEBHOOK_EVENTS.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), WEBHOOK_EVENTS.len());
    }
}

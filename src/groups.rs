//! Group routes of a session (`/groups/*`, the session sent as `session_id`).
//!
//! Most changes require the session to be a group admin; WhatsApp refusals
//! come back as `403` (`chat_refused`, `forbidden`).

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use std::sync::Arc;

use crate::{
    error::WiError,
    http::{segment, Request, Transport},
};

/// Group routes of one session. Obtain via [`Session::groups`](crate::Session::groups).
#[derive(Clone)]
pub struct Groups {
    session: String,
    t: Arc<Transport>,
}

// ─── Types ────────────────────────────────────────────────────────────────────

/// Parameters of [`Groups::list`].
#[derive(Debug, Clone, Default)]
pub struct ListGroupsParams {
    /// Search by name (or number, 4+ digits); results come with `score`.
    /// Default `limit` 20 with `query`.
    pub query: Option<String>,
    /// Fields of each item, e.g. `["jid", "name"]`. Turns on server
    /// pagination (max 200 per page).
    pub fields: Option<Vec<String>>,
    /// `true` includes the member list of each group; `false` only the count.
    pub participants: Option<bool>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

/// A group member.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GroupParticipant {
    /// Main address; may be `@lid`.
    pub jid: String,
    /// `@lid` form, when known.
    pub lid: Option<String>,
    /// Phone JID, when known.
    pub pn: Option<String>,
    pub is_admin: bool,
    pub is_super_admin: bool,
}

/// One group of `GET /sessions/{id}/groups`. Every field is optional because
/// `fields` picks which ones come back; unknown fields are kept in `extra`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GroupSummary {
    pub jid: Option<String>,
    pub name: Option<String>,
    pub topic: Option<String>,
    /// Member count.
    pub participants: Option<u64>,
    /// Members, only with `participants: Some(true)`.
    pub participant_list: Option<Vec<GroupParticipant>>,
    pub announce: Option<bool>,
    pub locked: Option<bool>,
    /// `admin_add` or `all_member_add`.
    pub member_add_mode: Option<String>,
    pub join_approval_required: Option<bool>,
    /// Search relevance (0 to 1), only with `query`.
    pub score: Option<f64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Result of [`Groups::list`].
#[derive(Debug, Clone, Default)]
pub struct ListGroupsResult {
    pub groups: Vec<GroupSummary>,
    /// `X-Total-Count`: total before pagination. Only with `query`, `fields`,
    /// `limit` or `offset`; `None` otherwise.
    pub total: Option<u64>,
}

/// The session's own role in a group.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GroupMe {
    pub jid: String,
    pub is_admin: bool,
    pub is_super_admin: bool,
}

/// Group details. Unknown fields are kept in `extra`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GroupInfo {
    pub jid: String,
    pub name: String,
    pub topic: Option<String>,
    /// Member count.
    pub participants: u64,
    /// Only admins send messages.
    pub announce: bool,
    /// Only admins edit name, topic and photo.
    pub locked: bool,
    /// `admin_add` or `all_member_add`.
    pub member_add_mode: Option<String>,
    pub join_approval_required: Option<bool>,
    pub owner: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub created: Option<String>,
    pub admins: Option<Vec<String>>,
    /// Role of the session in the group.
    pub me: Option<GroupMe>,
    pub picture_url: Option<String>,
    pub participant_list: Option<Vec<GroupParticipant>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn lenient_string<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(match Option::<Value>::deserialize(d)? {
        Some(Value::String(s)) => Some(s),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    })
}

/// `{ success, group }`: answer of `create`, `info` and `invite_info`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GroupInfoResult {
    pub success: bool,
    pub group: GroupInfo,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CreateGroupParams {
    pub name: String,
    /// Phone numbers (international format) or JIDs.
    pub participants: Vec<String>,
    /// Group description, set right after the group is created.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// What [`Groups::update_participants`] does to the members.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ParticipantAction {
    Add,
    Remove,
    /// Make members admins.
    Promote,
    /// Remove admin rights.
    Demote,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateParticipantsParams {
    pub group_jid: String,
    /// Phone numbers or JIDs. One that cannot be resolved fails the whole request.
    pub participants: Vec<String>,
    pub action: ParticipantAction,
}

/// Outcome for one member of [`Groups::update_participants`].
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ParticipantResult {
    pub jid: String,
    /// Phone JID, when known.
    pub pn: Option<String>,
    pub success: bool,
    /// WhatsApp's code when it failed: `403` privacy or not allowed, `404`
    /// not on WhatsApp, `409` already a member.
    pub status: Option<u16>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct UpdateParticipantsResult {
    /// `true` only when every member was applied; check `participants` for each one.
    pub success: bool,
    pub participants: Vec<ParticipantResult>,
}

/// An invite to look up ([`Groups::invite_info`]) or join ([`Groups::join`]):
/// the code, the full link, or an invite that arrived as a message.
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum GroupInvite {
    /// The last part of the invite link.
    Code {
        #[serde(rename = "inviteCode")]
        invite_code: String,
    },
    /// The full `https://chat.whatsapp.com/...` link.
    Link { link: String },
    /// An invite that arrived as a message (`group_invite`). Only for
    /// [`Groups::invite_info`].
    Message {
        #[serde(rename = "groupJid")]
        group_jid: String,
        /// Who sent the invite message.
        #[serde(rename = "inviterJid")]
        inviter_jid: String,
        #[serde(rename = "inviteCode")]
        invite_code: String,
        /// Unix seconds of the invite's expiry.
        #[serde(skip_serializing_if = "Option::is_none")]
        expiration: Option<i64>,
    },
}

impl GroupInvite {
    pub fn code(code: impl Into<String>) -> Self {
        Self::Code {
            invite_code: code.into(),
        }
    }

    pub fn link(link: impl Into<String>) -> Self {
        Self::Link { link: link.into() }
    }
}

open_enum! {
    /// Role of a member in [`Groups::participants_detailed`]. A value a newer
    /// server adds decodes as `Unknown`.
    GroupRole {
        Participant => "participant",
        Admin => "admin",
        Superadmin => "superadmin",
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DetailedParticipant {
    pub jid: String,
    pub role: GroupRole,
    /// Phone JID, when the server knows it.
    pub phone_number: Option<String>,
    pub lid: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DetailedParticipantsResult {
    pub group_jid: String,
    pub participants: Vec<DetailedParticipant>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct InviteLinkResult {
    pub success: Option<bool>,
    pub link: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct JoinGroupResult {
    pub success: bool,
    pub group_jid: String,
    pub jid: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SendGroupInviteParams {
    pub group_jid: String,
    /// Numbers or JIDs that receive the invite.
    pub numbers: Vec<String>,
    /// Caption shown on the invite card.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SendGroupInviteResult {
    pub sent: Vec<String>,
    /// Numbers that did not get the invite; absent when every number did.
    pub failed: Option<Vec<String>>,
}

/// Someone waiting to join a group with join approval on.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GroupJoinRequest {
    pub jid: String,
    pub requested_at: String,
}

/// Approve or reject.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum JoinRequestAction {
    Approve,
    Reject,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateJoinRequestsParams {
    pub group_jid: String,
    pub jids: Vec<String>,
    pub action: JoinRequestAction,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct UpdatedParticipant {
    pub jid: String,
    pub role: Option<GroupRole>,
    pub phone_number: Option<String>,
    pub lid: Option<String>,
}

/// Disappearing messages: 24 h, 7 days, 90 days, or off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupEphemeral {
    Off,
    Hours24,
    Days7,
    Days90,
}

impl GroupEphemeral {
    /// The wire value in seconds: `0`, `86400`, `604800` or `7776000`.
    pub fn seconds(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Hours24 => 86_400,
            Self::Days7 => 604_800,
            Self::Days90 => 7_776_000,
        }
    }
}

/// Who can add members to a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MemberAddMode {
    /// Admins only.
    AdminAdd,
    /// Any member.
    AllMemberAdd,
}

/// Generic engine response of the group setting routes.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GroupOperationResult {
    pub success: Option<bool>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Source of [`Groups::set_photo`].
#[derive(Debug, Clone)]
pub enum GroupPhoto {
    /// An `http(s)` URL or base64 image (with or without a data URI prefix).
    Image(String),
    /// A file uploaded with [`MediaClient::upload`](crate::media::MediaClient::upload).
    MediaId(String),
}

// ─── Routes ───────────────────────────────────────────────────────────────────

impl Groups {
    pub(crate) fn new(session: String, t: Arc<Transport>) -> Self {
        Self { session, t }
    }

    async fn post<R: serde::de::DeserializeOwned + Default>(
        &self,
        path: &'static str,
        body: &impl Serialize,
    ) -> Result<R, WiError> {
        let req = Request::post(path).instance(&self.session).json(body)?;
        self.t.json(req).await
    }

    async fn post_jid<R: serde::de::DeserializeOwned + Default>(
        &self,
        path: &'static str,
        group_jid: &str,
    ) -> Result<R, WiError> {
        self.post(path, &serde_json::json!({ "groupJid": group_jid }))
            .await
    }

    /// List the session's groups (`GET /sessions/{id}/groups`). With `query`
    /// the results are sorted by relevance (`score`); with `query`, `fields`,
    /// `limit` or `offset` the server paginates and `total` carries
    /// `X-Total-Count`.
    pub async fn list(&self, params: ListGroupsParams) -> Result<ListGroupsResult, WiError> {
        let req = Request::get(format!("/sessions/{}/groups", segment(&self.session)))
            .query_opt("query", params.query)
            .query_opt("fields", params.fields.map(|f| f.join(",")))
            .query_opt("participants", params.participants)
            .query_opt("limit", params.limit)
            .query_opt("offset", params.offset);
        let reply = self.t.send(req).await?;
        let total = reply
            .headers
            .get("x-total-count")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse().ok());
        // The body is an array; `{ "groups": [...] }` is accepted too.
        let items = match reply.json::<Value>()? {
            Value::Array(items) => items,
            Value::Object(mut o) => match o.remove("groups") {
                Some(Value::Array(items)) => items,
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        let groups = items
            .into_iter()
            .map(serde_json::from_value)
            .collect::<Result<_, _>>()?;
        Ok(ListGroupsResult { groups, total })
    }

    /// Create a group and add the participants.
    pub async fn create(&self, params: CreateGroupParams) -> Result<GroupInfoResult, WiError> {
        self.post("/groups/create", &params).await
    }

    /// Add, remove, promote or demote members (`POST /groups/participants`).
    /// Admins only. The request succeeds once WhatsApp answers; each member's
    /// outcome is in `participants` (`success: false` with WhatsApp's `status`).
    pub async fn update_participants(
        &self,
        params: UpdateParticipantsParams,
    ) -> Result<UpdateParticipantsResult, WiError> {
        self.post("/groups/participants", &params).await
    }

    async fn members(
        &self,
        group_jid: &str,
        participants: Vec<String>,
        action: ParticipantAction,
    ) -> Result<UpdateParticipantsResult, WiError> {
        self.update_participants(UpdateParticipantsParams {
            group_jid: group_jid.to_owned(),
            participants,
            action,
        })
        .await
    }

    pub async fn add_participants(
        &self,
        group_jid: &str,
        participants: Vec<String>,
    ) -> Result<UpdateParticipantsResult, WiError> {
        self.members(group_jid, participants, ParticipantAction::Add)
            .await
    }

    pub async fn remove_participants(
        &self,
        group_jid: &str,
        participants: Vec<String>,
    ) -> Result<UpdateParticipantsResult, WiError> {
        self.members(group_jid, participants, ParticipantAction::Remove)
            .await
    }

    /// Make members admins.
    pub async fn promote_participants(
        &self,
        group_jid: &str,
        participants: Vec<String>,
    ) -> Result<UpdateParticipantsResult, WiError> {
        self.members(group_jid, participants, ParticipantAction::Promote)
            .await
    }

    /// Remove admin rights.
    pub async fn demote_participants(
        &self,
        group_jid: &str,
        participants: Vec<String>,
    ) -> Result<UpdateParticipantsResult, WiError> {
        self.members(group_jid, participants, ParticipantAction::Demote)
            .await
    }

    /// Group details: members, admins, settings and the session's own role (`me`).
    pub async fn info(&self, group_jid: &str) -> Result<GroupInfoResult, WiError> {
        self.post_jid("/groups/info", group_jid).await
    }

    /// Members with their role (`participant`, `admin`, `superadmin`) and phone JID when known.
    pub async fn participants_detailed(
        &self,
        group_jid: &str,
    ) -> Result<DetailedParticipantsResult, WiError> {
        self.post_jid("/groups/participants/detailed", group_jid)
            .await
    }

    /// Current invite link.
    pub async fn invite_link(&self, group_jid: &str) -> Result<InviteLinkResult, WiError> {
        self.post_jid("/groups/invitelink", group_jid).await
    }

    /// Invalidate the current invite link and get a new one. Admins only.
    pub async fn revoke_invite_link(&self, group_jid: &str) -> Result<InviteLinkResult, WiError> {
        self.post_jid("/groups/invitelink/revoke", group_jid).await
    }

    /// Details of a group before joining: by invite code, full link, or an
    /// invite that arrived as a message.
    pub async fn invite_info(&self, invite: GroupInvite) -> Result<GroupInfoResult, WiError> {
        self.post("/groups/inviteinfo", &invite).await
    }

    /// Join a group by invite code or full link.
    pub async fn join(&self, invite: GroupInvite) -> Result<JoinGroupResult, WiError> {
        self.post("/groups/join", &invite).await
    }

    pub async fn leave(&self, group_jid: &str) -> Result<GroupOperationResult, WiError> {
        self.post_jid("/groups/leave", group_jid).await
    }

    /// Rename the group (up to 100 characters).
    pub async fn set_name(
        &self,
        group_jid: &str,
        name: &str,
    ) -> Result<GroupOperationResult, WiError> {
        self.post(
            "/groups/name",
            &serde_json::json!({ "groupJid": group_jid, "name": name }),
        )
        .await
    }

    /// Change the group description.
    pub async fn set_topic(
        &self,
        group_jid: &str,
        topic: &str,
    ) -> Result<GroupOperationResult, WiError> {
        self.post(
            "/groups/topic",
            &serde_json::json!({ "groupJid": group_jid, "topic": topic }),
        )
        .await
    }

    /// Set the group photo from an image URL / base64 or an uploaded `media_id`.
    pub async fn set_photo(
        &self,
        group_jid: &str,
        photo: GroupPhoto,
    ) -> Result<GroupOperationResult, WiError> {
        let body = match photo {
            GroupPhoto::Image(image) => {
                serde_json::json!({ "groupJid": group_jid, "image": image })
            }
            GroupPhoto::MediaId(id) => serde_json::json!({ "groupJid": group_jid, "mediaId": id }),
        };
        self.post("/groups/photo", &body).await
    }

    pub async fn remove_photo(&self, group_jid: &str) -> Result<GroupOperationResult, WiError> {
        self.post_jid("/groups/photo/remove", group_jid).await
    }

    /// `true`: only admins send messages.
    pub async fn set_announce(
        &self,
        group_jid: &str,
        announce: bool,
    ) -> Result<GroupOperationResult, WiError> {
        self.post(
            "/groups/announce",
            &serde_json::json!({ "groupJid": group_jid, "announce": announce }),
        )
        .await
    }

    /// `true`: only admins edit name, description and photo.
    pub async fn set_locked(
        &self,
        group_jid: &str,
        locked: bool,
    ) -> Result<GroupOperationResult, WiError> {
        self.post(
            "/groups/locked",
            &serde_json::json!({ "groupJid": group_jid, "locked": locked }),
        )
        .await
    }

    /// Disappearing messages.
    pub async fn set_ephemeral(
        &self,
        group_jid: &str,
        expiration: GroupEphemeral,
    ) -> Result<GroupOperationResult, WiError> {
        self.post(
            "/groups/ephemeral",
            &serde_json::json!({ "groupJid": group_jid, "expiration": expiration.seconds() }),
        )
        .await
    }

    /// Send the group invite card to each number. Admins only; per-number
    /// failures go in `failed`.
    pub async fn send_invite(
        &self,
        params: SendGroupInviteParams,
    ) -> Result<SendGroupInviteResult, WiError> {
        self.post("/groups/send-invite", &params).await
    }

    /// Pending join requests (needs join approval on). Admins only.
    pub async fn join_requests(&self, group_jid: &str) -> Result<Vec<GroupJoinRequest>, WiError> {
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct Body {
            requests: Vec<GroupJoinRequest>,
        }
        let body: Body = self.post_jid("/groups/join-requests", group_jid).await?;
        Ok(body.requests)
    }

    /// Approve or reject join requests. Admins only.
    pub async fn update_join_requests(
        &self,
        params: UpdateJoinRequestsParams,
    ) -> Result<Vec<UpdatedParticipant>, WiError> {
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct Body {
            updated: Vec<UpdatedParticipant>,
        }
        let body: Body = self.post("/groups/join-requests/update", &params).await?;
        Ok(body.updated)
    }

    /// `true`: people using the invite link wait for approval. Admins only.
    pub async fn set_join_approval(
        &self,
        group_jid: &str,
        enabled: bool,
    ) -> Result<crate::types::SuccessResult, WiError> {
        self.post(
            "/groups/settings/join-approval",
            &serde_json::json!({ "groupJid": group_jid, "enabled": enabled }),
        )
        .await
    }

    /// Who can add members. Admins only.
    pub async fn set_member_add_mode(
        &self,
        group_jid: &str,
        mode: MemberAddMode,
    ) -> Result<crate::types::SuccessResult, WiError> {
        self.post(
            "/groups/settings/member-add-mode",
            &serde_json::json!({ "groupJid": group_jid, "mode": mode }),
        )
        .await
    }
}

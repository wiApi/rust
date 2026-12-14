use serde_json::json;
use wi_api::groups::*;
use wi_api::Wi;
use wiremock::{
    matchers::{body_json, header, method, path, query_param, query_param_is_missing},
    Mock, MockServer, ResponseTemplate,
};

const NAME: &str = "Vendas – SP/1?";
const JID: &str = "120363000000000000@g.us";

fn client(server: &MockServer) -> Wi {
    Wi::builder("test-key").base_url(server.uri()).build()
}

async fn post(server: &MockServer, route: &str, body: serde_json::Value, reply: serde_json::Value) {
    Mock::given(method("POST"))
        .and(path(route))
        .and(query_param("session_id", NAME))
        .and(header("x-api-key", "test-key"))
        .and(body_json(body))
        .respond_with(ResponseTemplate::new(200).set_body_json(reply))
        .expect(1)
        .mount(server)
        .await;
}

#[tokio::test]
async fn list_uses_the_session_path_and_reads_total_from_the_header() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/sessions/Vendas%20%E2%80%93%20SP%2F1%3F/groups"))
        .and(query_param("query", "family"))
        .and(query_param("fields", "jid,name"))
        .and(query_param("participants", "true"))
        .and(query_param("limit", "10"))
        .and(query_param("offset", "20"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("x-total-count", "57")
                .set_body_json(json!([
                    {"jid": JID, "name": "Family", "participants": 3, "score": 0.9,
                     "participantList": [{"jid": "1@lid", "isAdmin": true, "isSuperAdmin": false}],
                     "memberAddMode": "admin_add", "joinApprovalRequired": false, "novel": 1}
                ])),
        )
        .expect(1)
        .mount(&server)
        .await;
    let res = client(&server)
        .session(NAME)
        .groups()
        .list(ListGroupsParams {
            query: Some("family".into()),
            fields: Some(vec!["jid".into(), "name".into()]),
            participants: Some(true),
            limit: Some(10),
            offset: Some(20),
        })
        .await
        .unwrap();
    assert_eq!(res.total, Some(57));
    let g = &res.groups[0];
    assert_eq!(g.jid.as_deref(), Some(JID));
    assert_eq!(g.participants, Some(3));
    assert!(g.participant_list.as_ref().unwrap()[0].is_admin);
    assert_eq!(g.member_add_mode.as_deref(), Some("admin_add"));
    assert_eq!(g.extra.get("novel"), Some(&json!(1)));
    server.verify().await;
}

#[tokio::test]
async fn list_without_filters_has_no_total_and_accepts_the_object_shape() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/sessions/s/groups"))
        .and(query_param_is_missing("query"))
        .and(query_param_is_missing("limit"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"groups": [{"jid": JID}]})))
        .expect(1)
        .mount(&server)
        .await;
    let res = client(&server)
        .session("s")
        .groups()
        .list(ListGroupsParams::default())
        .await
        .unwrap();
    assert_eq!(res.total, None);
    assert_eq!(res.groups.len(), 1);
}

#[tokio::test]
async fn create_info_and_invite_info_return_the_group() {
    let server = MockServer::start().await;
    let group = json!({
        "jid": JID, "name": "Team", "topic": "t", "participants": 2, "announce": false,
        "locked": true, "owner": "1@s.whatsapp.net", "created": 1_700_000_000,
        "admins": ["1@s.whatsapp.net"], "me": {"jid": "1@s.whatsapp.net", "isAdmin": true, "isSuperAdmin": true},
        "pictureUrl": "https://x/p.jpg"
    });
    post(
        &server,
        "/groups/create",
        json!({"name": "Team", "participants": ["5511"], "description": "d"}),
        json!({"success": true, "group": group}),
    )
    .await;
    post(
        &server,
        "/groups/info",
        json!({"groupJid": JID}),
        json!({"success": true, "group": group}),
    )
    .await;
    post(
        &server,
        "/groups/inviteinfo",
        json!({"groupJid": JID, "inviterJid": "9@s.whatsapp.net", "inviteCode": "ABC", "expiration": 1_800_000_000}),
        json!({"success": true, "group": group}),
    )
    .await;

    let g = client(&server).session(NAME).groups();
    let created = g
        .create(CreateGroupParams {
            name: "Team".into(),
            participants: vec!["5511".into()],
            description: Some("d".into()),
        })
        .await
        .unwrap();
    assert!(created.success);
    assert_eq!(created.group.jid, JID);
    assert!(created.group.locked);
    assert_eq!(created.group.created.as_deref(), Some("1700000000"));
    assert!(created.group.me.unwrap().is_super_admin);
    let info = g.info(JID).await.unwrap();
    assert_eq!(info.group.participants, 2);
    let by_message = g
        .invite_info(GroupInvite::Message {
            group_jid: JID.into(),
            inviter_jid: "9@s.whatsapp.net".into(),
            invite_code: "ABC".into(),
            expiration: Some(1_800_000_000),
        })
        .await
        .unwrap();
    assert_eq!(by_message.group.name, "Team");
    server.verify().await;
}

#[tokio::test]
async fn invite_by_code_link_and_join() {
    let server = MockServer::start().await;
    post(
        &server,
        "/groups/inviteinfo",
        json!({"inviteCode": "ABC"}),
        json!({"success": true, "group": {"jid": JID}}),
    )
    .await;
    post(
        &server,
        "/groups/join",
        json!({"link": "https://chat.whatsapp.com/ABC"}),
        json!({"success": true, "groupJid": JID, "jid": "1@lid"}),
    )
    .await;
    post(
        &server,
        "/groups/invitelink",
        json!({"groupJid": JID}),
        json!({"success": true, "link": "https://chat.whatsapp.com/A"}),
    )
    .await;
    post(
        &server,
        "/groups/invitelink/revoke",
        json!({"groupJid": JID}),
        json!({"link": "https://chat.whatsapp.com/B"}),
    )
    .await;

    let g = client(&server).session(NAME).groups();
    g.invite_info(GroupInvite::code("ABC")).await.unwrap();
    let joined = g
        .join(GroupInvite::link("https://chat.whatsapp.com/ABC"))
        .await
        .unwrap();
    assert_eq!(joined.group_jid, JID);
    assert_eq!(
        g.invite_link(JID).await.unwrap().link,
        "https://chat.whatsapp.com/A"
    );
    assert_eq!(
        g.revoke_invite_link(JID).await.unwrap().link,
        "https://chat.whatsapp.com/B"
    );
    server.verify().await;
}

#[tokio::test]
async fn participants_actions_and_per_member_outcome() {
    let server = MockServer::start().await;
    for action in ["add", "remove", "promote", "demote"] {
        post(
            &server,
            "/groups/participants",
            json!({"groupJid": JID, "participants": ["5511"], "action": action}),
            json!({"success": false, "participants": [{"jid": "5511@s.whatsapp.net", "pn": "5511", "success": false, "status": 403}]}),
        )
        .await;
    }
    post(
        &server,
        "/groups/participants/detailed",
        json!({"groupJid": JID}),
        json!({"groupJid": JID, "participants": [
            {"jid": "1@lid", "role": "superadmin", "phoneNumber": "5511@s.whatsapp.net", "lid": "1@lid"},
            {"jid": "2@lid", "role": "participant"},
            {"jid": "3@lid", "role": "guest"}
        ]}),
    )
    .await;

    let g = client(&server).session(NAME).groups();
    let ids = || vec!["5511".to_string()];
    let res = g.add_participants(JID, ids()).await.unwrap();
    assert!(!res.success);
    assert_eq!(res.participants[0].status, Some(403));
    assert_eq!(res.participants[0].pn.as_deref(), Some("5511"));
    g.remove_participants(JID, ids()).await.unwrap();
    g.promote_participants(JID, ids()).await.unwrap();
    g.demote_participants(JID, ids()).await.unwrap();
    let detailed = g.participants_detailed(JID).await.unwrap();
    assert_eq!(detailed.participants[0].role, GroupRole::Superadmin);
    assert_eq!(detailed.participants[1].role, GroupRole::Participant);
    assert_eq!(
        detailed.participants[2].role,
        GroupRole::Unknown("guest".into())
    );
    assert_eq!(
        detailed.participants[0].phone_number.as_deref(),
        Some("5511@s.whatsapp.net")
    );
    server.verify().await;
}

#[tokio::test]
async fn settings_routes_send_the_documented_bodies() {
    let server = MockServer::start().await;
    let ok = json!({"success": true});
    post(
        &server,
        "/groups/leave",
        json!({"groupJid": JID}),
        ok.clone(),
    )
    .await;
    post(
        &server,
        "/groups/name",
        json!({"groupJid": JID, "name": "N"}),
        ok.clone(),
    )
    .await;
    post(
        &server,
        "/groups/topic",
        json!({"groupJid": JID, "topic": "T"}),
        ok.clone(),
    )
    .await;
    post(
        &server,
        "/groups/photo",
        json!({"groupJid": JID, "image": "https://x/p.jpg"}),
        ok.clone(),
    )
    .await;
    post(
        &server,
        "/groups/photo",
        json!({"groupJid": JID, "mediaId": "med_1"}),
        ok.clone(),
    )
    .await;
    post(
        &server,
        "/groups/photo/remove",
        json!({"groupJid": JID}),
        ok.clone(),
    )
    .await;
    post(
        &server,
        "/groups/announce",
        json!({"groupJid": JID, "announce": true}),
        ok.clone(),
    )
    .await;
    post(
        &server,
        "/groups/locked",
        json!({"groupJid": JID, "locked": false}),
        ok.clone(),
    )
    .await;
    post(
        &server,
        "/groups/ephemeral",
        json!({"groupJid": JID, "expiration": 604800}),
        ok.clone(),
    )
    .await;
    post(
        &server,
        "/groups/ephemeral",
        json!({"groupJid": JID, "expiration": 0}),
        ok.clone(),
    )
    .await;
    post(
        &server,
        "/groups/settings/join-approval",
        json!({"groupJid": JID, "enabled": true}),
        ok.clone(),
    )
    .await;
    post(
        &server,
        "/groups/settings/member-add-mode",
        json!({"groupJid": JID, "mode": "admin_add"}),
        ok.clone(),
    )
    .await;
    post(
        &server,
        "/groups/settings/member-add-mode",
        json!({"groupJid": JID, "mode": "all_member_add"}),
        ok.clone(),
    )
    .await;

    let g = client(&server).session(NAME).groups();
    assert_eq!(g.leave(JID).await.unwrap().success, Some(true));
    g.set_name(JID, "N").await.unwrap();
    g.set_topic(JID, "T").await.unwrap();
    g.set_photo(JID, GroupPhoto::Image("https://x/p.jpg".into()))
        .await
        .unwrap();
    g.set_photo(JID, GroupPhoto::MediaId("med_1".into()))
        .await
        .unwrap();
    g.remove_photo(JID).await.unwrap();
    g.set_announce(JID, true).await.unwrap();
    g.set_locked(JID, false).await.unwrap();
    g.set_ephemeral(JID, GroupEphemeral::Days7).await.unwrap();
    g.set_ephemeral(JID, GroupEphemeral::Off).await.unwrap();
    assert!(g.set_join_approval(JID, true).await.unwrap().success);
    g.set_member_add_mode(JID, MemberAddMode::AdminAdd)
        .await
        .unwrap();
    g.set_member_add_mode(JID, MemberAddMode::AllMemberAdd)
        .await
        .unwrap();
    server.verify().await;
}

#[tokio::test]
async fn invites_and_join_requests() {
    let server = MockServer::start().await;
    post(
        &server,
        "/groups/send-invite",
        json!({"groupJid": JID, "numbers": ["5511", "5522"], "description": "come"}),
        json!({"sent": ["5511"], "failed": ["5522"]}),
    )
    .await;
    post(
        &server,
        "/groups/join-requests",
        json!({"groupJid": JID}),
        json!({"requests": [{"jid": "9@lid", "requestedAt": "2026-12-13T10:00:00Z"}]}),
    )
    .await;
    post(
        &server,
        "/groups/join-requests/update",
        json!({"groupJid": JID, "jids": ["9@lid"], "action": "approve"}),
        json!({"updated": [{"jid": "9@lid", "role": "participant"}]}),
    )
    .await;

    let g = client(&server).session(NAME).groups();
    let sent = g
        .send_invite(SendGroupInviteParams {
            group_jid: JID.into(),
            numbers: vec!["5511".into(), "5522".into()],
            description: Some("come".into()),
        })
        .await
        .unwrap();
    assert_eq!(sent.sent, ["5511"]);
    assert_eq!(sent.failed.as_deref(), Some(&["5522".to_string()][..]));
    let requests = g.join_requests(JID).await.unwrap();
    assert_eq!(requests[0].requested_at, "2026-12-13T10:00:00Z");
    let updated = g
        .update_join_requests(UpdateJoinRequestsParams {
            group_jid: JID.into(),
            jids: vec!["9@lid".into()],
            action: JoinRequestAction::Approve,
        })
        .await
        .unwrap();
    assert_eq!(updated[0].role, Some(GroupRole::Participant));
    server.verify().await;
}

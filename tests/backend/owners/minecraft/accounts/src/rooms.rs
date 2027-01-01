// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_network_spi::auth::{Response, TransportError};
use axlauncher_storage::{AccountPaths, DataDir};
use serde_json::{Value, json};
use std::{collections::VecDeque, sync::Mutex};

struct Fake(Mutex<VecDeque<(u16, Value)>>);
impl AuthNetwork for Fake {
    async fn send(&self, request: Request<'_>) -> Result<Response, TransportError> {
        assert!(request.url.starts_with("https://api.natfrp.com/v4/"));
        assert!(request.bearer.is_some());
        if request.url.ends_with("delete") {
            let body = json_body(request.body());
            assert_eq!(
                serde_json::from_str::<Value>(body).unwrap(),
                json!({"ids":"12"})
            );
        }
        let (status, reply) = self.0.lock().unwrap().pop_front().unwrap();
        Ok(Response::new(status, reply.to_string().into_bytes()))
    }
}
fn open(root: &tempfile::TempDir, inputs: Vec<(u16, Value)>) -> Access<Fake> {
    let data = DataDir::isolated(root.path())
        .unwrap()
        .with_isolated_accounts();
    let paths = AccountPaths::for_data(&data).unwrap();
    Access {
        lease: Lease::sakura(&paths).unwrap(),
        user: "42".into(),
        generation: Uuid::new_v4(),
        key: ApiKey::new("sentinel").unwrap(),
        network: Fake(Mutex::new(inputs.into())),
    }
}
#[test]
fn node_selection_obeys_capacity_private_and_required_authentication_flags() {
    let mut node = Node {
        id: 1,
        name: "Node".into(),
        host: "node.natfrp.io".into(),
        vip: 2,
        flag: 4 | 256,
    };
    assert!(node.required() && node.eligible(2));
    assert!(!node.eligible(1));
    for flag in [0, 4 | 64, 4 | 512] {
        node.flag = flag;
        assert!(!node.eligible(2));
    }
}

fn catalog(nodes: Value) -> Vec<(u16, Value)> {
    vec![
        (
            200,
            json!({"id":42,"group":{"level":0},"traffic":[0,1024],"tunnels":1}),
        ),
        (200, json!([])),
        (200, nodes),
    ]
}

#[tokio::test]
async fn automatic_hosting_uses_the_first_current_node_compatible_with_room_protection() {
    let root = tempfile::tempdir().unwrap();
    let mut nodes = json!({
        "1": {"name":"Members","host":"vip.example.org","vip":1,"flag":4},
        "2": {"name":"Protected","host":"protected.example.org","vip":0,"flag":260},
        "3": {"name":"Open","host":"open.example.org","vip":0,"flag":4},
        "4": {"name":"Another","host":"another.example.org","vip":0,"flag":4}
    });
    let access = open(&root, catalog(nodes.clone()));
    let automatic = SakuraNode::Automatic(ConnectionId(Provider::SakuraFrp, access.generation));
    assert_eq!(access.resolve_node(&automatic, true).await.unwrap().id(), 2);
    access
        .network
        .0
        .lock()
        .unwrap()
        .extend(catalog(nodes.clone()));
    assert_eq!(
        access.resolve_node(&automatic, false).await.unwrap().id(),
        3
    );

    nodes["3"]["flag"] = json!(260);
    nodes["4"]["flag"] = json!(260);
    access.network.0.lock().unwrap().extend(catalog(nodes));
    assert_eq!(
        access.resolve_node(&automatic, false).await,
        Err(Error::Restricted)
    );
    assert!(access.network.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn explicit_hosting_rechecks_the_entire_choice_and_never_substitutes_a_node() {
    let root = tempfile::tempdir().unwrap();
    let mut nodes = json!({
        "1": {"name":"Other","host":"first.example.org","vip":0,"flag":4},
        "2": {"name":"Chosen","host":"second.example.org","vip":0,"flag":260}
    });
    let access = open(&root, catalog(nodes.clone()));
    let chosen = SakuraNode::Explicit(access.options().await.unwrap().pop().unwrap());
    assert_eq!(
        access.resolve_node(&chosen, false).await,
        Err(Error::Restricted)
    );
    access
        .network
        .0
        .lock()
        .unwrap()
        .extend(catalog(nodes.clone()));
    assert_eq!(access.resolve_node(&chosen, true).await.unwrap().id(), 2);

    nodes["2"]["host"] = json!("changed.example.org");
    access.network.0.lock().unwrap().extend(catalog(nodes));
    assert_eq!(
        access.resolve_node(&chosen, true).await,
        Err(Error::Changed)
    );
}

#[tokio::test]
async fn changing_grants_rejects_both_host_choices_before_any_new_request() {
    let root = tempfile::tempdir().unwrap();
    let mut access = open(
        &root,
        catalog(json!({
            "2": {"name":"Chosen","host":"second.example.org","vip":0,"flag":4}
        })),
    );
    let chosen = access.options().await.unwrap().pop().unwrap();
    let automatic = SakuraNode::Automatic(chosen.connection());
    access.generation = Uuid::new_v4();
    let shimu = SakuraNode::Automatic(ConnectionId(Provider::Shimu, access.generation));
    for selection in [automatic, SakuraNode::Explicit(chosen), shimu] {
        assert_eq!(
            access.resolve_node(&selection, true).await,
            Err(Error::Restricted)
        );
    }
    assert!(access.pending().unwrap().is_none());
}

#[tokio::test]
async fn automatic_hosting_stops_if_the_service_reports_a_different_user() {
    let root = tempfile::tempdir().unwrap();
    let access = open(&root, vec![(200, json!({"id":43}))]);
    let automatic = SakuraNode::Automatic(ConnectionId(Provider::SakuraFrp, access.generation));
    assert_eq!(
        access.resolve_node(&automatic, true).await,
        Err(Error::Login)
    );
    assert!(access.pending().unwrap().is_none());
}

#[tokio::test]
async fn the_authenticated_catalog_accepts_current_domains_and_ignores_empty_hosts() {
    let root = tempfile::tempdir().unwrap();
    let entries = json!({
        "1": {"name":"Unavailable","host":"","vip":0,"flag":4},
        "5": {"name":"Demo","host":"frp-act.com","vip":0,"flag":260},
        "6": {"name":"Private","host":"other.example.org","vip":0,"flag":68},
        "7": {"name":"Members","host":"vip.example.org","vip":1,"flag":4}
    });
    let access = open(&root, catalog(entries));
    let choices = access.options().await.unwrap();
    assert_eq!(choices.len(), 1);
    assert_eq!(
        choices[0].connection(),
        ConnectionId(Provider::SakuraFrp, access.generation)
    );
    let node = &choices[0];
    assert_eq!(node.id(), 5);
    assert_eq!(node.host(), "frp-act.com");
    assert!(node.requires_password());
}

#[tokio::test]
async fn no_usable_nodes_is_distinct_from_a_restricted_account() {
    for nodes in [
        json!({}),
        json!({"5": {"name":"Offline","host":"frp-act.com","vip":0,"flag":516}}),
    ] {
        let root = tempfile::tempdir().unwrap();
        let access = open(&root, catalog(nodes));
        assert!(matches!(access.options().await, Err(Error::NoNodes)));
    }
    let root = tempfile::tempdir().unwrap();
    let access = open(&root, vec![(200, json!({"id":42,"ban":{}}))]);
    assert!(matches!(access.options().await, Err(Error::Restricted)));
}

#[test]
fn a_catalog_entry_cannot_supply_an_ip_or_override_the_assigned_port() {
    for host in [
        "127.0.0.1",
        "[::1]",
        "localhost",
        "example.123",
        "user@frp-act.com",
        "frp-act.com:123",
        "frp-act.com/path",
        "frp..com",
        "-node.example",
        "node-.example",
        &format!("{}.example", "x".repeat(64)),
    ] {
        let node = Node {
            id: 5,
            name: "Demo".into(),
            host: host.into(),
            vip: 0,
            flag: 4,
        };
        assert!(!node.eligible(0), "{host}");
    }
}

#[tokio::test]
async fn a_wrapped_login_failure_does_not_clear_an_uncertain_create() {
    let root = tempfile::tempdir().unwrap();
    let denied = (500, json!({"code":401,"msg":"sentinel"}));
    let access = open(&root, vec![denied.clone(), (200, json!([])), denied]);
    assert!(matches!(access.options().await, Err(Error::Login)));
    let mut intent = Intent::new("42".into(), 5, 12345, true);
    assert_eq!(
        access.create(&mut intent, "", || Ok(())).await,
        Err(Error::Login)
    );
    let journal = access.lease.read().unwrap().unwrap();
    assert!(!std::str::from_utf8(&journal).unwrap().contains("sentinel"));
    assert!(access.pending().unwrap().is_some());
}

#[tokio::test]
async fn a_rejected_create_leaves_no_tunnel_to_reconcile() {
    for status in [400, 401, 403, 422] {
        let root = tempfile::tempdir().unwrap();
        let access = open(&root, vec![(200, json!([])), (status, json!({}))]);
        let mut intent = Intent::new("42".into(), 5, 12345, true);
        assert!(access.create(&mut intent, "", || Ok(())).await.is_err());
        assert!(access.pending().unwrap().is_none());
    }
}

#[tokio::test]
async fn a_lost_create_reply_persists_only_non_secret_ownership_evidence() {
    let root = tempfile::tempdir().unwrap();
    let access = open(&root, vec![(200, json!([])), (500, json!({}))]);
    let mut intent = Intent::new("42".into(), 5, 12345, true);
    assert!(
        access
            .create(&mut intent, "auth_pass = temporary-secret", || Ok(()))
            .await
            .is_err()
    );
    let raw = access.lease.read().unwrap().unwrap();
    let data = std::str::from_utf8(&raw).unwrap();
    assert!(!data.contains("sentinel") && !data.contains("temporary-secret"));
    drop(access);
    let reopened = open(&root, vec![(200, json!({"id":42})), (200, json!([]))]);
    assert_eq!(reopened.recover().await, Err(Error::Cleanup));
    assert!(reopened.pending().unwrap().is_some());
    confirm_absence(&reopened).await;
}

async fn confirm_absence(access: &Access<Fake>) {
    let empty = [(200, json!({"id":42})), (200, json!([]))];
    access.network.0.lock().unwrap().extend(empty.clone());
    assert_eq!(
        access.reconcile_tunnel(Recovery::Retry).await,
        Err(Error::Cleanup)
    );
    let mut saved: Value = serde_json::from_slice(&access.lease.read().unwrap().unwrap()).unwrap();
    assert!(saved["absent_since"].is_number());
    saved["absent_since"] = json!(1);
    access
        .lease
        .save(&serde_json::to_vec(&saved).unwrap())
        .unwrap();
    access.network.0.lock().unwrap().extend(empty.clone());
    assert_eq!(access.recover().await, Err(Error::Cleanup));
    access
        .network
        .0
        .lock()
        .unwrap()
        .extend([(200, json!({"id":42})), (500, json!({}))]);
    assert_eq!(
        access.reconcile_tunnel(Recovery::Retry).await,
        Err(Error::Unavailable)
    );
    assert!(access.pending().unwrap().is_some());
    access.network.0.lock().unwrap().extend(empty);
    access.reconcile_tunnel(Recovery::Retry).await.unwrap();
    assert!(access.pending().unwrap().is_none());
}

#[tokio::test]
async fn only_a_unique_matching_tunnel_is_deleted() {
    let root = tempfile::tempdir().unwrap();
    let access = open(&root, vec![(200, json!([])), (500, json!({}))]);
    let mut intent = Intent::new("42".into(), 5, 12345, false);
    assert!(
        access
            .create(&mut intent, "minecraft_detect = disabled", || Ok(()))
            .await
            .is_err()
    );
    let data: Value = serde_json::from_slice(&access.lease.read().unwrap().unwrap()).unwrap();
    let attempt = data["attempt"].as_str().unwrap().replace('-', "");
    let marker = data["marker"].as_str().unwrap().replace('-', "");
    let own = json!({"id":12,"name":format!("axl{}",&attempt[..12]),"note":format!("axolotl-{marker}"),"node":5,"local_port":12345,"local_ip":"127.0.0.1","type":"tcp","status":0,"online":false});
    let mut other = own.clone();
    other["id"] = json!(19);
    other["note"] = json!("someone else");
    let identity = (200, json!({"id":42}));
    access
        .network
        .0
        .lock()
        .unwrap()
        .extend([identity.clone(), (200, json!([own, other]))]);
    assert_eq!(access.recover().await, Err(Error::Changed));
    other["name"] = json!("other");
    access.network.0.lock().unwrap().extend([
        identity.clone(),
        (200, json!([own])),
        (200, json!({"deleted":[12],"failed":[12]})),
        identity.clone(),
        (200, json!([])),
    ]);
    assert_eq!(access.recover().await, Err(Error::Cleanup));
    assert_eq!(access.recover().await, Err(Error::Cleanup));
    assert!(access.pending().unwrap().is_some());
    let pending = access.lease.read().unwrap().unwrap();
    confirm_absence(&access).await;
    access.lease.save(&pending).unwrap();
    access.network.0.lock().unwrap().extend([
        identity,
        (200, json!([other, own])),
        (200, json!({"deleted":[12],"failed":[]})),
        (200, json!([other])),
    ]);
    access.recover().await.unwrap();
    assert!(access.pending().unwrap().is_none());
}

fn json_body(body: Option<&Body>) -> &str {
    let Some(Body::Json(json)) = body else {
        panic!()
    };
    json
}

#[tokio::test]
async fn losing_the_game_before_create_aborts_with_no_intent_or_post() {
    let root = tempfile::tempdir().unwrap();
    let access = open(&root, vec![(200, json!([]))]);
    let mut intent = Intent::new("42".into(), 5, 12345, true);
    assert_eq!(
        access.create(&mut intent, "", || Err(Error::Target)).await,
        Err(Error::Target)
    );
    assert!(access.pending().unwrap().is_none());
}

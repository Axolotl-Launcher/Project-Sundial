// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::external::*;

const KEY: &str = "sentinel-credential-123";
const USER: &str = r#"{"id":123,"name":"First","token":"sentinel-credential-123"}"#;
const OTHER: &str = r#"{"id":456,"name":"Second","ban":{"reason":"frozen"}}"#;

struct Fixture(u16, &'static str);

impl AuthNetwork for Fixture {
    async fn send(&self, request: Request<'_>) -> Result<Response, TransportError> {
        assert_eq!(request.url, "https://api.natfrp.com/v4/user/info");
        assert!(request.bearer.is_some());
        assert!(request.body().is_none());
        assert!(request.timeout().unwrap() <= Duration::from_secs(15));
        assert_eq!(request.response_limit(), Some(65536));
        assert!(!request.is_minecraft_service());
        assert_ne!(self.0, 0, "unexpected network request");
        Ok(Response::new(self.0, self.1.as_bytes().to_vec()))
    }
}

type Service<'a> = AccountService<&'a CredentialMemory>;

fn open<'a>(root: &TempRoot, store: &'a CredentialMemory) -> Service<'a> {
    let data = DataDir::isolated(root.path())
        .unwrap()
        .with_isolated_accounts();
    AccountService::new(data, store).unwrap()
}

async fn apply(service: &Service<'_>, command: Command) -> Outcome {
    service
        .external(command, &Fixture(0, ""), &SignInCommit::default())
        .await
        .unwrap()
        .0
}

async fn current(service: &Service<'_>) -> Connection {
    let Outcome::Connections([first, second]) = apply(service, Command::List).await else {
        panic!()
    };
    assert_eq!(second.status, Status::Disconnected);
    first
}

async fn start(service: &Service<'_>) -> AttemptId {
    let Outcome::Key(id) = apply(service, Command::Begin(Provider::SakuraFrp)).await else {
        panic!()
    };
    id
}

async fn verify_key(service: &Service<'_>, other: bool) -> AttemptId {
    let id = start(service).await;
    let (result, changed) = service
        .external(
            Command::Submit(id, KEY.into()),
            &Fixture(200, if other { OTHER } else { USER }),
            &SignInCommit::default(),
        )
        .await
        .unwrap();
    assert!(!changed);
    assert!(!format!("{result:?}").contains(KEY));
    assert!(matches!(result,Outcome::Review{restricted,..} if restricted==other));
    id
}

async fn connect(service: &Service<'_>) -> ConnectionId {
    let id = verify_key(service, false).await;
    assert_eq!(
        apply(service, Command::Confirm(id)).await,
        Outcome::Finished {
            cleanup_pending: false
        }
    );
    current(service).await.id.unwrap()
}

#[tokio::test]
async fn credentials_stay_private_and_disconnect_leaves_the_player_alone() {
    let root = TempRoot::new();
    let store = CredentialMemory::default();
    let service = open(&root, &store);
    let (player, _) = service.add_offline("First", None).unwrap();
    let id = connect(&service).await;
    let bytes = std::fs::read_to_string(service.file.paths.document()).unwrap();
    assert!(!bytes.contains(KEY));
    assert!(!bytes.contains("token"));
    assert_eq!(store.values.lock().unwrap().len(), 1);
    let reopened = open(&root, &store);
    assert_eq!(current(&reopened).await.name.as_deref(), Some("First"));
    apply(&reopened, Command::Disconnect(id)).await;
    assert_eq!(current(&service).await.status, Status::Disconnected);
    assert_eq!(
        service.snapshot().await.unwrap().selected_key(),
        Some(player)
    );
    assert!(store.values.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_locked_keyring_requires_explicit_consent_and_keeps_the_saved_key() {
    let root = TempRoot::new();
    let store = CredentialMemory::default();
    let service = open(&root, &store);
    let saved = connect(&service).await;
    store.fail_write.store(true, Ordering::Relaxed);
    let attempt = verify_key(&service, true).await;
    assert_eq!(
        apply(&service, Command::Confirm(attempt)).await,
        Outcome::OfferTemporary(attempt)
    );
    assert_eq!(current(&service).await.id, Some(saved));
    apply(&service, Command::Temporary(attempt)).await;
    let temporary = current(&service).await;
    assert_eq!(temporary.status, Status::Restricted);
    assert!(temporary.temporary);
    assert_eq!(current(&open(&root, &store)).await.id, Some(saved));
    apply(&service, Command::Disconnect(temporary.id.unwrap())).await;
    assert_eq!(current(&service).await.id, Some(saved));
}

#[tokio::test]
async fn a_failed_check_retains_the_identity_but_definitive_rejection_expires_it() {
    let root = TempRoot::new();
    let store = CredentialMemory::default();
    let service = open(&root, &store);
    let id = connect(&service).await;
    for fixture in [
        Fixture(500, KEY),
        Fixture(500, "[401]"),
        Fixture(500, r#"{"code":503,"msg":"401"}"#),
        Fixture(500, r#"{"code":"401"}"#),
        Fixture(503, r#"{"code":401}"#),
        Fixture(302, ""),
        Fixture(200, "{}"),
    ] {
        assert_eq!(
            service
                .external(Command::Check(id), &fixture, &SignInCommit::default())
                .await,
            Err(Failure::Unavailable)
        );
        assert_eq!(current(&service).await.status, Status::Connected);
    }
    service
        .external(
            Command::Check(id),
            &Fixture(401, ""),
            &SignInCommit::default(),
        )
        .await
        .unwrap();
    assert_eq!(current(&service).await.status, Status::Expired);
    assert_eq!(current(&service).await.name.as_deref(), Some("First"));
}

#[tokio::test]
async fn sakura_reports_an_expired_key_in_an_http_500_response() {
    let root = TempRoot::new();
    let store = CredentialMemory::default();
    let service = open(&root, &store);
    let denied = Fixture(500, r#"{"code":401,"msg":"sentinel-credential-123"}"#);
    let attempt = start(&service).await;
    assert_eq!(
        service
            .external(
                Command::Submit(attempt, KEY.into()),
                &denied,
                &SignInCommit::default()
            )
            .await,
        Err(Failure::InvalidKey)
    );
    let id = connect(&service).await;
    service
        .external(Command::Check(id), &denied, &SignInCommit::default())
        .await
        .unwrap();
    assert_eq!(current(&service).await.status, Status::Expired);
}

#[tokio::test]
async fn cancellation_during_storage_and_late_confirmations_do_not_replace_an_identity() {
    let root = TempRoot::new();
    let store = CredentialMemory::default();
    let service = open(&root, &store);
    let original = connect(&service).await;
    let id = verify_key(&service, true).await;
    let cancel = SignInCommit::default();
    *store.cancel_during_write.lock().unwrap() = Some(cancel.clone());
    assert_eq!(
        service
            .external(Command::Confirm(id), &Fixture(0, ""), &cancel)
            .await
            .unwrap(),
        (Outcome::Cancelled, false)
    );
    assert_eq!(current(&service).await.id, Some(original));
    *store.cancel_during_write.lock().unwrap() = None;
    let id = verify_key(&service, true).await;
    let other = open(&root, &store);
    apply(&other, Command::Disconnect(original)).await;
    assert_eq!(
        service
            .external(
                Command::Confirm(id),
                &Fixture(0, ""),
                &SignInCommit::default()
            )
            .await,
        Err(Failure::Changed)
    );
    assert!(store.values.lock().unwrap().is_empty());
}

#[tokio::test]
async fn invalid_keys_are_rejected_before_network_or_storage() {
    let root = TempRoot::new();
    let store = CredentialMemory::default();
    let service = open(&root, &store);
    let id = start(&service).await;
    for invalid in ["", "  ", "one\r\nX: extra", "二"] {
        assert_eq!(
            service
                .external(
                    Command::Submit(id, invalid.into()),
                    &Fixture(0, ""),
                    &SignInCommit::default()
                )
                .await,
            Err(Failure::InvalidKey)
        );
    }
    assert!(!service.file.paths.document().exists());
}

#[tokio::test]
async fn sign_out_reports_deferred_credential_removal() {
    let root = TempRoot::new();
    let store = CredentialMemory::default();
    let service = open(&root, &store);
    let id = connect(&service).await;
    store.fail_remove.store(true, Ordering::Relaxed);
    assert_eq!(
        apply(&service, Command::Disconnect(id)).await,
        Outcome::Finished {
            cleanup_pending: true
        }
    );
    assert_eq!(current(&service).await.status, Status::Disconnected);
    store.fail_remove.store(false, Ordering::Relaxed);
    service.snapshot().await.unwrap();
    assert!(store.values.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_corrupt_grant_is_not_exposed_or_silently_reset() {
    let root = TempRoot::new();
    let store = CredentialMemory::default();
    let service = open(&root, &store);
    connect(&service).await;
    let file = service.file.paths.document();
    let mut data: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    data["external"]["sakurafrp"]["generation"] = serde_json::json!(Uuid::nil());
    let invalid = serde_json::to_vec(&data).unwrap();
    std::fs::write(&file, &invalid).unwrap();
    let result = service
        .external(Command::List, &Fixture(0, ""), &SignInCommit::default())
        .await;
    assert_eq!(result, Err(Failure::Storage));
    assert_eq!(std::fs::read(file).unwrap(), invalid);
    assert_eq!(store.values.lock().unwrap().len(), 1);
}

#[path = "external/shimu.rs"]
mod shimu_tests;

#[tokio::test]
async fn pending_cleanup_keeps_the_original_grant_available_for_recovery() {
    let root = TempRoot::new();
    let store = CredentialMemory::default();
    let service = open(&root, &store);
    let id = connect(&service).await;
    let replacement = verify_key(&service, true).await;
    store.fail_write.store(true, Ordering::Relaxed);
    assert_eq!(
        apply(&service, Command::Confirm(replacement)).await,
        Outcome::OfferTemporary(replacement)
    );
    store.fail_write.store(false, Ordering::Relaxed);
    let lease = axlauncher_storage::rooms::Lease::sakura(&service.file.paths).unwrap();
    let pending = serde_json::json!({
        "user": "123", "attempt": Uuid::new_v4(), "marker": Uuid::new_v4(),
        "node": 5, "port": 12345, "protected": true, "phase": "Creating", "created": 1
    });
    lease.save(&serde_json::to_vec(&pending).unwrap()).unwrap();
    drop(lease);
    for command in [
        Command::Temporary(replacement),
        Command::Confirm(replacement),
        Command::Disconnect(id),
    ] {
        let result = service
            .external(command, &Fixture(0, ""), &SignInCommit::default())
            .await;
        assert_eq!(result, Err(Failure::Cleanup));
        assert_eq!(current(&service).await.id, Some(id));
    }
    assert_ne!(connect(&service).await, id);
    assert!(axlauncher_storage::rooms::Lease::pending(&service.file.paths).unwrap());
}

#[tokio::test]
async fn a_live_tunnel_blocks_account_replacement_and_disconnect_across_instances() {
    let root = TempRoot::new();
    let store = CredentialMemory::default();
    let service = open(&root, &store);
    let id = connect(&service).await;
    let other = open(&root, &store);
    let replacement = verify_key(&other, true).await;
    let lease = axlauncher_storage::rooms::Lease::sakura(&service.file.paths).unwrap();
    for command in [Command::Confirm(replacement), Command::Disconnect(id)] {
        let result = other
            .external(command, &Fixture(0, ""), &SignInCommit::default())
            .await;
        assert!(matches!(result, Err(Failure::Hosting)));
    }
    assert_eq!(current(&other).await.id, Some(id));
    drop(lease);
    apply(&other, Command::Disconnect(id)).await;
    assert_eq!(current(&service).await.status, Status::Disconnected);
}

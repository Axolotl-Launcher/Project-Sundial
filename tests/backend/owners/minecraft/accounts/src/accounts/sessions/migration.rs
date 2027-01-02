// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::model::Server;
use serde_json::{Value, json};
use std::fs;

pub(super) fn legacy_document(schema: u32) -> (Value, AccountId, Uuid) {
    let selected = AccountId::Microsoft(Uuid::parse_str(UUID).unwrap());
    let credential = Uuid::new_v4();
    let server = Server::new(
        "https://example.test/api/yggdrasil".into(),
        "Example".into(),
    );
    let third_party = yggdrasil::account_id(&server, Uuid::new_v4());
    let accounts = json!([
        { "id": { "kind": "offline", "uuid": Uuid::new_v4() }, "name": "Local" },
        { "id": selected, "name": "Online", "credential": credential, "profile_note": 1 },
        { "id": third_party, "name": "ThirdParty", "server": server, "credential": Uuid::new_v4() }
    ]);
    (
        json!({
            "schema_version": schema,
            "accounts": accounts,
            "selected": selected,
            "unrelated": {"keep": true}
        }),
        selected,
        credential,
    )
}

#[tokio::test]
async fn flat_schemas_import_once_survive_restart_and_leave_the_old_key_available() {
    for schema in 1..=3 {
        let root = TempRoot::new();
        let data = DataDir::isolated(root.path())
            .unwrap()
            .with_isolated_accounts();
        let file = path(&data);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        let (fixture, id, old) = legacy_document(schema);
        let bytes = serde_json::to_vec(&fixture).unwrap();
        fs::write(&file, &bytes).unwrap();
        let store = CredentialMemory::default();
        (&store).write(&old.to_string(), "test-refresh").unwrap();
        let service = AccountService::new(data.clone(), &store).unwrap();
        let snapshot = service.snapshot().await.unwrap();
        assert_eq!(snapshot.iter().len(), 3);
        let selected = snapshot.selected_key().unwrap();
        assert_eq!(selected.id(), id);
        assert_eq!(snapshot.persistence(selected), Some(Persistence::Saved));
        let document = fs::read_to_string(&file).unwrap();
        assert!(document.contains("profile_note"));
        assert!(!document.contains("test-refresh"));
        assert!(!document.contains(&old.to_string()));
        let backup = file.with_file_name("accounts.pre-v5.json");
        assert_eq!(fs::read(&backup).unwrap(), bytes);
        service.remove(selected).await.unwrap();
        let reopened = AccountService::new(data, &store).unwrap();
        assert!(!reopened.import(&backup).unwrap());
        assert_eq!(reopened.snapshot().await.unwrap().iter().len(), 2);
        assert!((&store).read(&old.to_string()).unwrap().is_some());
    }
}

#[tokio::test]
async fn explicit_import_preserves_selection_and_never_reads_foreign_secrets() {
    let root = TempRoot::new();
    let data = DataDir::isolated(root.path())
        .unwrap()
        .with_isolated_accounts();
    let store = CredentialMemory::default();
    let service = AccountService::new(data, &store).unwrap();
    let (current, _) = service.add_offline("LocalUser", None).unwrap();
    let (input, _, _) = legacy_document(3);
    let source = root.path().join("other.json");
    fs::write(&source, serde_json::to_vec(&input).unwrap()).unwrap();
    store.fail_read.store(true, Ordering::Relaxed);
    assert!(service.import(&source).unwrap());
    let snapshot = service.snapshot().await.unwrap();
    assert_eq!(snapshot.selected_key(), Some(current));
    assert!(
        snapshot
            .iter()
            .filter(|a| a.id().is_online())
            .all(|a| snapshot.persistence(a.key()) == Some(Persistence::SignInRequired))
    );
    assert!(!service.import(&source).unwrap());
}

#[tokio::test]
async fn importing_a_saved_player_updates_metadata_without_replacing_local_credentials() {
    let root = TempRoot::new();
    let store = CredentialMemory::default();
    let service = AccountService::new(fixture_store(&root), &store).unwrap();
    service.remember(verify().await, None).await.unwrap();
    let key = service.snapshot().await.unwrap().selected_key().unwrap();
    let credential = service.file.read().unwrap().find(key).unwrap().credential;
    let (mut input, id, _) = legacy_document(3);
    assert_eq!(key.id(), id);
    input["accounts"][0]["id"] = json!(AccountId::Offline(id.uuid()));
    let source = root.path().join("other.json");
    fs::write(&source, serde_json::to_vec(&input).unwrap()).unwrap();
    assert!(service.import(&source).unwrap());
    let snapshot = service.snapshot().await.unwrap();
    assert_eq!(snapshot.iter().len(), 3);
    assert_eq!(snapshot.selected_key(), Some(key));
    assert_eq!(snapshot.selected().unwrap().name(), "Online");
    assert_eq!(snapshot.persistence(key), Some(Persistence::Saved));
    assert_eq!(
        service.file.read().unwrap().find(key).unwrap().credential,
        credential
    );
}

#[tokio::test]
async fn interruption_before_publication_keeps_original_and_recovers_staging() {
    let root = TempRoot::new();
    let data = DataDir::isolated(root.path())
        .unwrap()
        .with_isolated_accounts();
    let file = path(&data);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let (input, _, old) = legacy_document(3);
    let bytes = serde_json::to_vec(&input).unwrap();
    fs::write(&file, &bytes).unwrap();
    let store = CredentialMemory::default();
    (&store).write(&old.to_string(), "original").unwrap();
    store.fail_write.store(true, Ordering::Relaxed);
    assert!(AccountService::new(data.clone(), &store).is_err());
    assert_eq!(fs::read(&file).unwrap(), bytes);
    store.fail_write.store(false, Ordering::Relaxed);
    for _ in 0..2 {
        let service = AccountService::new(data.clone(), &store).unwrap();
        assert_eq!(service.snapshot().await.unwrap().iter().len(), 3);
        assert_eq!(store.values.lock().unwrap().len(), 2);
        assert!(!service.file.paths.journal().exists());
    }
}

#[tokio::test]
async fn same_user_shares_players_across_modes_but_a_different_user_does_not() {
    let root = TempRoot::new();
    let store = CredentialMemory::default();
    let open = |mode, user: &str| {
        let dir = root.path().join("portable");
        let data = DataDir::from_resolved_roots(mode, dir.clone(), dir.clone(), dir.clone(), dir)
            .unwrap()
            .with_account_home(root.path().join(user))
            .unwrap();
        AccountService::new(data, &store).unwrap()
    };
    use axlauncher_storage::RunMode::*;
    let (saved, _) = open(Installed, "one").add_offline("Player", None).unwrap();
    for mode in [Portable, Isolated, Installed] {
        assert_eq!(
            open(mode, "one").snapshot().await.unwrap().selected_key(),
            Some(saved)
        );
        assert!(
            open(mode, "two")
                .snapshot()
                .await
                .unwrap()
                .selected()
                .is_none()
        );
    }
    assert!(!root.path().join("portable/settings/accounts.json").exists());
}

#[tokio::test]
async fn two_handles_cannot_publish_a_stale_replacement_or_resurrect_a_player() {
    let root = TempRoot::new();
    let data = DataDir::isolated(root.path())
        .unwrap()
        .with_isolated_accounts();
    let store = CredentialMemory::default();
    let first = AccountService::new(data.clone(), &store).unwrap();
    let second = AccountService::new(data, &store).unwrap();
    first.remember(verify().await, None).await.unwrap();
    let key = first.snapshot().await.unwrap().selected_key().unwrap();
    let expected = Some((key, first.generation(key).unwrap()));
    second.remember(verify().await, expected).await.unwrap();
    assert!(matches!(
        first.remember(verify().await, expected).await,
        Err(AccountError::SelectionChanged)
    ));
    second.remove(key).await.unwrap();
    assert!(first.remember(verify().await, expected).await.is_err());
    assert!(first.snapshot().await.unwrap().selected().is_none());
}

#[tokio::test]
async fn schema_four_preserves_distinct_records_for_one_game_uuid_and_ignores_other_users() {
    let root = TempRoot::new();
    let data = DataDir::isolated(root.path())
        .unwrap()
        .with_isolated_accounts();
    let store = CredentialMemory::default();
    let service = AccountService::new(data, &store).unwrap();
    let id = AccountId::Microsoft(Uuid::new_v4());
    let group = Uuid::new_v4();
    let (left, right) = (Uuid::new_v4(), Uuid::new_v4());
    for key in [left, right] {
        (&store)
            .write(&format!("me:{key}"), &key.to_string())
            .unwrap();
    }
    let first = json!({"id":id, "name":"Same","credential":{"key":left}});
    let second = json!({"id":id, "name":"Same","credential":{"key":right}});
    let document = json!({"schema_version":4,"device_roots":{
        "stranger":{"unreadable":true},
        "me":{"selected_launcher":group, "launcher_accounts":[
            {"id":Uuid::new_v4(),"mc_accounts":[second,first],"selected":id},
            {"id":group,"mc_accounts":[first],"selected":null}]}
    }});
    let bytes = serde_json::to_vec(&document).unwrap();
    let mut tx = service.file.lock().unwrap();
    assert!(matches!(
        service
            .file
            .merge(&mut tx.root, &bytes, None, true, true, &&store),
        Err(AccountError::Ownership)
    ));
    service
        .file
        .merge(&mut tx.root, &bytes, Some("me".into()), true, true, &&store)
        .unwrap();
    let players = &tx.root.minecraft.accounts;
    assert_eq!(players.len(), 2);
    assert!(tx.root.selected().is_none());
    assert_ne!(players[0].key(), players[1].key());
    assert_eq!(players[0].id, players[1].id);
    for (player, old) in players.iter().zip([left, right]) {
        assert_eq!(
            (&store).read(&player.credential.unwrap().name()).unwrap(),
            Some(old.to_string())
        );
    }
}

pub(super) fn fixture_store(root: &TempRoot) -> DataDir {
    DataDir::isolated(root.path())
        .unwrap()
        .with_isolated_accounts()
}

pub(super) fn seed_file(data: &DataDir, bytes: &[u8]) {
    let file = path(data);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, bytes).unwrap();
}

#[test]
fn future_versions_are_not_replaced_or_backed_up_as_old_data() {
    let root = TempRoot::new();
    let data = fixture_store(&root);
    let bytes = br#"{"schema_version":6}"#;
    seed_file(&data, bytes);
    let store = CredentialMemory::default();
    assert!(matches!(
        AccountService::new(data.clone(), &store),
        Err(AccountError::UnsupportedSchema(6))
    ));
    assert_eq!(fs::read(path(&data)).unwrap(), bytes);
    assert!(!path(&data).with_file_name("accounts.pre-v5.json").exists());
}

#[test]
fn an_unreadable_document_is_not_reset() {
    let root = TempRoot::new();
    let data = fixture_store(&root);
    seed_file(&data, b"{");
    let store = CredentialMemory::default();
    assert!(matches!(
        AccountService::new(data.clone(), &store),
        Err(AccountError::Decode)
    ));
    assert_eq!(fs::read(path(&data)).unwrap(), b"{");
}

#[test]
fn stale_flat_selection_and_offline_credentials_do_not_block_other_players() {
    let root = TempRoot::new();
    let data = fixture_store(&root);
    let (mut input, _, _) = legacy_document(2);
    input["selected"] = json!(AccountId::Microsoft(Uuid::new_v4()));
    let unrelated = Uuid::new_v4().to_string();
    input["accounts"][0]["credential"] = json!(unrelated);
    let bytes = serde_json::to_vec(&input).unwrap();
    seed_file(&data, &bytes);
    let store = CredentialMemory::default();
    (&store).write(&unrelated, "untouched").unwrap();
    let service = AccountService::new(data.clone(), &store).unwrap();
    assert!(service.notice().is_some());
    let root = service.file.read().unwrap();
    assert!(root.selected().is_none());
    assert_eq!(root.minecraft.accounts.len(), 3);
    assert!(root.minecraft.accounts[0].credential.is_none());
    assert_eq!(
        fs::read(path(&data).with_file_name("accounts.pre-v5.json")).unwrap(),
        bytes
    );
    assert_eq!(store.values.lock().unwrap().len(), 1);
    let reopened = AccountService::new(data, &store).unwrap();
    assert!(reopened.notice().is_none());
    assert_eq!(reopened.file.read().unwrap().minecraft.accounts.len(), 3);
}

#[test]
fn an_existing_different_backup_is_never_overwritten() {
    let root = TempRoot::new();
    let data = fixture_store(&root);
    let (input, _, _) = legacy_document(1);
    seed_file(&data, &serde_json::to_vec(&input).unwrap());
    let backup = path(&data).with_file_name("accounts.pre-v5.json");
    fs::write(&backup, b"another backup").unwrap();
    let store = CredentialMemory::default();
    assert!(AccountService::new(data, &store).is_err());
    assert_eq!(fs::read(backup).unwrap(), b"another backup");
}

#[test]
fn portable_sources_require_a_user_initiated_import() {
    let root = TempRoot::new();
    let portable = fixture_store(&root);
    let user = portable
        .clone()
        .with_account_home(root.path().join("user"))
        .unwrap();
    let (input, _, _) = legacy_document(3);
    let bytes = serde_json::to_vec(&input).unwrap();
    seed_file(&portable, &bytes);
    let store = CredentialMemory::default();
    let service = AccountService::new(user, &store).unwrap();
    assert!(service.notice().is_some());
    assert!(service.file.read().unwrap().minecraft.accounts.is_empty());
    assert!(service.import(&path(&portable)).unwrap());
    assert_eq!(fs::read(path(&portable)).unwrap(), bytes);
}

#[test]
fn recovery_after_publication_keeps_live_keys_and_removes_only_unused_staging() {
    let root = TempRoot::new();
    let data = fixture_store(&root);
    let (input, _, old) = legacy_document(1);
    seed_file(&data, &serde_json::to_vec(&input).unwrap());
    let store = CredentialMemory::default();
    (&store).write(&old.to_string(), "secret").unwrap();
    let service = AccountService::new(data.clone(), &store).unwrap();
    let live = service.file.read().unwrap().credentials().next().unwrap();
    let unused = CredentialRef::new();
    unused.save(&&store, "temporary").unwrap();
    fs::write(
        service.file.paths.journal(),
        serde_json::to_vec(&[live, unused]).unwrap(),
    )
    .unwrap();
    for _ in 0..2 {
        AccountService::new(data.clone(), &store).unwrap();
        assert!((&store).read(&unused.name()).unwrap().is_none());
        assert!((&store).read(&live.name()).unwrap().is_some());
    }
}

#[test]
fn legacy_extra_fields_cannot_override_record_ids_or_leak_tokens() {
    let root = TempRoot::new();
    let data = fixture_store(&root);
    let (mut input, _, _) = legacy_document(1);
    input["accounts"][0]["record_id"] = json!(Uuid::nil());
    input["accounts"][0]["extra"] = json!({"nested":[{"access_token":"sentinel"}]});
    seed_file(&data, &serde_json::to_vec(&input).unwrap());
    let store = CredentialMemory::default();
    let service = AccountService::new(data.clone(), &store).unwrap();
    assert!(
        !service.file.read().unwrap().minecraft.accounts[0]
            .record_id
            .is_nil()
    );
    assert!(
        !fs::read_to_string(path(&data))
            .unwrap()
            .contains("sentinel")
    );
}

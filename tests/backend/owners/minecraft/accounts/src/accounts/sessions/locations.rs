// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::fs;

#[tokio::test]
async fn portable_sources_require_a_user_initiated_import() {
    let root = TempRoot::new();
    let portable = fixture_store(&root);
    let user = portable
        .clone()
        .with_account_home(root.path().join("user"))
        .unwrap();
    let (input, id, _) = legacy_document(3);
    let bytes = serde_json::to_vec(&input).unwrap();
    seed_file(&portable, &bytes);
    let store = CredentialMemory::default();
    let previous = root.path().join("settings/accounts.json");
    fs::create_dir_all(previous.parent().unwrap()).unwrap();
    let service = AccountService::new(user.clone(), &store).unwrap();
    assert!(service.notice().is_some());
    assert!(service.file.read().unwrap().minecraft.accounts.is_empty());
    assert_eq!(fs::read(path(&portable)).unwrap(), bytes);
    fs::rename(path(&portable), &previous).unwrap();
    let service = AccountService::new(user, &store).unwrap();
    assert!(service.notice().is_some());
    assert!(service.file.read().unwrap().minecraft.accounts.is_empty());
    assert!(service.import(&previous).unwrap());
    let snapshot = service.snapshot().await.unwrap();
    assert_eq!(snapshot.iter().len(), 3);
    assert!(snapshot.iter().any(|account| account.id() == id));
    assert_eq!(fs::read(previous).unwrap(), bytes);
}

#[tokio::test]
async fn user_settings_account_file_is_adopted_without_reimporting_stale_records() {
    let root = TempRoot::new();
    let data = DataDir::isolated(root.path())
        .unwrap()
        .with_isolated_accounts();
    let store = CredentialMemory::default();
    let service = AccountService::new(data.clone(), &store).unwrap();
    let (saved, _) = service.add_offline("Player", None).unwrap();
    drop(service);
    let previous = root.path().join("settings/accounts.json");
    fs::create_dir_all(previous.parent().unwrap()).unwrap();
    fs::rename(path(&data), &previous).unwrap();
    let original = fs::read(&previous).unwrap();
    let reopened = AccountService::new(data.clone(), &store).unwrap();
    assert_eq!(
        reopened.snapshot().await.unwrap().selected_key(),
        Some(saved)
    );
    assert_eq!(fs::read(path(&data)).unwrap(), original);
    assert!(!previous.exists());
    reopened.remove(saved).await.unwrap();
    fs::write(previous, original).unwrap();
    let current = AccountService::new(data, &store).unwrap();
    assert_eq!(current.snapshot().await.unwrap().iter().len(), 0);
    assert!(current.notice().is_none());
}

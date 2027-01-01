// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::migration::{fixture_store, legacy_document, seed_file};
use super::*;
use crate::model::{SavedSkin, SkinEdit};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::json;

fn sample() -> SavedSkin {
    let png = include_bytes!("../../../../../../../../frontend/app/assets/player/alex-slim.png");
    SavedSkin {
        name: "Alex".into(),
        slim: true,
        png: STANDARD.encode(png),
    }
}

struct Upload;

impl AuthNetwork for Upload {
    async fn send(&self, request: Request<'_>) -> Result<Response, TransportError> {
        assert_eq!(
            request.url,
            "https://api.minecraftservices.com/minecraft/profile/skins"
        );
        assert!(
            matches!(request.body(),Some(Body::Skin {png,slim:true}) if STANDARD.encode(png) == sample().png)
        );
        Ok(Response::new(200, vec![]))
    }
}

fn local() -> Result<Upload, AccountError> {
    panic!("Local skin edits must not open a network client")
}

#[tokio::test]
async fn saved_skins_follow_the_player_and_survive_restart() {
    let directory = TempRoot::new();
    let data = DataDir::isolated(directory.path())
        .unwrap()
        .with_isolated_accounts();
    let store = CredentialMemory::default();
    let service = AccountService::new(data.clone(), &store).unwrap();

    let (key, _) = service.add_offline("First", None).unwrap();
    for _ in 0..2 {
        service
            .edit_skin(key, SkinEdit::Save(sample()), local)
            .await
            .unwrap();
    }
    let edit = SkinEdit::Equip {
        skin: Some(sample()),
        previous: None,
    };
    service.edit_skin(key, edit, local).await.unwrap();
    service.add_offline("Second", None).unwrap();
    assert!(service.snapshot().await.unwrap().saved_skins().is_empty());
    assert!(
        service
            .edit_skin(key, SkinEdit::Remove(sample().png), local)
            .await
            .is_err()
    );
    let reopened = AccountService::new(data, &store).unwrap();
    let (saved, selection) = reopened.add_offline("First", None).unwrap();
    assert_eq!(saved, key);
    assert_eq!(selection, Some(SelectionChange(Some(key))));
    let snapshot = reopened.snapshot().await.unwrap();
    assert_eq!(snapshot.saved_skins().len(), 1);
    assert_eq!(snapshot.offline_skin().unwrap().png, sample().png);
    reopened
        .edit_skin(key, SkinEdit::Remove(sample().png), local)
        .await
        .unwrap();
    assert!(reopened.snapshot().await.unwrap().saved_skins().is_empty());
    assert!(reopened.offline_player(key).unwrap().1.is_some());
    let reset = SkinEdit::Equip {
        skin: None,
        previous: None,
    };
    reopened.edit_skin(key, reset, local).await.unwrap();
    assert!(reopened.offline_player(key).unwrap().1.is_none());
}

#[tokio::test]
async fn adding_the_same_microsoft_player_refreshes_the_saved_record_and_keeps_skins() {
    let root = TempRoot::new();
    let data = fixture_store(&root);
    let store = CredentialMemory::default();
    let service = AccountService::new(data.clone(), &store).unwrap();
    service.remember(verify().await, None).await.unwrap();
    let key = service.snapshot().await.unwrap().selected_key().unwrap();
    let old = service
        .file
        .read()
        .unwrap()
        .find(key)
        .unwrap()
        .credential
        .unwrap();
    let generation = service.generation(key).unwrap();
    service
        .edit_skin(key, SkinEdit::Save(sample()), local)
        .await
        .unwrap();
    service.add_offline("Other", None).unwrap();
    let mut verified = verify().await;
    verified.profile.name = "Renamed".into();
    verified.session.refresh = "new-refresh".into();
    let (updated, selection) = service
        .remember_with_commit(verified, None, &SignInCommit::default())
        .await
        .unwrap();
    assert_eq!(updated, key);
    assert_eq!(selection, Some(SelectionChange(Some(key))));
    assert_eq!(service.generation(key).unwrap(), generation + 1);
    let reopened = AccountService::new(data, &store).unwrap();
    let snapshot = reopened.snapshot().await.unwrap();
    assert_eq!(snapshot.iter().len(), 2);
    assert_eq!(snapshot.selected().unwrap().name(), "Renamed");
    assert!(snapshot.saved_skins() == [sample()]);
    assert_eq!(snapshot.persistence(key), Some(Persistence::Saved));
    assert!((&store).read(&old.name()).unwrap().is_none());
    let current = reopened
        .file
        .read()
        .unwrap()
        .find(key)
        .unwrap()
        .credential
        .unwrap();
    assert_eq!(
        (&store).read(&current.name()).unwrap().as_deref(),
        Some("new-refresh")
    );
}

#[tokio::test]
async fn online_skin_changes_upload_the_selected_variant_and_keep_previous_skin() {
    let directory = TempRoot::new();
    let data = DataDir::isolated(directory.path())
        .unwrap()
        .with_isolated_accounts();
    let store = CredentialMemory::default();
    let service = AccountService::new(data, &store).unwrap();

    service.remember(verify().await, None).await.unwrap();
    let key = service.snapshot().await.unwrap().selected_key().unwrap();
    let old = SavedSkin {
        name: "Steve".into(),
        slim: false,
        png: STANDARD.encode(include_bytes!(
            "../../../../../../../../frontend/app/assets/player/steve-classic.png"
        )),
    };
    let edit = SkinEdit::Equip {
        skin: Some(sample()),
        previous: Some(old.clone()),
    };
    service.edit_skin(key, edit, || Ok(Upload)).await.unwrap();
    let snapshot = service.snapshot().await.unwrap();
    assert_eq!(snapshot.saved_skins()[0].png, old.png);
    assert!(snapshot.offline_skin().is_none());
}

struct CapeService(Uuid);

impl AuthNetwork for CapeService {
    async fn send(&self, request: Request<'_>) -> Result<Response, TransportError> {
        use axlauncher_network_spi::auth::Method;
        assert!(request.bearer.is_some());
        if request.method() == Method::Get {
            assert_eq!(
                request.url,
                "https://api.minecraftservices.com/minecraft/profile"
            );
            let profile = serde_json::json!({"id":self.0, "capes":[{
                "id":Uuid::from_u128(12), "state":"ACTIVE", "alias":"Sky", "url":"https://textures.minecraft.net/texture/abc"
            }]});
            return Ok(Response::new(200, profile.to_string().into_bytes()));
        }
        assert_eq!(
            request.url,
            "https://api.minecraftservices.com/minecraft/profile/capes/active"
        );
        match request.body() {
            Some(Body::Json(body)) => {
                assert!(request.method() == Method::Put);
                assert_eq!(
                    body,
                    &serde_json::json!({"capeId":Uuid::from_u128(12)}).to_string()
                );
            }
            None => assert!(request.method() == Method::Delete),
            _ => panic!("Unexpected cape request"),
        }
        Ok(Response::new(204, vec![]))
    }
}

#[tokio::test]
async fn capes_belong_to_the_selected_microsoft_profile() {
    let directory = TempRoot::new();
    let data = DataDir::isolated(directory.path())
        .unwrap()
        .with_isolated_accounts();
    let store = CredentialMemory::default();
    let service = AccountService::new(data, &store).unwrap();

    service.remember(verify().await, None).await.unwrap();
    let key = service.snapshot().await.unwrap().selected_key().unwrap();
    assert!(service.capes(key, &CapeService(Uuid::nil())).await.is_err());
    let network = || Ok(CapeService(key.id().uuid()));
    let list = service.capes(key, &network().unwrap()).await.unwrap();
    assert_eq!(list[0].alias, "Sky");
    for id in [Some(list[0].id), None] {
        service
            .edit_skin(key, SkinEdit::Cape(id), network)
            .await
            .unwrap();
    }
}

#[test]
fn same_name_different_wardrobes_remain_independent() {
    let root = TempRoot::new();
    let data = fixture_store(&root);
    let id = AccountId::Offline(Uuid::new_v4());
    let account = |slim: bool| json!({"id":id,"name":"One","wardrobe":{"saved":[{"name":"skin","png":sample().png,"slim":slim}]}});
    let input = json!({"schema_version":3,"accounts":[account(true),account(false),account(false)],"selected":id});
    seed_file(&data, &serde_json::to_vec(&input).unwrap());
    let store = CredentialMemory::default();
    let service = AccountService::new(data, &store).unwrap();
    let records = service.file.read().unwrap();
    assert_eq!(records.minecraft.accounts.len(), 2);
    assert_eq!(
        records.selected(),
        Some(records.minecraft.accounts[0].key())
    );
    let (updated, selection) = service
        .add_offline("Renamed", Some(&id.uuid().to_string()))
        .unwrap();
    assert_eq!(Some(updated), records.selected());
    assert_eq!(selection, None);
    let saved = service.file.read().unwrap();
    assert_eq!(saved.players().len(), 2);
    assert_eq!(saved.find(updated).unwrap().name(), "Renamed");
    assert!(saved.players()[1] == records.players()[1]);
}

#[test]
fn compatible_skins_are_combined_once() {
    let root = TempRoot::new();
    let data = fixture_store(&root);
    let id = AccountId::Offline(Uuid::new_v4());
    let account = |name: &str| json!({"id":id,"name":"One","wardrobe":{"saved":[{"name":name,"png":sample().png,"slim":false}]}});
    let input = json!({"schema_version":3,"accounts":[account("a"),account("b"),account("a")]});
    seed_file(&data, &serde_json::to_vec(&input).unwrap());
    let store = CredentialMemory::default();
    let service = AccountService::new(data, &store).unwrap();
    let records = service.file.read().unwrap();
    assert_eq!(records.minecraft.accounts.len(), 1);
    assert_eq!(
        records.minecraft.accounts[0]
            .wardrobe
            .as_ref()
            .unwrap()
            .saved
            .len(),
        2
    );
}

#[test]
fn malformed_skin_keeps_the_backup_and_does_not_displace_valid_skins() {
    let root = TempRoot::new();
    let data = fixture_store(&root);
    let (mut input, _, _) = legacy_document(3);
    input["accounts"][0]["wardrobe"] =
        json!({"saved":[{"name":"skin","png":"AA==","slim":false},sample()]});
    let bytes = serde_json::to_vec(&input).unwrap();
    seed_file(&data, &bytes);
    let store = CredentialMemory::default();
    let service = AccountService::new(data.clone(), &store).unwrap();
    assert!(service.notice().is_some());
    let root = service.file.read().unwrap();
    assert_eq!(root.minecraft.accounts.len(), 3);
    assert!(root.selected().is_some());
    assert!(root.minecraft.accounts[0].wardrobe.as_ref().unwrap().saved == [sample()]);
    assert_eq!(
        std::fs::read(path(&data).with_file_name("accounts.pre-v5.json")).unwrap(),
        bytes
    );
    assert!(store.values.lock().unwrap().is_empty());
}

// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_worker::accounts::{SavedSkin, SkinEdit};
use base64::{Engine as _, engine::general_purpose::STANDARD};

fn sample() -> SavedSkin {
    let png = include_bytes!("../../../../../../../frontend/app/assets/player/alex-slim.png");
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
    let data = DataDir::isolated(directory.path()).unwrap();
    let store = CredentialMemory::default();
    let service = AccountService::new(data.clone(), &store).unwrap();
    let launcher = service.snapshot().await.unwrap().launcher();
    let key = service.add_offline(launcher, "First", None).unwrap();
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
    service.add_offline(launcher, "Second", None).unwrap();
    assert!(service.snapshot().await.unwrap().saved_skins().is_empty());
    assert!(
        service
            .edit_skin(key, SkinEdit::Remove(sample().png), local)
            .await
            .is_err()
    );
    let reopened = AccountService::new(data, &store).unwrap();
    reopened.select(launcher, Some(key.id())).unwrap();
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
async fn online_skin_changes_upload_the_selected_variant_and_keep_previous_skin() {
    let directory = TempRoot::new();
    let data = DataDir::isolated(directory.path()).unwrap();
    let store = CredentialMemory::default();
    let service = AccountService::new(data, &store).unwrap();
    let launcher = service.snapshot().await.unwrap().launcher();
    service
        .remember(launcher, verify().await, None)
        .await
        .unwrap();
    let key = service.snapshot().await.unwrap().selected_key().unwrap();
    let old = SavedSkin {
        name: "Steve".into(),
        slim: false,
        png: STANDARD.encode(include_bytes!(
            "../../../../../../../frontend/app/assets/player/steve-classic.png"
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
    let data = DataDir::isolated(directory.path()).unwrap();
    let store = CredentialMemory::default();
    let service = AccountService::new(data, &store).unwrap();
    let launcher = service.snapshot().await.unwrap().launcher();
    service
        .remember(launcher, verify().await, None)
        .await
        .unwrap();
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

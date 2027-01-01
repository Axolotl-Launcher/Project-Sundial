// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use serde_json::json;

#[test]
fn public_skin_is_bound_to_the_selected_online_identity() {
    let id = Uuid::new_v4();
    let account = |id| {
        Account::new(
            AccountKey::new(Uuid::new_v4(), id),
            "Player".into(),
            None,
            None,
        )
    };
    assert!(SkinRequest::for_account(&account(AccountId::Offline(id))).is_none());
    let request = SkinRequest::for_account(&account(AccountId::Microsoft(id))).unwrap();
    let url = "http://textures.minecraft.net/texture/abcd";
    let payload = json!({"textures":{"SKIN":{"url":url, "metadata":{"model":"slim"}}}});
    let encoded = STANDARD.encode(payload.to_string());
    let mut profile = json!({"id":id.simple().to_string(),"properties":[
        {"name":"textures", "value":encoded}
    ]});
    let textures = request.parse(profile.to_string().as_bytes()).unwrap();
    assert_eq!(textures["SKIN"]["metadata"]["model"], "slim");
    assert_eq!(request.texture_url(url).unwrap().scheme(), "https");
    assert!(
        request
            .texture_url("https://example.org/texture/abcd")
            .is_none()
    );
    profile["id"] = json!(Uuid::new_v4());
    assert!(request.parse(profile.to_string().as_bytes()).is_err());
}

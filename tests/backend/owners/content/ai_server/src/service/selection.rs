// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::SelectionError;
use crate::policy::{ApiKeyInput, AuthConfig, CustomModel, CustomProvider, ProviderAuthMode};

#[test]
fn server_selection_uses_the_cached_index_without_network_calls() {
    let fixture = refreshed_fixture();
    let server = &fixture.server;
    let calls_before = fixture.network.calls(INDEX_URL);
    let config = AuthConfig {
        public_providers: vec!["beta".into()],
        custom_providers: Vec::new(),
    };
    let selection = server
        .select_provider(&ApiKeyInput::Text("fake".into()), "alpha", &config)
        .unwrap();
    assert_eq!(selection.provider_id, "beta");
    assert_eq!(selection.auth, ProviderAuthMode::Anonymous);
    assert!(selection.fallback);
    let credential = server
        .select_provider(&ApiKeyInput::Text("sk-custom".into()), "alpha", &config)
        .unwrap();
    assert_eq!(credential.provider_id, "alpha");
    assert_eq!(credential.auth, ProviderAuthMode::Credential);
    assert_eq!(fixture.network.calls(INDEX_URL), calls_before);
    assert!(matches!(
        server.select_provider(&ApiKeyInput::Missing, "alpha", &AuthConfig::default()),
        Err(AiError::Selection(SelectionError::NoAnonymousProvider(_)))
    ));
}

#[test]
fn credentialed_standalone_custom_provider_selects_without_a_cached_index() {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let network = FakeNetwork::new();
    let server = AiServer::new(&data, network.clone());
    let config = AuthConfig {
        public_providers: Vec::new(),
        custom_providers: vec![CustomProvider {
            id: "local-lab".into(),
            name: "Local Lab".into(),
            doc: None,
            base_url: Some("http://127.0.0.1:8080/v1".into()),
            env: Some(vec!["LOCAL_LAB_KEY".into()]),
            anonymous: false,
            models: vec![CustomModel {
                id: "local-model".into(),
                name: Some("Local Model".into()),
                base_url: None,
            }],
        }],
    };
    assert!(matches!(server.providers(), Err(AiError::IndexUnavailable)));
    let selection = server
        .select_provider(&ApiKeyInput::Text("sk-real".into()), "local-lab", &config)
        .unwrap();
    assert_eq!(selection.provider_id, "local-lab");
    assert_eq!(selection.provider_name, "Local Lab");
    assert_eq!(selection.auth, ProviderAuthMode::Credential);
    assert!(!selection.fallback);
    assert_eq!(
        selection.base_url.as_deref(),
        Some("http://127.0.0.1:8080/v1")
    );
    assert_eq!(selection.custom_models.len(), 1);
    assert_eq!(network.calls(INDEX_URL), 0);
}

#[test]
fn uncached_custom_override_without_explicit_anonymous_policy_is_not_anonymous() {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let server = AiServer::new(&data, FakeNetwork::new());
    let mut config = AuthConfig {
        public_providers: Vec::new(),
        custom_providers: vec![CustomProvider {
            id: "catalog-override".into(),
            name: "Override".into(),
            doc: None,
            base_url: None,
            env: None,
            anonymous: false,
            models: Vec::new(),
        }],
    };
    assert!(matches!(
        server.select_provider(&ApiKeyInput::Missing, "catalog-override", &config),
        Err(AiError::Selection(SelectionError::NoAnonymousProvider(_)))
    ));
    config.custom_providers[0].env = Some(Vec::new());
    let selection = server
        .select_provider(&ApiKeyInput::Missing, "catalog-override", &config)
        .unwrap();
    assert_eq!(selection.provider_id, "catalog-override");
    assert_eq!(selection.auth, ProviderAuthMode::Anonymous);
    assert!(!selection.fallback);
}

#[test]
fn invalid_custom_provider_ids_report_invalid_identifiers() {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let server = AiServer::new(&data, FakeNetwork::new());
    let config = AuthConfig {
        public_providers: Vec::new(),
        custom_providers: vec![CustomProvider {
            id: "../escape".into(),
            name: "Invalid".into(),
            doc: None,
            base_url: None,
            env: Some(Vec::new()),
            anonymous: false,
            models: Vec::new(),
        }],
    };
    assert!(matches!(
        server.select_provider(&ApiKeyInput::Missing, "../escape", &config),
        Err(AiError::Selection(SelectionError::InvalidProviderId(_)))
    ));
}

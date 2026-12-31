// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::collections::BTreeMap;

fn summary(id: &str, env: &[&str]) -> ProviderSummary {
    ProviderSummary {
        id: id.into(),
        name: id.to_uppercase(),
        doc: None,
        env: env.iter().map(|value| (*value).into()).collect(),
        hash: Some("hash".into()),
        bytes: Some(100),
        model_count: Some(1),
        types: Vec::new(),
        cached: false,
        stale: false,
    }
}

fn index() -> Index {
    Index {
        version: 1,
        providers: BTreeMap::from([
            (
                "anthropic".into(),
                summary("anthropic", &["ANTHROPIC_API_KEY"]),
            ),
            ("public-ai".into(), summary("public-ai", &[])),
            ("second-public".into(), summary("second-public", &[])),
        ]),
    }
}

#[test]
fn every_anonymous_and_placeholder_input_is_classified_case_insensitively() {
    assert_eq!(ApiKeyInput::Missing.classify(), ApiKeyClass::Anonymous);
    assert_eq!(ApiKeyInput::Null.classify(), ApiKeyClass::Anonymous);
    for text in ["", "   ", "\t\n"] {
        assert_eq!(
            ApiKeyInput::Text(text.into()).classify(),
            ApiKeyClass::Anonymous
        );
    }
    for text in [
        "public",
        " Public ",
        "ANONYMOUS",
        "0000000000",
        "sk-Whatever",
        " SK-WHATEVER ",
        "fake",
        "FaKe",
    ] {
        assert_eq!(
            ApiKeyInput::Text(text.into()).classify(),
            ApiKeyClass::Placeholder,
            "{text:?}"
        );
        assert!(!ApiKeyInput::Text(text.into()).is_credential());
    }
    assert_eq!(
        ApiKeyInput::Text(" sk-real-secret ".into()).classify(),
        ApiKeyClass::Custom
    );
    assert!(ApiKeyInput::Text("sk-real".into()).is_credential());
}

#[test]
fn key_conversions_cover_absent_null_and_text() {
    assert_eq!(ApiKeyInput::from(None::<&str>), ApiKeyInput::Missing);
    assert_eq!(
        ApiKeyInput::from(None::<Option<String>>),
        ApiKeyInput::Missing
    );
    assert_eq!(ApiKeyInput::from(Some(None::<String>)), ApiKeyInput::Null);
    assert_eq!(
        ApiKeyInput::from(Some(Some("key".to_owned()))),
        ApiKeyInput::Text("key".into())
    );
    assert_eq!(ApiKeyInput::from("key"), ApiKeyInput::Text("key".into()));
}

#[test]
fn debug_output_never_prints_a_custom_key() {
    let input = ApiKeyInput::Text("sk-super-secret".into());
    let printed = format!("{input:?}");
    assert!(!printed.contains("sk-super-secret"));
    assert_eq!(printed, "Text(<redacted>)");
}

#[test]
fn custom_key_selects_the_requested_provider_without_falling_back() {
    let selection = select_provider(
        &index(),
        &ApiKeyInput::Text("sk-real".into()),
        "anthropic",
        &AuthConfig::default(),
    )
    .unwrap();
    assert_eq!(selection.provider_id, "anthropic");
    assert_eq!(selection.auth, ProviderAuthMode::Credential);
    assert!(!selection.fallback);
}

#[test]
fn anonymous_inputs_fall_back_to_public_providers_in_catalog_order() {
    for input in [
        ApiKeyInput::Missing,
        ApiKeyInput::Null,
        ApiKeyInput::Text("".into()),
        ApiKeyInput::Text("public".into()),
        ApiKeyInput::Text("anonymous".into()),
        ApiKeyInput::Text("0000000000".into()),
        ApiKeyInput::Text("sk-Whatever".into()),
        ApiKeyInput::Text("fake".into()),
    ] {
        let selection =
            select_provider(&index(), &input, "anthropic", &AuthConfig::default()).unwrap();
        assert_eq!(selection.provider_id, "public-ai");
        assert_eq!(selection.auth, ProviderAuthMode::Anonymous);
        assert!(selection.fallback);
        assert_eq!(selection.requested_provider, "anthropic");
    }
}

#[test]
fn explicit_public_order_wins_and_skips_unknown_or_invalid_entries() {
    let config = AuthConfig {
        public_providers: vec!["missing".into(), "second-public".into(), "public-ai".into()],
        custom_providers: Vec::new(),
    };
    let selection = select_provider(&index(), &ApiKeyInput::Missing, "anthropic", &config).unwrap();
    assert_eq!(selection.provider_id, "second-public");
}

#[test]
fn anonymous_provider_can_be_requested_directly_without_fallback() {
    let selection = select_provider(
        &index(),
        &ApiKeyInput::from(Some(None::<String>)),
        "public-ai",
        &AuthConfig::default(),
    )
    .unwrap();
    assert_eq!(selection.provider_id, "public-ai");
    assert_eq!(selection.auth, ProviderAuthMode::Anonymous);
    assert!(!selection.fallback);
}

#[test]
fn credential_only_catalog_without_public_fallback_returns_a_structured_error() {
    let mut catalog = index();
    catalog.providers.remove("public-ai");
    catalog.providers.remove("second-public");
    let error = select_provider(
        &catalog,
        &ApiKeyInput::Text("fake".into()),
        "anthropic",
        &AuthConfig::default(),
    )
    .unwrap_err();
    assert_eq!(
        error,
        SelectionError::NoAnonymousProvider("anthropic".into())
    );
    let unknown = select_provider(
        &catalog,
        &ApiKeyInput::Missing,
        "unknown",
        &AuthConfig::default(),
    )
    .unwrap_err();
    assert_eq!(unknown, SelectionError::UnknownProvider("unknown".into()));
}

#[test]
fn custom_provider_supports_base_url_models_and_anonymous_selection() {
    let mut config = AuthConfig::default();
    config.custom_providers.push(CustomProvider {
        id: "local-lab".into(),
        name: "Local Lab".into(),
        doc: None,
        base_url: Some("http://127.0.0.1:8080/v1".into()),
        env: Some(vec!["LOCAL_LAB_KEY".into()]),
        anonymous: true,
        models: vec![CustomModel {
            id: "lab-chat".into(),
            name: Some("Lab Chat".into()),
            base_url: Some("http://127.0.0.1:8080/chat".into()),
        }],
    });
    let selection = select_provider(&index(), &ApiKeyInput::Missing, "local-lab", &config).unwrap();
    assert_eq!(selection.provider_id, "local-lab");
    assert_eq!(selection.auth, ProviderAuthMode::Anonymous);
    assert_eq!(
        selection.base_url.as_deref(),
        Some("http://127.0.0.1:8080/v1")
    );
    assert_eq!(selection.custom_models[0].id, "lab-chat");

    config.custom_providers[0].anonymous = false;
    let selection = select_provider(
        &index(),
        &ApiKeyInput::Text("sk-real".into()),
        "local-lab",
        &config,
    )
    .unwrap();
    assert_eq!(selection.auth, ProviderAuthMode::Credential);
    assert_eq!(
        selection.base_url.as_deref(),
        Some("http://127.0.0.1:8080/v1")
    );
}

#[test]
fn custom_anonymous_provider_can_serve_as_a_fallback() {
    let mut config = AuthConfig::default();
    config.custom_providers.push(CustomProvider {
        id: "local-lab".into(),
        name: "Local Lab".into(),
        doc: None,
        base_url: Some("http://127.0.0.1:8080/v1".into()),
        env: None,
        anonymous: false,
        models: Vec::new(),
    });
    let selection = select_provider(&index(), &ApiKeyInput::Missing, "anthropic", &config).unwrap();
    assert_eq!(selection.provider_id, "public-ai");
    let mut only_custom = index();
    only_custom.providers.remove("public-ai");
    only_custom.providers.remove("second-public");
    let selection =
        select_provider(&only_custom, &ApiKeyInput::Missing, "anthropic", &config).unwrap();
    assert_eq!(selection.provider_id, "local-lab");
    assert!(selection.fallback);
}

#[test]
fn explicit_public_override_makes_a_keyed_provider_anonymous() {
    let config = AuthConfig {
        public_providers: vec!["anthropic".into()],
        custom_providers: Vec::new(),
    };
    let provider = index().providers.remove("anthropic").unwrap();
    assert!(provider_supports_anonymous(&provider, &config));
    assert!(!provider_supports_anonymous(
        &provider,
        &AuthConfig::default()
    ));
}

fn override_provider(id: &str, env: Option<Vec<String>>, anonymous: bool) -> CustomProvider {
    CustomProvider {
        id: id.into(),
        name: "Override".into(),
        doc: None,
        base_url: Some("http://127.0.0.1:8080/v1".into()),
        env,
        anonymous,
        models: Vec::new(),
    }
}

#[test]
fn paid_provider_override_does_not_inherit_anonymous_access_from_default_env() {
    let config = AuthConfig {
        public_providers: Vec::new(),
        custom_providers: vec![override_provider("anthropic", None, false)],
    };
    let mut catalog = index();
    catalog.providers.remove("public-ai");
    catalog.providers.remove("second-public");
    let provider = catalog.providers.get("anthropic").unwrap();
    assert!(!provider_supports_anonymous(provider, &config));
    let error = select_provider(&catalog, &ApiKeyInput::Missing, "anthropic", &config).unwrap_err();
    assert!(matches!(error, SelectionError::NoAnonymousProvider(_)));

    let mut paid_override = config;
    paid_override.custom_providers = vec![override_provider("anthropic", Some(Vec::new()), false)];
    assert!(provider_supports_anonymous(provider, &paid_override));
}

#[test]
fn credentialed_override_of_anonymous_catalog_provider_requires_a_key() {
    let mut config = AuthConfig {
        public_providers: Vec::new(),
        custom_providers: vec![override_provider(
            "public-ai",
            Some(vec!["PUBLIC_KEY".into()]),
            false,
        )],
    };
    let mut catalog = index();
    catalog.providers.remove("second-public");
    let provider = catalog.providers.get("public-ai").unwrap().clone();
    assert!(!provider_supports_anonymous(&provider, &config));
    let error = select_provider(&catalog, &ApiKeyInput::Missing, "public-ai", &config).unwrap_err();
    assert!(matches!(error, SelectionError::NoAnonymousProvider(_)));

    config.public_providers.push("public-ai".into());
    assert!(provider_supports_anonymous(&provider, &config));

    let inherited = AuthConfig {
        public_providers: Vec::new(),
        custom_providers: vec![override_provider("public-ai", None, false)],
    };
    assert!(provider_supports_anonymous(&provider, &inherited));
}

#[test]
fn invalid_requested_provider_identifier_is_rejected_distinctly() {
    let config = AuthConfig {
        public_providers: Vec::new(),
        custom_providers: vec![override_provider("../escape", None, false)],
    };
    assert_eq!(
        select_provider(
            &index(),
            &ApiKeyInput::Text("sk-real".into()),
            "../escape",
            &config,
        ),
        Err(SelectionError::InvalidProviderId("../escape".into()))
    );
    assert_eq!(
        select_provider(
            &index(),
            &ApiKeyInput::Missing,
            "../escape",
            &AuthConfig::default(),
        ),
        Err(SelectionError::InvalidProviderId("../escape".into()))
    );
}

#[test]
fn uncached_selection_requires_explicit_anonymous_policy_for_overrides() {
    let config = AuthConfig {
        public_providers: Vec::new(),
        custom_providers: vec![override_provider("anthropic", None, false)],
    };
    assert!(matches!(
        select_provider_uncached(&ApiKeyInput::Missing, "anthropic", &config),
        Err(SelectionError::NoAnonymousProvider(_))
    ));
    let credential =
        select_provider_uncached(&ApiKeyInput::Text("sk-real".into()), "anthropic", &config)
            .unwrap();
    assert_eq!(credential.provider_id, "anthropic");
    assert_eq!(credential.auth, ProviderAuthMode::Credential);

    let explicit = AuthConfig {
        public_providers: Vec::new(),
        custom_providers: vec![override_provider("local-lab", Some(Vec::new()), false)],
    };
    let anonymous =
        select_provider_uncached(&ApiKeyInput::Missing, "local-lab", &explicit).unwrap();
    assert_eq!(anonymous.provider_id, "local-lab");
    assert_eq!(anonymous.auth, ProviderAuthMode::Anonymous);
}

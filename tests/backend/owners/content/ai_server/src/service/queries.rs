// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn model_filters_cover_provider_and_unknown_provider_errors() {
    let fixture = refreshed_fixture();
    let server = &fixture.server;
    let by_provider = server
        .models(&ModelFilter {
            provider: Some("beta".into()),
            query: Some("beta".into()),
            ..ModelFilter::default()
        })
        .unwrap();
    assert_eq!(by_provider.len(), 2);
    assert!(matches!(
        server.models(&ModelFilter {
            provider: Some("missing".into()),
            ..ModelFilter::default()
        }),
        Err(AiError::UnknownProvider(_))
    ));
}

#[test]
fn provider_and_model_details_and_errors_are_reported() {
    let fixture = refreshed_fixture();
    let server = &fixture.server;
    let document = server.provider("alpha").unwrap();
    assert_eq!(document.models.len(), 2);
    assert_eq!(
        server.provider("missing").unwrap_err(),
        AiError::UnknownProvider("missing".into())
    );
    assert!(matches!(
        server.provider("../alpha"),
        Err(AiError::InvalidProviderId(_))
    ));

    let model = server.model("alpha", "alpha-chat").unwrap();
    assert_eq!(model.cost.input, Some(3.0));
    assert_eq!(model.cost.output, Some(15.0));
    assert_eq!(model.cost.cache_read, Some(0.3));
    assert_eq!(model.cost.cache_write, Some(3.75));
    assert_eq!(model.limit.context, Some(128_000));
    assert_eq!(model.limit.input, Some(64_000));
    assert_eq!(
        model
            .api
            .get("messages")
            .map(|endpoint| endpoint.base_url.as_str()),
        Some("https://alpha.invalid/v1")
    );
    assert_eq!(model.recommended_api.as_deref(), Some("messages"));
    assert!(matches!(
        server.model("alpha", "missing"),
        Err(AiError::UnknownModel { .. })
    ));
}

#[test]
fn second_refresh_all_reuses_unchanged_provider_shards() {
    let fixture = refreshed_fixture();
    let server = &fixture.server;
    let second = pollster::block_on(server.refresh_all()).unwrap();
    assert_eq!(second.index.outcome, RefreshOutcome::Refreshed);
    assert_eq!(second.refreshed, 0);
    assert_eq!(second.unchanged, 2);
    assert_eq!(fixture.network.calls(INDEX_URL), 2);
    assert_eq!(fixture.network.calls(&provider_url("alpha")), 1);
    assert_eq!(fixture.network.calls(&provider_url("beta")), 1);
}

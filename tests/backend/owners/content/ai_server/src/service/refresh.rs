// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::model::ProviderSummary;

#[path = "refresh/cache.rs"]
mod cache;

#[test]
fn failed_or_invalid_index_refresh_preserves_the_last_good_cache() {
    let fixture = fixture();
    let server = &fixture.server;
    pollster::block_on(server.refresh_all()).unwrap();
    let good_sha = server.status().index.unwrap().sha256;

    fixture.network.fail(INDEX_URL, "offline");
    assert!(matches!(
        pollster::block_on(server.refresh_index()),
        Err(AiError::Network(_))
    ));
    assert_eq!(server.status().index.unwrap().sha256, good_sha);
    assert_eq!(server.models(&ModelFilter::default()).unwrap().len(), 4);

    fixture.network.set(
        INDEX_URL,
        b"{\"version\":1,\"providers\":{\"bad\":".to_vec(),
    );
    assert!(matches!(
        pollster::block_on(server.refresh_index()),
        Err(AiError::InvalidData(_))
    ));
    assert_eq!(server.status().index.unwrap().sha256, good_sha);
    assert_eq!(server.providers().unwrap().len(), 2);
}

fn alpha_v2_body() -> String {
    provider_body(
        "alpha",
        "Alpha v2",
        json!({
            "alpha-v2": {
                "id": "alpha-v2",
                "type": "chat",
                "name": "Alpha v2 Chat",
                "modalities": {"input": ["text"], "output": ["text"]},
                "limit": {"context": 256000, "output": 16384},
                "cost": {"text": {"input": {"price": 2.0}, "output": {"price": 8.0}}}
            }
        }),
    )
}

fn index_with_alpha(hash: &str, bytes: usize, model_count: usize) -> String {
    let beta = provider_body("beta", "Beta", beta_models());
    let beta_hash = provider_hash(&beta);
    index_body(&[
        ("alpha", "Alpha", hash, bytes, model_count),
        ("beta", "Beta", &beta_hash, beta.len(), 2),
    ])
}

fn find_provider(server: &AiServer<FakeNetwork>, id: &str) -> ProviderSummary {
    server
        .providers()
        .unwrap()
        .into_iter()
        .find(|provider| provider.id == id)
        .unwrap()
}

#[test]
fn changed_index_marks_provider_stale_but_keeps_last_good_shard() {
    let fixture = refreshed_fixture();
    let server = &fixture.server;
    fixture
        .network
        .set(INDEX_URL, index_with_alpha("0000000000000000", 9999, 1));
    pollster::block_on(server.refresh_index()).unwrap();

    let alpha = find_provider(server, "alpha");
    assert!(alpha.cached);
    assert!(alpha.stale);
    let beta = find_provider(server, "beta");
    assert!(beta.cached);
    assert!(!beta.stale);
    let status = server.status();
    assert_eq!(status.cached_providers, 2);
    assert_eq!(status.stale_providers, 1);
    assert_eq!(status.total_models, 3);
    assert_eq!(status.cached_models, 4);
    assert_eq!(
        server.model("alpha", "alpha-chat").unwrap().name,
        "Alpha Chat"
    );
}

#[test]
fn failed_and_mismatched_provider_refresh_keeps_last_good_shard() {
    let fixture = refreshed_fixture();
    let server = &fixture.server;
    fixture
        .network
        .set(INDEX_URL, index_with_alpha("0000000000000000", 9999, 1));
    pollster::block_on(server.refresh_index()).unwrap();
    fixture.network.fail(&provider_url("alpha"), "offline");
    assert!(matches!(
        pollster::block_on(server.refresh_provider("alpha")),
        Err(AiError::Network(_))
    ));
    assert_eq!(
        server.model("alpha", "alpha-chat").unwrap().name,
        "Alpha Chat"
    );
    assert_eq!(server.status().stale_providers, 1);

    let alpha_v2 = alpha_v2_body();
    fixture
        .network
        .set(INDEX_URL, index_with_alpha("1111111111111111", 123, 1));
    fixture.network.set(&provider_url("alpha"), alpha_v2);
    pollster::block_on(server.refresh_index()).unwrap();
    assert!(matches!(
        pollster::block_on(server.refresh_provider("alpha")),
        Err(AiError::InvalidData(_))
    ));
    assert_eq!(
        server.model("alpha", "alpha-chat").unwrap().name,
        "Alpha Chat"
    );
}

#[test]
fn valid_provider_refresh_replaces_last_good_shard() {
    let fixture = refreshed_fixture();
    let server = &fixture.server;
    let alpha_v2 = alpha_v2_body();
    let alpha_hash = provider_hash(&alpha_v2);
    fixture
        .network
        .set(INDEX_URL, index_with_alpha(&alpha_hash, alpha_v2.len(), 1));
    fixture.network.set(&provider_url("alpha"), alpha_v2);
    pollster::block_on(server.refresh_index()).unwrap();
    let refresh = pollster::block_on(server.refresh_provider("alpha")).unwrap();
    assert_eq!(refresh.outcome, RefreshOutcome::Refreshed);
    assert_eq!(refresh.model_count, Some(1));
    assert_eq!(
        server.model("alpha", "alpha-v2").unwrap().name,
        "Alpha v2 Chat"
    );
    assert!(matches!(
        server.model("alpha", "alpha-chat"),
        Err(AiError::UnknownModel { .. })
    ));
    let status = server.status();
    assert_eq!(status.stale_providers, 0);
    assert_eq!(status.cached_models, 3);
}

#[test]
fn concurrent_index_and_provider_refreshes_coalesce() {
    let fixture = fixture();
    let server = &fixture.server;
    fixture.network.set_yields(1);

    let (first, second) = pollster::block_on(async {
        futures::join!(server.refresh_index(), server.refresh_index())
    });
    let first = first.unwrap();
    let second = second.unwrap();
    assert_eq!(
        [first.outcome, second.outcome]
            .iter()
            .filter(|outcome| **outcome == RefreshOutcome::Refreshed)
            .count(),
        1
    );
    assert!(
        first.outcome == RefreshOutcome::Coalesced || second.outcome == RefreshOutcome::Coalesced
    );
    assert_eq!(fixture.network.calls(INDEX_URL), 1);

    let (first, second) = pollster::block_on(async {
        futures::join!(
            server.refresh_provider("alpha"),
            server.refresh_provider("alpha")
        )
    });
    let first = first.unwrap();
    let second = second.unwrap();
    assert_eq!(
        [first.outcome, second.outcome]
            .iter()
            .filter(|outcome| **outcome == RefreshOutcome::Refreshed)
            .count(),
        1
    );
    assert!(
        first.outcome == RefreshOutcome::Coalesced || second.outcome == RefreshOutcome::Coalesced
    );
    assert_eq!(fixture.network.calls(&provider_url("alpha")), 1);
}

#[test]
fn refresh_all_bounds_concurrency_and_reports_partial_failures() {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let network = FakeNetwork::new();
    let provider_count = 24;
    let mut entries = Vec::new();
    let mut bodies = Vec::new();
    for index in 0..provider_count {
        let id = format!("provider-{index:02}");
        let body = provider_body(
            &id,
            &format!("Provider {index}"),
            json!({
                "model": {
                    "id": "model",
                    "type": "chat",
                    "name": "Model"
                }
            }),
        );
        entries.push((id.clone(), provider_hash(&body), body.len()));
        bodies.push((id, body));
    }
    let mut provider_map = serde_json::Map::new();
    for (id, hash, bytes) in &entries {
        provider_map.insert(
            id.clone(),
            json!({
                "id": id,
                "name": id,
                "env": ["KEY"],
                "hash": hash,
                "bytes": bytes,
                "model_count": 1,
                "types": ["chat"],
            }),
        );
    }
    let index = json!({"version": 1, "providers": provider_map}).to_string();
    network.set(INDEX_URL, index);
    for (id, body) in bodies {
        if id != "provider-07" {
            network.set(&provider_url(&id), body);
        }
    }
    network.set_yields(2);
    let server = AiServer::new(&data, network.clone());

    let report = pollster::block_on(server.refresh_all()).unwrap();
    assert_eq!(report.index.outcome, RefreshOutcome::Refreshed);
    assert_eq!(report.total, provider_count);
    assert_eq!(report.refreshed, provider_count - 1);
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].provider_id, "provider-07");
    let max_active = network.max_active.load(Ordering::SeqCst);
    assert!(max_active <= REFRESH_CONCURRENCY, "max active {max_active}");
    assert!(max_active > 1, "provider fetches did not overlap");
    let status = server.status();
    assert_eq!(status.cached_providers, provider_count - 1);
    assert!(status.cache_error.is_none());
}

fn index_without_hash(entries: &[(&str, &str, usize, usize)]) -> String {
    let mut providers = serde_json::Map::new();
    for (id, name, bytes, model_count) in entries {
        providers.insert(
            (*id).to_owned(),
            json!({
                "id": id,
                "name": name,
                "env": [format!("{}_API_KEY", id.to_uppercase())],
                "bytes": bytes,
                "model_count": model_count,
                "types": ["chat"],
            }),
        );
    }
    json!({"version": 1, "providers": providers}).to_string()
}

#[test]
fn unhashed_provider_shards_are_not_permanently_stale() {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let network = FakeNetwork::new();
    let alpha = provider_body("alpha", "Alpha", alpha_models());
    network.set(
        INDEX_URL,
        index_without_hash(&[("alpha", "Alpha", alpha.len(), 2)]),
    );
    network.set(&provider_url("alpha"), alpha);
    let server = AiServer::new(&data, network.clone());

    let first = pollster::block_on(server.refresh_all()).unwrap();
    assert_eq!(first.refreshed, 1);
    let status = server.status();
    assert_eq!(status.cached_providers, 1);
    assert_eq!(status.stale_providers, 0);
    let provider = find_provider(&server, "alpha");
    assert!(provider.cached);
    assert!(!provider.stale);

    let second = pollster::block_on(server.refresh_all()).unwrap();
    assert_eq!(second.unchanged, 1);
    assert_eq!(network.calls(&provider_url("alpha")), 1);
}

#[test]
fn provider_flights_are_retired_after_refresh() {
    let fixture = refreshed_fixture();
    let server = &fixture.server;
    assert!(server.provider_flights.lock().unwrap().is_empty());
    assert!(matches!(
        pollster::block_on(server.refresh_provider("missing")),
        Err(AiError::UnknownProvider(_))
    ));
    assert!(server.provider_flights.lock().unwrap().is_empty());
    pollster::block_on(server.refresh_provider("alpha")).unwrap();
    assert!(server.provider_flights.lock().unwrap().is_empty());
}

#[test]
fn two_server_instances_coordinate_shared_cache_refreshes() {
    let fixture = fixture();
    let second = AiServer::new(&fixture.data, fixture.network.clone());
    fixture.network.set_yields(1);
    let (first, second_result) = pollster::block_on(async {
        futures::join!(fixture.server.refresh_all(), second.refresh_all())
    });
    assert_eq!(first.unwrap().total, 2);
    assert_eq!(second_result.unwrap().total, 2);
    for server in [&fixture.server, &second] {
        let status = server.status();
        assert!(status.cache_error.is_none());
        assert_eq!(status.cached_providers, 2);
        assert_eq!(server.models(&ModelFilter::default()).unwrap().len(), 4);
    }
}

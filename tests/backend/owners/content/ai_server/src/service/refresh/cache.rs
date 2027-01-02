// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs;

use axlauncher_storage::{DataPath, ManagedFile};

use super::*;
use crate::MAX_CACHE_BYTES;
use crate::store::{Artifact, CacheStore};

fn cache_store(fixture: &Fixture) -> CacheStore {
    CacheStore::new(&fixture.data)
}

fn beta_only_index() -> String {
    let beta = provider_body("beta", "Beta", beta_models());
    let hash = provider_hash(&beta);
    index_body(&[("beta", "Beta", &hash, beta.len(), 2)])
}

fn publish_index_direct(data: &DataDir, json: &str) {
    let store = CacheStore::new(data);
    let digest = crate::store::sha256_hex(json.as_bytes());
    let mut manifest = store.read_manifest().unwrap();
    store.write_index(&digest, json.as_bytes()).unwrap();
    manifest.index = Some(Artifact {
        fetched_at: 99,
        sha256: digest,
        bytes: json.len() as u64,
        version: Some(1),
        upstream_hash: None,
    });
    let index = crate::validation::parse_index(json.as_bytes()).unwrap();
    manifest
        .providers
        .retain(|id, _| index.providers.contains_key(id));
    store.write_manifest(&manifest).unwrap();
    store.prune_unreferenced(&manifest).unwrap();
}

#[test]
fn provider_hash_mismatch_is_rejected_and_preserves_last_good_shard() {
    let fixture = refreshed_fixture();
    let server = &fixture.server;
    let alpha = provider_body("alpha", "Alpha", alpha_models());
    fixture.network.set(
        INDEX_URL,
        index_with_alpha("0000000000000000", alpha.len(), 2),
    );
    pollster::block_on(server.refresh_index()).unwrap();
    fixture.network.set(&provider_url("alpha"), alpha);
    assert!(matches!(
        pollster::block_on(server.refresh_provider("alpha")),
        Err(AiError::InvalidData(_))
    ));
    let status = server.status();
    assert_eq!(status.cached_providers, 2);
    assert_eq!(status.stale_providers, 1);
    assert_eq!(
        server.model("alpha", "alpha-chat").unwrap().name,
        "Alpha Chat"
    );
}

#[test]
fn oversized_provider_response_is_rejected_without_replacing_cache() {
    let fixture = refreshed_fixture();
    let server = &fixture.server;
    fixture
        .network
        .set(INDEX_URL, index_with_alpha("aaaaaaaaaaaaaaaa", 100, 2));
    pollster::block_on(server.refresh_index()).unwrap();
    fixture.network.set(
        &provider_url("alpha"),
        vec![b' '; crate::MAX_PROVIDER_BYTES + 1],
    );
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
fn corrupt_manifest_blocks_refresh_and_leaves_files_touched() {
    let fixture = refreshed_fixture();
    let server = &fixture.server;
    let store = cache_store(&fixture);
    let root = fixture.data.path(DataPath::AiServer);
    let manifest_path = ManagedFile::AiServerManifest.path(root);
    let manifest = store.read_manifest().unwrap();
    let index_path =
        ManagedFile::AiServerIndex(&manifest.index.as_ref().unwrap().sha256).path(root);
    let index_bytes = fs::read(&index_path).unwrap();
    fs::write(&manifest_path, b"not json").unwrap();
    fixture
        .network
        .set(INDEX_URL, index_with_alpha("0000000000000000", 100, 2));
    assert!(matches!(
        pollster::block_on(server.refresh_index()),
        Err(AiError::Cache(_))
    ));
    assert_eq!(fs::read(&manifest_path).unwrap(), b"not json");
    assert_eq!(fs::read(&index_path).unwrap(), index_bytes);
    assert!(server.status().cache_error.is_some());
}

fn corrupt_provider_file(fixture: &Fixture, id: &str) -> std::path::PathBuf {
    let store = cache_store(fixture);
    let manifest = store.read_manifest().unwrap();
    let digest = &manifest.providers.get(id).unwrap().sha256;
    let root = fixture.data.path(DataPath::AiServer);
    let path = ManagedFile::AiServerProvider(id, digest).path(root);
    let len = fs::metadata(&path).unwrap().len() as usize;
    fs::write(&path, vec![b' '; len]).unwrap();
    path
}

#[test]
fn removed_provider_during_fetch_is_not_recommitted() {
    let fixture = refreshed_fixture();
    let server = &fixture.server;
    corrupt_provider_file(&fixture, "alpha");
    let data = fixture.data.clone();
    let beta_index = beta_only_index();
    fixture.network.set_hook(move || {
        publish_index_direct(&data, &beta_index);
    });
    let result = pollster::block_on(server.refresh_provider("alpha"));
    assert!(
        matches!(result, Err(AiError::ProviderChanged(_))),
        "{result:?}"
    );
    let providers = server.providers().unwrap();
    assert_eq!(providers.len(), 1);
    assert_eq!(providers[0].id, "beta");
}

#[test]
fn changed_provider_summary_during_fetch_rejects_old_commit() {
    let fixture = refreshed_fixture();
    let server = &fixture.server;
    let path = corrupt_provider_file(&fixture, "alpha");
    let alpha = provider_body("alpha", "Alpha", alpha_models());
    let changed = index_with_alpha("bbbbbbbbbbbbbbbb", alpha.len(), 2);
    let data = fixture.data.clone();
    fixture.network.set_hook(move || {
        publish_index_direct(&data, &changed);
    });
    let result = pollster::block_on(server.refresh_provider("alpha"));
    assert!(
        matches!(result, Err(AiError::ProviderChanged(_))),
        "{result:?}"
    );
    fs::write(&path, alpha.as_bytes()).unwrap();
    let status = server.status();
    assert_eq!(status.cached_providers, 2);
    assert_eq!(status.stale_providers, 1);
    assert_eq!(
        server.model("alpha", "alpha-chat").unwrap().name,
        "Alpha Chat"
    );
}

#[test]
fn cache_budget_rejects_an_index_manifest_above_the_limit() {
    let fixture = refreshed_fixture();
    let store = cache_store(&fixture);
    let mut manifest = store.read_manifest().unwrap();
    manifest.providers.get_mut("alpha").unwrap().bytes = MAX_CACHE_BYTES;
    store.write_manifest(&manifest).unwrap();
    let alpha = provider_body("alpha", "Alpha", alpha_models());
    let beta = provider_body("beta", "Beta", beta_models());
    let alpha_hash = provider_hash(&alpha);
    let beta_hash = provider_hash(&beta);
    fixture.network.set(
        INDEX_URL,
        index_body(&[
            ("alpha", "Alpha", &alpha_hash, alpha.len(), 2),
            ("beta", "Beta", &beta_hash, beta.len(), 2),
        ]),
    );
    assert!(matches!(
        pollster::block_on(fixture.server.refresh_index()),
        Err(AiError::CacheBudget { .. })
    ));
}

#[test]
fn corrupt_shard_drops_from_cache_status_until_it_is_repaired() {
    let fixture = refreshed_fixture();
    let server = &fixture.server;
    let store = cache_store(&fixture);
    let manifest = store.read_manifest().unwrap();
    let digest = &manifest.providers.get("alpha").unwrap().sha256;
    let root = fixture.data.path(DataPath::AiServer);
    let path = ManagedFile::AiServerProvider("alpha", digest).path(root);
    let len = fs::metadata(&path).unwrap().len() as usize;
    fs::write(&path, vec![b' '; len - 1]).unwrap();
    let status = server.status();
    assert_eq!(status.cached_providers, 1);
    assert!(
        status
            .cache_error
            .as_deref()
            .is_some_and(|error| error.contains("size")),
        "{:?}",
        status.cache_error
    );
    assert!(
        !server
            .providers()
            .unwrap()
            .into_iter()
            .find(|provider| provider.id == "alpha")
            .unwrap()
            .cached
    );
    assert!(matches!(server.provider("alpha"), Err(AiError::Cache(_))));
    let unfiltered = server.models(&ModelFilter::default()).unwrap();
    assert!(
        unfiltered
            .iter()
            .all(|record| record.provider_id != "alpha"),
        "corrupt shard must not break unscoped model search"
    );
    assert!(matches!(
        server.models(&ModelFilter {
            provider: Some("alpha".into()),
            ..ModelFilter::default()
        }),
        Err(AiError::Cache(_))
    ));
    assert!(matches!(
        pollster::block_on(server.refresh_provider("alpha"))
            .unwrap()
            .outcome,
        RefreshOutcome::Refreshed
    ));
    assert_eq!(server.status().cached_providers, 2);
    assert!(server.status().cache_error.is_none());
}

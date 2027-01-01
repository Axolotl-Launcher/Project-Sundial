// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;
use std::fs;
use std::sync::{Arc, Mutex};

use axlauncher_network_spi::{FetchError, Network};
use axlauncher_storage::{DataPath, ManagedFile};

use super::*;
use crate::{AiServer, INDEX_URL, MAX_CACHE_BYTES, ModelFilter, PROVIDERS_URL};

#[derive(Clone, Default)]
struct FakeNetwork {
    responses: Arc<Mutex<HashMap<String, Result<Vec<u8>, FetchError>>>>,
}

impl FakeNetwork {
    fn set(&self, url: &str, body: impl Into<Vec<u8>>) {
        self.responses
            .lock()
            .unwrap()
            .insert(url.to_owned(), Ok(body.into()));
    }

    fn fail(&self, url: &str) {
        self.responses
            .lock()
            .unwrap()
            .insert(url.to_owned(), Err(FetchError::Fatal("offline".into())));
    }
}

impl Network for FakeNetwork {
    async fn fetch(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        self.responses
            .lock()
            .unwrap()
            .get(url)
            .cloned()
            .unwrap_or_else(|| Err(FetchError::Fatal(format!("no response for {url}"))))
    }
}

struct Fixture {
    _root: tempfile::TempDir,
    data: DataDir,
    network: FakeNetwork,
    server: AiServer<FakeNetwork>,
}

fn provider_body(id: &str) -> String {
    format!(
        r#"{{"id":"{id}","name":"{id}","models":{{"model":{{"id":"model","type":"chat","name":"Model"}}}}}}"#
    )
}

fn hash(body: &str) -> String {
    sha256_hex(body.as_bytes())[..16].to_owned()
}

fn index_with(entries: &[(&str, &str, usize)]) -> String {
    let mut providers = String::new();
    for (id, hash, bytes) in entries {
        if !providers.is_empty() {
            providers.push(',');
        }
        providers.push_str(&format!(
            r#""{id}":{{"id":"{id}","name":"{id}","env":["KEY"],"hash":"{hash}","bytes":{bytes},"model_count":1,"types":["chat"]}}"#
        ));
    }
    format!(r#"{{"version":1,"providers":{{{providers}}}}}"#)
}

fn provider_url(id: &str) -> String {
    format!("{PROVIDERS_URL}{id}.json")
}

fn fixture() -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let network = FakeNetwork::default();
    let alpha = provider_body("alpha");
    let beta = provider_body("beta");
    network.set(
        INDEX_URL,
        index_with(&[
            ("alpha", &hash(&alpha), alpha.len()),
            ("beta", &hash(&beta), beta.len()),
        ]),
    );
    network.set(&provider_url("alpha"), alpha);
    network.set(&provider_url("beta"), beta);
    let server = AiServer::new(&data, network.clone());
    Fixture {
        _root: root,
        data,
        network,
        server,
    }
}

fn refreshed() -> Fixture {
    let fixture = fixture();
    pollster::block_on(fixture.server.refresh_all()).unwrap();
    fixture
}

fn store(fixture: &Fixture) -> CacheStore {
    CacheStore::new(&fixture.data)
}

#[test]
fn failed_provider_refresh_preserves_last_good_cache() {
    let fixture = refreshed();
    let digest = store(&fixture).read_manifest().unwrap().providers["alpha"]
        .sha256
        .clone();
    fixture.network.set(
        INDEX_URL,
        index_with(&[("alpha", "0000000000000000", 9999)]),
    );
    pollster::block_on(fixture.server.refresh_index()).unwrap();
    fixture.network.fail(&provider_url("alpha"));
    let result = pollster::block_on(fixture.server.refresh_provider("alpha"));
    assert!(matches!(result, Err(AiError::Network(_))));
    let manifest = store(&fixture).read_manifest().unwrap();
    assert_eq!(manifest.providers["alpha"].sha256, digest);
    assert!(store(&fixture).read_provider("alpha", &manifest).is_ok());
    assert_eq!(fixture.server.status().cached_providers, 1);
}

#[test]
fn changed_index_keeps_last_good_shard_stale() {
    let fixture = refreshed();
    fixture.network.set(
        INDEX_URL,
        index_with(&[("alpha", "0000000000000000", 9999)]),
    );
    pollster::block_on(fixture.server.refresh_index()).unwrap();
    let provider = fixture
        .server
        .providers()
        .unwrap()
        .into_iter()
        .find(|provider| provider.id == "alpha")
        .unwrap();
    assert!(provider.cached && provider.stale);
    assert_eq!(fixture.server.model("alpha", "model").unwrap().id, "model");
}

#[test]
fn corrupt_cached_shard_is_reported_skipped_and_repaired() {
    let fixture = refreshed();
    let manifest = store(&fixture).read_manifest().unwrap();
    let digest = &manifest.providers["alpha"].sha256;
    let path =
        ManagedFile::AiServerProvider("alpha", digest).path(fixture.data.path(DataPath::AiServer));
    let len = fs::metadata(&path).unwrap().len() as usize;
    fs::write(&path, vec![b' '; len - 1]).unwrap();
    let status = fixture.server.status();
    assert_eq!(status.cached_providers, 1);
    assert!(
        status
            .cache_error
            .as_deref()
            .is_some_and(|e| e.contains("size"))
    );
    assert!(matches!(
        fixture.server.provider("alpha"),
        Err(AiError::Cache(_))
    ));
    let all = fixture.server.models(&ModelFilter::default()).unwrap();
    assert!(all.iter().all(|record| record.provider_id != "alpha"));
    let filtered = fixture.server.models(&ModelFilter {
        provider: Some("alpha".into()),
        ..ModelFilter::default()
    });
    assert!(matches!(filtered, Err(AiError::Cache(_))));
    pollster::block_on(fixture.server.refresh_provider("alpha")).unwrap();
    assert_eq!(fixture.server.status().cached_providers, 2);
}

#[test]
fn cache_budget_rejects_oversized_index_publication() {
    let fixture = refreshed();
    let mut manifest = store(&fixture).read_manifest().unwrap();
    manifest.providers.get_mut("alpha").unwrap().bytes = MAX_CACHE_BYTES;
    store(&fixture).write_manifest(&manifest).unwrap();
    let alpha = provider_body("alpha");
    let beta = provider_body("beta");
    fixture.network.set(
        INDEX_URL,
        index_with(&[
            ("alpha", &hash(&alpha), alpha.len()),
            ("beta", &hash(&beta), beta.len()),
        ]),
    );
    let result = pollster::block_on(fixture.server.refresh_index());
    assert!(matches!(result, Err(AiError::CacheBudget { .. })));
}

#[test]
fn pruning_removes_orphaned_artifacts() {
    let fixture = refreshed();
    let store = store(&fixture);
    let manifest = store.read_manifest().unwrap();
    let index = "c".repeat(64);
    let provider = "d".repeat(64);
    store.write_index(&index, b"orphan").unwrap();
    store
        .write_provider("orphan", &provider, b"orphan")
        .unwrap();
    store.prune_unreferenced(&manifest).unwrap();
    let orphan_index = ManagedFile::AiServerIndex(&index).path(store.root());
    let orphan_provider = ManagedFile::AiServerProvider("orphan", &provider).path(store.root());
    assert!(!orphan_index.exists());
    assert!(!orphan_provider.exists());
    let alpha = ManagedFile::AiServerProvider("alpha", &manifest.providers["alpha"].sha256)
        .path(store.root());
    assert!(alpha.exists());
}

#[test]
fn two_instances_refresh_shared_cache_concurrently() {
    let fixture = fixture();
    let second = AiServer::new(&fixture.data, fixture.network.clone());
    let (first, second_result) = pollster::block_on(async {
        futures::join!(fixture.server.refresh_all(), second.refresh_all())
    });
    assert_eq!(first.unwrap().total, 2);
    assert_eq!(second_result.unwrap().total, 2);
    let status = second.status();
    assert!(status.cache_error.is_none());
    assert_eq!(status.cached_providers, 2);
}

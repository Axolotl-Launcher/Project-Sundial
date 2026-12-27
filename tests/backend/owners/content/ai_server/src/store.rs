// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs;

use axlauncher_storage::{DataDir, DataPath, ManagedFile};

use super::*;

const INDEX: &[u8] = br#"{"version":1,"providers":{"alpha":{"id":"alpha","name":"Alpha","env":["KEY"],"bytes":95,"model_count":1,"types":["chat"]}}}"#;
const PROVIDER: &[u8] =
    br#"{"id":"alpha","name":"Alpha","env":["KEY"],"models":{"m":{"id":"m","type":"chat","name":"M"}}}"#;

fn store() -> (tempfile::TempDir, DataDir, CacheStore) {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let store = CacheStore::new(&data);
    (root, data, store)
}

fn manifest_with_index() -> Manifest {
    Manifest {
        schema: MANIFEST_SCHEMA,
        source: SOURCE.into(),
        index: Some(Artifact {
            fetched_at: 1,
            sha256: sha256_hex(INDEX),
            bytes: INDEX.len() as u64,
            version: Some(1),
            upstream_hash: None,
        }),
        providers: BTreeMap::new(),
    }
}

#[test]
fn managed_files_live_under_the_ai_server_cache_root() {
    let (root, data, store) = store();
    let base = root.path().join("cache").join("ai-server");
    assert_eq!(data.path(DataPath::AiServer), base);
    assert_eq!(store.root(), base);
    assert_eq!(
        ManagedFile::AiServerManifest.path(store.root()),
        base.join("manifest.json")
    );
    assert_eq!(
        ManagedFile::AiServerIndex.path(store.root()),
        base.join("index.json")
    );
    assert_eq!(
        ManagedFile::AiServerProvider("wafer.ai").path(store.root()),
        base.join("providers").join("wafer.ai.json")
    );
    assert!(matches!(
        store.provider_path("../escape"),
        Err(AiError::InvalidProviderId(_))
    ));
}

#[test]
fn missing_cache_is_empty_while_written_index_round_trips_and_is_verified() {
    let (_root, _data, store) = store();
    let manifest = store.read_manifest().unwrap();
    assert!(manifest.index.is_none());
    assert!(matches!(store.read_index(), Err(AiError::IndexUnavailable)));

    let mut manifest = manifest_with_index();
    store.write_index(INDEX).unwrap();
    store.write_manifest(&manifest).unwrap();
    let (index, read_manifest) = store.read_index().unwrap();
    assert_eq!(index.version, 1);
    assert_eq!(read_manifest.index.unwrap().bytes, INDEX.len() as u64);

    let path = ManagedFile::AiServerIndex.path(store.root());
    fs::write(&path, b"tampered").unwrap();
    assert!(matches!(store.read_index(), Err(AiError::Cache(_))));

    manifest.index.as_mut().unwrap().version = Some(2);
    store.write_index(INDEX).unwrap();
    store.write_manifest(&manifest).unwrap();
    assert!(matches!(store.read_index(), Err(AiError::Cache(_))));
}

#[test]
fn provider_reads_verify_manifest_bytes_and_hash() {
    let (_root, _data, store) = store();
    let mut manifest = manifest_with_index();
    store.write_index(INDEX).unwrap();
    store.write_provider("alpha", PROVIDER).unwrap();
    manifest.providers.insert(
        "alpha".into(),
        ProviderArtifact {
            fetched_at: 2,
            sha256: sha256_hex(PROVIDER),
            bytes: PROVIDER.len() as u64,
            upstream_hash: Some("hash".into()),
            model_count: Some(1),
        },
    );
    store.write_manifest(&manifest).unwrap();

    assert!(store.provider_file_present("alpha", &manifest));
    let document = store.read_provider("alpha", &manifest).unwrap();
    assert_eq!(document.id, "alpha");
    assert_eq!(
        store.read_provider("beta", &manifest).unwrap_err(),
        AiError::ProviderNotCached("beta".into())
    );

    let path = ManagedFile::AiServerProvider("alpha").path(store.root());
    fs::write(&path, b"{\"id\":\"alpha\"}").unwrap();
    assert!(matches!(
        store.read_provider("alpha", &manifest),
        Err(AiError::Cache(_))
    ));
    assert!(!store.provider_file_present("alpha", &manifest));
}

#[test]
fn corrupt_or_unsupported_manifests_return_cache_errors() {
    let (_root, _data, store) = store();
    let path = ManagedFile::AiServerManifest.path(store.root());
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, b"not json").unwrap();
    assert!(matches!(store.read_manifest(), Err(AiError::Cache(_))));
    fs::write(
        &path,
        br#"{"schema":99,"source":"x","index":null,"providers":{}}"#,
    )
    .unwrap();
    assert!(matches!(store.read_manifest(), Err(AiError::Cache(_))));
    // Updates rebuild a corrupt manifest instead of remaining stuck.
    assert!(store.manifest_for_update().index.is_none());
}

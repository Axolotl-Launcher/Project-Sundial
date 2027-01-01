// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_lab_minecraft::LATEST_JAVA_VERSION;
use axlauncher_storage::{DataDir, RunMode};
use std::fs;
use std::thread;

fn data_root(directory: &tempfile::TempDir) -> Result<DataRoot, String> {
    DataDir::isolated(directory.path())
        .map(Into::into)
        .map_err(|error| error.to_string())
}

#[test]
fn bundle_is_reused_per_data_root_and_separate_across_roots() -> Result<(), String> {
    let first_dir = tempfile::tempdir().map_err(|error| error.to_string())?;
    let root = data_root(&first_dir)?;
    let first = bundle(&root)?;
    let second = bundle(&root)?;
    assert!(Arc::ptr_eq(&first, &second));
    let items = first
        .resources()
        .items(LATEST_JAVA_VERSION)
        .map_err(|error| error.to_string())?;
    assert!(items.iter().any(|item| item.id == "minecraft:dirt"));

    let other_dir = tempfile::tempdir().map_err(|error| error.to_string())?;
    let other = bundle(&data_root(&other_dir)?)?;
    assert!(!Arc::ptr_eq(&first, &other));
    Ok(())
}

#[test]
fn roots_with_the_same_identity_but_different_caches_stay_separate() -> Result<(), String> {
    let directory = tempfile::tempdir().map_err(|error| error.to_string())?;
    let data = directory.path().join("data");
    fs::create_dir_all(&data).map_err(|error| error.to_string())?;
    let first_dir = DataDir::from_resolved_roots(
        RunMode::Isolated,
        data.clone(),
        data.join("workspace"),
        data.join("cache-first"),
        data.join("tmp-first"),
    )
    .map_err(|error| error.to_string())?;
    let second_dir = DataDir::from_resolved_roots(
        RunMode::Isolated,
        data.clone(),
        data.join("workspace"),
        data.join("cache-second"),
        data.join("tmp-second"),
    )
    .map_err(|error| error.to_string())?;
    let first_root: DataRoot = first_dir.into();
    let second_root: DataRoot = second_dir.into();
    let first = bundle(&first_root)?;
    let second = bundle(&second_root)?;
    assert!(!Arc::ptr_eq(&first, &second));
    assert!(first.resources().root().starts_with(first_root.cache()));
    assert!(second.resources().root().starts_with(second_root.cache()));
    Ok(())
}

#[test]
fn concurrent_bundle_calls_share_one_instance() -> Result<(), String> {
    let directory = tempfile::tempdir().map_err(|error| error.to_string())?;
    let root = Arc::new(data_root(&directory)?);
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let root = Arc::clone(&root);
            thread::spawn(move || bundle(root.as_ref()))
        })
        .collect();
    let mut bundles = Vec::new();
    for handle in handles {
        bundles.push(handle.join().map_err(|_| "thread panicked".to_owned())??);
    }
    for bundle in &bundles[1..] {
        assert!(Arc::ptr_eq(&bundles[0], bundle));
    }
    Ok(())
}

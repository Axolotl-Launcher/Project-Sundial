// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::desktop::content_catalog::Provider;
use crate::desktop::curseforge::{File, FileDependency};

fn file(dependencies: Vec<FileDependency>) -> File {
    File {
        id: 5_000_001,
        mod_id: 238_222,
        game_id: 432,
        display_name: "Example 1.0".into(),
        file_name: "example-1.0.jar".into(),
        file_length: 3,
        download_url: None,
        is_available: true,
        game_versions: vec!["1.21.1".into(), "NeoForge".into()],
        file_date: Some("2026-02-01T00:00:00Z".into()),
        file_fingerprint: None,
        release_type: None,
        download_count: None,
        is_server_pack: None,
        server_pack_file_id: None,
        sortable_game_versions: Vec::new(),
        dependencies,
        hashes: Vec::new(),
    }
}

fn relation(mod_id: u32, relation_type: u8) -> FileDependency {
    FileDependency {
        mod_id,
        relation_type,
    }
}

#[test]
fn only_required_relations_become_dependencies() {
    let published = [
        relation(306_612, 3),
        relation(32_274, 1),
        relation(223_794, 2),
        relation(419_699, 4),
        relation(60_089, 5),
        relation(351_725, 6),
        relation(348_521, 3),
    ];
    let required =
        crate::desktop::content_catalog::model::Relations::curseforge(&published).required;
    assert_eq!(
        required
            .iter()
            .filter_map(|dependency| dependency.project_id.as_deref())
            .collect::<Vec<_>>(),
        ["306612", "348521"]
    );
    assert!(required.iter().all(|dependency| {
        dependency.provider == Provider::CurseForge && dependency.version_id.is_none()
    }));
}

#[test]
fn curseforge_files_carry_their_required_dependencies() {
    let versions = client_versions(vec![file(vec![relation(306_612, 3), relation(1, 2)])]);
    assert_eq!(
        versions[0].dependencies,
        [RequiredDependency {
            provider: Provider::CurseForge,
            project_id: Some("306612".into()),
            version_id: None,
        }]
    );
    assert_eq!(versions[0].loaders, ["neoforge"]);
}

fn page(request: PageRequest, total: u32, items: Vec<File>) -> Page<File> {
    let mut page: Page<File> = serde_json::from_value(serde_json::json!({
        "data": [], "pagination": {"index": request.index(), "pageSize": request.size(),
            "totalCount": total, "resultCount": items.len()}
    }))
    .unwrap();
    page.items = items;
    page
}

fn loader_page(loader: ModLoaderType, request: PageRequest) -> Page<File> {
    use crate::desktop::curseforge::FileReleaseType;
    let release = || {
        let mut item = file(vec![relation(1, 3)]);
        item.game_versions.truncate(1);
        item.release_type = Some(FileReleaseType::Release);
        item
    };
    if loader == ModLoaderType::Fabric {
        let mut fallback = release();
        fallback.id = 1;
        return page(request, 2, vec![release(), fallback]);
    }
    if request.index() != 0 {
        return page(request, 51, vec![release()]);
    }
    let previews = (0..50)
        .map(|i| {
            let mut preview = release();
            preview.id = i + 10;
            preview.release_type = Some(FileReleaseType::Beta);
            preview
        })
        .collect();
    page(request, 51, previews)
}

#[tokio::test]
async fn curseforge_scans_each_loader_and_merges_unmarked_files() {
    let target = super::super::search_target("1.21.1", Some("quilt"));
    let requests = std::cell::RefCell::new(Vec::new());
    let winner = required("238222", &target, async |id, request, filters| {
        assert_eq!(id, 238222);
        assert_eq!(filters.game_version.as_deref(), Some("1.21.1"));
        let loader = filters.loader.unwrap();
        requests.borrow_mut().push((loader, request.index()));
        Ok(loader_page(loader, request))
    })
    .await
    .unwrap()
    .unwrap();
    assert_eq!(winner.id, "5000001");
    assert_eq!(winner.loaders, ["fabric", "quilt"]);
    assert_eq!(winner.dependencies.len(), 1);
    assert_eq!(
        requests.into_inner(),
        [
            (ModLoaderType::Quilt, 0),
            (ModLoaderType::Quilt, 50),
            (ModLoaderType::Fabric, 0)
        ]
    );
}

#[test]
fn checked_page_accepts_the_final_accessible_page_beyond_the_result_window() {
    let request = PageRequest::new(9_950, 50).unwrap();
    let files = (0..50).map(|_| file(vec![])).collect();
    let (files, next) = checked_page(page(request, 10_001, files), request).unwrap();
    assert_eq!(files.len(), 50);
    assert!(next.is_none());
    let request = PageRequest::new(0, 50).unwrap();
    assert!(checked_page(page(request, 2, vec![]), request).is_err());
    let (files, next) = checked_page(page(request, 1, vec![file(vec![])]), request).unwrap();
    assert_eq!(files.len(), 1);
    assert!(next.is_none());
}

async fn first_page(request: PageRequest) -> Result<Page<File>, CatalogError> {
    if request.index() > 0 {
        return std::future::pending().await;
    }
    Ok(page(request, 2, vec![file(vec![])]))
}

#[tokio::test]
async fn curseforge_rejects_incomplete_and_stalled_continuations() {
    use futures::FutureExt;
    let target = super::super::search_target("1.21.1", None);
    let stalled = required("238222", &target, async |_, _, _| {
        Ok(page(PageRequest::new(0, 50)?, 2, vec![file(vec![])]))
    })
    .await;
    assert!(stalled.is_err());
    let failed = required("238222", &target, async |_, request, _| {
        (request.index() == 0)
            .then(|| page(request, 2, vec![file(vec![])]))
            .ok_or(CatalogError::InvalidResponse)
    })
    .await;
    assert!(failed.is_err());
    let requests = std::cell::Cell::new(0);
    let lookup = required("238222", &target, async |_, request, _| {
        requests.set(requests.get() + 1);
        first_page(request).await
    });
    assert!(lookup.now_or_never().is_none());
    assert_eq!(requests.get(), 2);
    let empty = required("238222", &target, async |_, request, _| {
        Ok(page(request, 0, vec![]))
    })
    .await;
    assert!(empty.unwrap().is_none());
    let missing = required("238222", &target, async |_, request, _| {
        Ok(page(request, 1, vec![]))
    })
    .await;
    assert!(missing.is_err());
}

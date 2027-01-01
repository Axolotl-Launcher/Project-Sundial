// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[tokio::test]
async fn dropping_a_catalog_query_stops_the_provider_future() {
    let (start, started) = tokio::sync::oneshot::channel();
    let (alive, stopped) = tokio::sync::oneshot::channel::<()>();
    let query = tokio::spawn(blocking_catalog(move || async move {
        let _alive = alive;
        start.send(()).unwrap();
        std::future::pending::<Result<(), String>>().await
    }));
    started.await.unwrap();
    query.abort();
    let completion = tokio::time::timeout(Duration::from_secs(5), stopped).await;
    assert!(completion.unwrap().is_err());
}

#[test]
fn april_fools_snapshots_get_their_own_kind() {
    assert_eq!(
        display_kind("26w14a", "snapshot"),
        MinecraftVersionKind::AprilFools
    );
    assert_eq!(
        display_kind("24w14potato", "snapshot"),
        MinecraftVersionKind::AprilFools
    );
    assert_eq!(
        display_kind("26.4-snapshot-10", "snapshot"),
        MinecraftVersionKind::Snapshot
    );
}

#[test]
fn historical_releases_share_one_ancient_kind() {
    assert_eq!(
        display_kind("b1.7.3", "old_beta"),
        MinecraftVersionKind::Ancient
    );
    assert_eq!(
        display_kind("rd-132211", "old_alpha"),
        MinecraftVersionKind::Ancient
    );
}

#[test]
fn pre_releases_and_candidates_keep_distinct_kinds() {
    assert_eq!(
        display_kind("26.1-pre-1", "snapshot"),
        MinecraftVersionKind::PreRelease
    );
    assert_eq!(
        display_kind("1.21.6-rc1", "snapshot"),
        MinecraftVersionKind::ReleaseCandidate
    );
}

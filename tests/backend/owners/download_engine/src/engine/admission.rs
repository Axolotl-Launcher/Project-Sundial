// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::SourceResources;
use crate::{
    DownloadEngine, DownloadPolicy,
    profile::Profile,
    retry_tests::{PRIMARY, job},
};
use axlauncher_network_spi::{DownloadHost, HostKind};
use std::num::NonZeroUsize;
use std::path::Path;

const MIB: u64 = 1 << 20;

fn profile(
    engine: &DownloadEngine,
    size: u64,
    kind: HostKind,
    limit: usize,
    verified: bool,
) -> Profile {
    let resources = SourceResources::new(
        &engine.policy,
        &engine.resources,
        &engine.hosts,
        &engine.connection_shares,
        None,
    );
    let host = DownloadHost {
        kind,
        limit: NonZeroUsize::new(limit).unwrap(),
    };
    let origin = url::Url::parse(PRIMARY).unwrap().origin();
    resources.profile(
        job(Path::new("game.jar"), &[PRIMARY], size),
        host,
        &origin,
        verified,
    )
}

#[test]
fn a_large_verified_download_grows_with_size_but_never_exceeds_the_route() {
    let engine = DownloadEngine::default();
    for (size, expected) in [
        (MIB, 1),
        (MIB + 1, 4),
        (2 * MIB, 8),
        (4 * MIB, 16),
        (16 * MIB - 1, 16),
        (16 * MIB, 32),
        (24 * MIB - 1, 32),
        (24 * MIB, 48),
        (32 * MIB - 1, 48),
        (32 * MIB, 64),
        (1024 * MIB, 64),
    ] {
        let official = profile(&engine, size, HostKind::Mojang, 64, true);
        let content = profile(&engine, size, HostKind::ContentCdn, 256, true);
        assert_eq!(official.parallelism, expected);
        assert_eq!(content.parallelism, expected);
    }
    assert_eq!(
        profile(&engine, 64 * MIB, HostKind::Other, 16, true).parallelism,
        16
    );
    assert_eq!(
        profile(&engine, 64 * MIB, HostKind::Mcim, 4, true).parallelism,
        2
    );
}

#[test]
fn a_new_file_respects_live_connection_and_bandwidth_settings() {
    let engine = DownloadEngine::new(DownloadPolicy {
        connections: NonZeroUsize::new(2).unwrap(),
        connections_per_file: NonZeroUsize::new(40).unwrap(),
        connections_per_host: NonZeroUsize::new(28).unwrap(),
        ..DownloadPolicy::default()
    });
    let current = || profile(&engine, 64 * MIB, HostKind::Mojang, 64, true);
    assert_eq!(current().parallelism, 2);
    engine.set_connection_limit(NonZeroUsize::new(100).unwrap());
    assert_eq!(current().parallelism, 28);
    engine.set_speed_limit(std::num::NonZeroU64::new(MIB));
    assert_eq!(current().parallelism, 4);
    assert!(!current().parallel_start);
    engine.set_speed_limit(None);
    assert_eq!(current().parallelism, 28);
    assert!(current().parallel_start);
    engine.set_connection_limit(NonZeroUsize::new(6).unwrap());
    assert_eq!(current().parallelism, 6);
}

#[test]
fn simultaneous_first_requests_need_a_digest_and_a_supported_cdn() {
    let engine = DownloadEngine::default();
    for (host, digest) in [
        (HostKind::Mojang, false),
        (HostKind::Other, true),
        (HostKind::Mcim, true),
    ] {
        let ordinary = profile(&engine, 4 * MIB, host, 64, digest);
        assert!(!ordinary.parallel_start);
        assert!(ordinary.parallelism <= 4);
    }
    assert!(profile(&engine, 4 * MIB, HostKind::ContentCdn, 64, true).parallel_start);
}

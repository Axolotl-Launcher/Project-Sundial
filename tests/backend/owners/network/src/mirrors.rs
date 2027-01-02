// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const BMCLAPI: &str = "bmclapi.example.invalid";
const MCIM: &str = "mcim.example.invalid";
const ALIYUN: &str = "aliyun.example.invalid";

fn configured() -> MirrorSettings {
    MirrorSettings {
        hosts: MirrorHosts {
            bmclapi: BMCLAPI.parse::<ServiceHost>().ok(),
            mcim: MCIM.parse::<ServiceHost>().ok(),
            aliyun: ALIYUN.parse::<ServiceHost>().ok(),
        },
        ..MirrorSettings::default()
    }
}

#[test]
fn aliyun_maps_both_maven_central_origins_and_uses_its_own_preference() {
    let path = "org/example/library/1.0/name%20with%20spaces.jar";
    for host in ["repo.maven.apache.org", "repo1.maven.org"] {
        let original = format!("https://{host}/maven2/{path}");
        let expected = format!("https://{ALIYUN}/repository/public/{path}");
        assert_eq!(
            Mirrors::new(configured()).alternate(&original, FetchKind::File),
            Some(Alternate {
                url: expected.clone(),
                preferred: false
            }),
        );
        let mirrors = Mirrors::new(MirrorSettings {
            metadata: MirrorPreference::OfficialOnly,
            files: MirrorPreference::OfficialOnly,
            maven_central: MirrorPreference::MirrorPreferred,
            ..configured()
        });
        let preferred = Some(Alternate {
            url: expected,
            preferred: true,
        });
        assert_eq!(mirrors.alternate(&original, FetchKind::Metadata), preferred);
        assert_eq!(mirrors.alternate(&original, FetchKind::File), preferred);
    }
}

#[test]
fn aliyun_can_be_disabled_while_bmclapi_is_preferred() {
    let mirrors = Mirrors::new(MirrorSettings {
        metadata: MirrorPreference::MirrorPreferred,
        files: MirrorPreference::MirrorPreferred,
        maven_central: MirrorPreference::OfficialOnly,
        ..configured()
    });
    let central = "https://repo.maven.apache.org/maven2/org/example/library.jar";
    let minecraft = "https://libraries.minecraft.net/org/example/library.jar";
    assert_eq!(mirrors.alternate(central, FetchKind::File), None);
    assert_eq!(mirrors.alternate(central, FetchKind::Metadata), None);
    assert!(
        mirrors
            .alternate(minecraft, FetchKind::File)
            .unwrap()
            .preferred
    );
}

#[test]
fn aliyun_only_rewrites_public_maven_central_artifact_paths() {
    let mirrors = Mirrors::new(configured());
    for url in [
        "https://repo.maven.apache.org/maven2/",
        "https://repo.maven.apache.org/maven20/org/example.jar",
        "https://repo1.maven.org/maven2/org/example.jar?token=private",
        "https://repo1.maven.org.evil.example/maven2/org/example.jar",
        "http://repo1.maven.org/maven2/org/example.jar",
    ] {
        assert_eq!(mirrors.alternate(url, FetchKind::File), None, "{url}");
    }
}

#[test]
fn bmclapi_maps_game_assets_and_java_runtime() {
    assert_bmclapi_routes(&[
        (
            "piston-meta.mojang.com/mc/game/version_manifest_v2.json",
            "/mc/game/version_manifest_v2.json",
        ),
        (
            "piston-meta.mojang.com/v1/packages/hash/version.json",
            "/v1/packages/hash/version.json",
        ),
        (
            "piston-data.mojang.com/v1/objects/hash/client.jar",
            "/v1/objects/hash/client.jar",
        ),
        (
            "resources.download.minecraft.net/ab/abcdef",
            "/assets/ab/abcdef",
        ),
        (
            "libraries.minecraft.net/org/example/one.jar",
            "/maven/org/example/one.jar",
        ),
        (
            "launchermeta.mojang.com/v1/products/java-runtime/hash/all.json",
            "/v1/products/java-runtime/hash/all.json",
        ),
        (
            "authlib-injector.yushi.moe/artifact/56/agent.jar",
            "/mirrors/authlib-injector/artifact/56/agent.jar",
        ),
    ]);
}

#[test]
fn bmclapi_maps_supported_loader_paths() {
    assert_bmclapi_routes(&[
        (
            "maven.minecraftforge.net/net/minecraftforge/forge/installer.jar",
            "/maven/net/minecraftforge/forge/installer.jar",
        ),
        (
            "files.minecraftforge.net/maven/net/minecraftforge/forge/installer.jar",
            "/maven/net/minecraftforge/forge/installer.jar",
        ),
        (
            "files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json",
            "/maven/net/minecraftforge/forge/promotions_slim.json",
        ),
        (
            "maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml",
            "/maven/net/neoforged/neoforge/maven-metadata.xml",
        ),
        (
            "meta.fabricmc.net/v2/versions/loader/1.21",
            "/fabric-meta/v2/versions/loader/1.21",
        ),
        (
            "maven.fabricmc.net/net/fabricmc/fabric-loader/loader.jar",
            "/maven/net/fabricmc/fabric-loader/loader.jar",
        ),
    ]);
}

fn assert_bmclapi_routes(routes: &[(&str, &str)]) {
    let mirrors = Mirrors::new(configured());
    for (original, expected) in routes {
        let route = mirrors
            .alternate(&format!("https://{original}"), FetchKind::File)
            .unwrap();
        assert_eq!(route.url, format!("https://{BMCLAPI}{expected}"));
        assert!(!route.preferred);
    }
}

#[test]
fn mcim_preserves_escaped_file_paths() {
    let routes = [
        (
            "cdn.modrinth.com/data/project/versions/id/name%20with%20spaces.jar",
            "/data/project/versions/id/name%20with%20spaces.jar",
        ),
        ("edge.forgecdn.net/files/1/2/mod.jar", "/files/1/2/mod.jar"),
    ];
    let mirrors = Mirrors::new(MirrorSettings {
        metadata: MirrorPreference::MirrorPreferred,
        files: MirrorPreference::MirrorPreferred,
        ..configured()
    });
    for (original, expected) in routes {
        let route = mirrors
            .alternate(&format!("https://{original}"), FetchKind::File)
            .unwrap();
        assert_eq!(route.url, format!("https://{MCIM}{expected}"));
        assert!(!route.preferred);
    }
}

#[test]
fn unmatched_or_credential_bearing_file_urls_remain_direct() {
    let mirrors = Mirrors::new(configured());
    for url in [
        "https://api.curseforge.com/v1/mods/238222/files",
        "https://api.modrinth.com/v3/project/a",
        "https://api.curseforge.com/v10/mods/1",
        "https://cdn.modrinth.com/data/a/b.jar?signature=secret",
        "https://name:password@cdn.modrinth.com/data/file.jar",
        "https://cdn.modrinth.com:8080/data/file.jar",
        "https://meta.legacyfabric.net/v2/versions/loader/1.8.9",
        "https://meta.quiltmc.org/v3/versions/loader/1.21",
        "https://launchermeta.mojang.com/unrelated",
        "https://mcim.example.invalid/data/mod.jar",
        "https://cdn.modrinth.com.example.invalid/data/mod.jar",
    ] {
        assert_eq!(mirrors.alternate(url, FetchKind::File), None, "{url}");
    }
}

#[test]
fn metadata_and_files_use_independent_preferences() {
    let mirrors = Mirrors::new(MirrorSettings {
        metadata: MirrorPreference::MirrorPreferred,
        files: MirrorPreference::OfficialOnly,
        content_files: MirrorPreference::OfficialOnly,
        ..configured()
    });
    let url = "https://maven.minecraftforge.net/net/minecraftforge/forge/example.jar";
    assert!(
        mirrors
            .alternate(url, FetchKind::Metadata)
            .unwrap()
            .preferred
    );
    assert_eq!(mirrors.alternate(url, FetchKind::File), None);
    let mcim = "https://cdn.modrinth.com/data/example.jar";
    assert_eq!(mirrors.alternate(mcim, FetchKind::File), None);
}

#[test]
fn repeated_errors_on_an_admitting_origin_do_not_promote_a_fallback() {
    let book = std::sync::Arc::new(crate::health::Book::default());
    let mirrors = Mirrors::new(configured());
    let url = "https://cdn.modrinth.com/data/pack/file";
    for _ in 0..7 {
        book.admit(url, false)
            .unwrap()
            .record(std::time::Duration::from_secs(4), None);
    }
    for _ in 0..3 {
        book.observe(
            url,
            axlauncher_network_spi::DownloadObservation::AttemptTimeout(0),
        );
    }
    assert!(book.snapshot(url).degraded);
    let items = mirrors.candidates(&book, &[url], FetchKind::File, None);
    assert_eq!(items[0].gate, Gate::Ready);
    assert_eq!(items[0].role, Role::Original);
    assert_eq!(items[1].tier, Tier::Fallback);
}
#[test]
fn opening_an_origin_promotes_its_fallback() {
    let book = crate::health::Book::default();
    let m = Mirrors::new(configured());
    let url = "https://cdn.modrinth.com/data/pack/file";
    let candidates = || m.candidates(&book, &[url], FetchKind::File, None);
    assert_eq!(candidates()[1].tier, Tier::Fallback);
    for _ in 0..2 {
        book.observe(
            url,
            axlauncher_network_spi::DownloadObservation::IntegrityMismatch,
        );
    }
    assert_eq!(candidates()[0].role, Role::Mirror);
    assert_eq!(candidates()[0].tier, Tier::Primary);
}
#[test]
fn fallback_stays_available_until_a_half_open_origin_actually_recovers() {
    let book = std::sync::Arc::new(crate::health::Book::default());
    let mirrors = Mirrors::new(configured());
    let url = "https://cdn.modrinth.com/data/pack/file";
    let candidates = || mirrors.candidates(&book, &[url], FetchKind::File, None);
    for _ in 0..5 {
        book.observe(
            url,
            axlauncher_network_spi::DownloadObservation::AttemptTimeout(0),
        );
    }
    book.probe_earliest(url);
    let probe = book.admit(url, false).unwrap();
    let items = candidates();
    assert_eq!(items[0].gate, Gate::Probe);
    assert_eq!(items[1].role, Role::Mirror);
    assert_eq!(items[1].tier, Tier::Primary);
    probe.record(std::time::Duration::from_millis(20), None);
    assert_eq!(candidates()[1].tier, Tier::Fallback);
}
#[tokio::test]
async fn automatic_routing_keeps_unsigned_installation_sources_official_on_failure() {
    for (url, kind) in [
        (
            "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json",
            FetchKind::UnverifiedMetadata,
        ),
        (
            "https://launchermeta.mojang.com/v1/products/java-runtime/hash/all.json",
            FetchKind::UnverifiedMetadata,
        ),
        (
            "https://maven.minecraftforge.net/net/minecraftforge/forge/installer.jar",
            FetchKind::UnverifiedFile,
        ),
        (
            "https://maven.neoforged.net/releases/net/neoforged/neoforge/installer.jar",
            FetchKind::UnverifiedFile,
        ),
        (
            "https://repo.maven.apache.org/maven2/org/example/library.jar",
            FetchKind::UnverifiedFile,
        ),
    ] {
        assert_no_automatic_fallback(url, kind).await;

        let preferred = Mirrors::new(MirrorSettings {
            metadata: MirrorPreference::MirrorPreferred,
            files: MirrorPreference::MirrorPreferred,
            maven_central: MirrorPreference::MirrorPreferred,
            ..configured()
        });
        assert!(preferred.alternate(url, kind).unwrap().preferred);
    }
}

async fn assert_no_automatic_fallback(url: &str, kind: FetchKind) {
    let auto = Mirrors::new(configured());

    let alternate = auto.alternate(url, kind);
    let result = fetch_alternate(url, alternate, async |source| {
        assert_eq!(source, url, "unexpected fallback for {url}");
        Err::<(), _>("official source unavailable")
    })
    .await;
    assert_eq!(result, Err("official source unavailable"));
}

#[test]
fn unset_mirrors_never_add_a_source_and_only_configured_hosts_have_limits() {
    let upstream = "https://resources.download.minecraft.net/ab/abcdef";
    let mirrors = Mirrors::new(MirrorSettings {
        files: MirrorPreference::MirrorPreferred,
        ..MirrorSettings::default()
    });
    assert_eq!(mirrors.alternate(upstream, FetchKind::File), None);
    assert_eq!(
        download_host(Some(&mirrors), MCIM).kind,
        axlauncher_network_spi::HostKind::Other
    );
    assert!(mirrors.buffered_quota(MCIM).is_none());

    let mirrors = Mirrors::new(configured());
    assert_eq!(
        download_host(Some(&mirrors), MCIM).limit.get(),
        MCIM_CONNECTIONS
    );
    assert_eq!(
        mirrors.buffered_quota(MCIM).unwrap().available_permits(),
        MCIM_CONNECTIONS
    );
}

#[test]
fn supplied_hosts_cannot_include_credentials_or_other_url_components() {
    let host = "Mirror.Example.Invalid".parse::<ServiceHost>().unwrap();
    assert_eq!(host.as_ref(), "mirror.example.invalid");
    for value in [
        "mirror.example.invalid/",
        "mirror.example.invalid:443",
        "https://mirror.example.invalid",
        "user:password@mirror.example.invalid",
        "mirror.example.invalid?key=value",
        "mirror..invalid",
        " mirror.example.invalid",
    ] {
        assert!(value.parse::<ServiceHost>().is_err(), "{value}");
    }
}

#[test]
fn official_assets_and_recognized_content_hosts_get_the_large_request_budget() {
    use axlauncher_network_spi::HostKind::{ContentCdn, Mojang, Other};
    for (host, kind, cap) in [
        ("resources.download.minecraft.net", Mojang, 256),
        ("libraries.minecraft.net", Mojang, 64),
        ("cdn.modrinth.com", ContentCdn, 256),
        ("edge.forgecdn.net", ContentCdn, 256),
        ("media.forgecdn.net", ContentCdn, 256),
        ("mediafilez.forgecdn.net", ContentCdn, 256),
        ("cdn.modrinth.com.example.org", Other, 16),
        ("example.org", Other, 16),
    ] {
        let route = download_host(None, host);
        assert_eq!((route.kind, route.limit.get()), (kind, cap), "{host}");
    }
}

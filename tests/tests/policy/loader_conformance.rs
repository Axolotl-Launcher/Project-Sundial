// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Shared conformance tests every loader adapter must satisfy.
//!
//! Each adapter is driven through the `ModLoader` port with a scripted
//! `Network` and the same expectations: capability declarations, listing and
//! resolution errors, path-safe identifiers, inheritance checks, and a profile
//! the installation and launch chain can consume.

use std::collections::BTreeMap;
use std::io::{Cursor, Write};

use axlauncher_domain::minecraft_version::Argument;
use axlauncher_network_spi::{FetchError, Network};
use axlauncher_spi::{
    LoaderError, LoaderKind, LoaderProfile, LoaderRequest, LoaderResolution, ModLoader,
};

#[path = "loader_conformance/capabilities.rs"]
mod capabilities;

const SHA1: &str = "a9993e364706816aba3e25717850c26c9cd0d89d";
const FABRIC: &str = "https://meta.fabricmc.net/v2";
const LEGACY_FABRIC: &str = "https://meta.legacyfabric.net/v2";
const QUILT: &str = "https://meta.quiltmc.org/v3";
const FORGE: &str = "https://maven.minecraftforge.net/net/minecraftforge/forge";
const NEOFORGE: &str = "https://maven.neoforged.net/releases/net/neoforged/neoforge";
const PROMOTIONS: &str =
    "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json";

#[derive(Default)]
struct FakeNetwork {
    responses: BTreeMap<String, Result<Vec<u8>, FetchError>>,
}

impl FakeNetwork {
    fn with(mut self, url: &str, body: impl Into<Vec<u8>>) -> Self {
        self.responses.insert(url.into(), Ok(body.into()));
        self
    }
}

impl Network for FakeNetwork {
    async fn fetch(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        self.responses
            .get(url)
            .cloned()
            .unwrap_or_else(|| Err(FetchError::Fatal(format!("offline: {url}"))))
    }
}

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("test runtime")
        .block_on(future)
}

fn profile_document(id: &str, game: &str, main_class: &str) -> String {
    format!(
        r#"{{"id":"{id}","inheritsFrom":"{game}","mainClass":"{main_class}","arguments":{{"game":["--demo",{{"rules":[{{"action":"allow","features":{{"is_demo_user":true}}}}],"value":["--conditional"]}}],"jvm":["-Xmx2G"]}},"libraries":[{{"name":"net.example:lib:1","downloads":{{"artifact":{{"path":"net/example/lib/1/lib-1.jar","url":"https://maven.example/lib-1.jar","sha1":"{SHA1}","size":4}}}}}}]}}"#
    )
}

fn listing(version: &str) -> String {
    format!(r#"[{{"loader":{{"version":"{version}","stable":true}}}}]"#)
}

fn maven_metadata(versions: &[&str]) -> String {
    let entries: String = versions
        .iter()
        .map(|version| format!("<version>{version}</version>"))
        .collect();
    format!("<metadata><versioning><versions>{entries}</versions></versioning></metadata>")
}

fn installer(game: &str, id: &str) -> Vec<u8> {
    let install = format!(
        r#"{{"spec":1,"version":"{id}","minecraft":"{game}","json":"/version.json","processors":[{{"jar":"net.example:installertools:1","classpath":[],"args":[]}}],"data":{{}}}}"#
    );
    let version = format!(
        r#"{{"id":"{id}","inheritsFrom":"{game}","mainClass":"cpw.mods.bootstraplauncher.BootstrapLauncher","libraries":[]}}"#
    );
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, bytes) in [
        ("install_profile.json", install.as_bytes()),
        ("version.json", version.as_bytes()),
    ] {
        writer.start_file(name, options).expect("entry");
        writer.write_all(bytes).expect("write");
    }
    writer.finish().expect("zip").into_inner()
}

/// The game version and pinned loader version each adapter is exercised with.
fn fixture(kind: LoaderKind) -> (&'static str, &'static str) {
    match kind {
        LoaderKind::Fabric => ("1.21.11", "0.20.1"),
        LoaderKind::LegacyFabric => ("1.8.9", "0.15.1"),
        LoaderKind::Quilt => ("1.21.11", "0.20.0-beta.9"),
        LoaderKind::Forge => ("1.20.1", "47.4.28"),
        LoaderKind::NeoForge => ("1.20.2", "20.2.93"),
        LoaderKind::OptiFine => ("1.21.11", "1.0"),
    }
}

fn network(kind: LoaderKind) -> FakeNetwork {
    let (game, version) = fixture(kind);
    match kind {
        LoaderKind::Fabric | LoaderKind::LegacyFabric | LoaderKind::Quilt => {
            let (base, id, main) = match kind {
                LoaderKind::Fabric => (
                    FABRIC,
                    format!("fabric-loader-{version}-{game}"),
                    "net.fabricmc.loader.impl.launch.knot.KnotClient",
                ),
                LoaderKind::LegacyFabric => (
                    LEGACY_FABRIC,
                    format!("fabric-loader-{version}-{game}"),
                    "net.fabricmc.loader.impl.launch.knot.KnotClient",
                ),
                _ => (
                    QUILT,
                    format!("quilt-loader-{version}-{game}"),
                    "org.quiltmc.loader.impl.launch.knot.KnotClient",
                ),
            };
            FakeNetwork::default()
                .with(&format!("{base}/versions/loader/{game}"), listing(version))
                .with(
                    &format!("{base}/versions/loader/{game}/{version}/profile/json"),
                    profile_document(&id, game, main),
                )
        }
        LoaderKind::Forge => {
            let coordinate = format!("{game}-{version}");
            FakeNetwork::default()
                .with(
                    &format!("{FORGE}/maven-metadata.xml"),
                    maven_metadata(&[coordinate.as_str(), "1.20.1-47.4.0"]),
                )
                .with(
                    PROMOTIONS,
                    format!(r#"{{"promos":{{"{game}-recommended":"{version}"}}}}"#),
                )
                .with(
                    &format!("{FORGE}/{coordinate}/forge-{coordinate}-installer.jar.sha1"),
                    SHA1,
                )
        }
        LoaderKind::NeoForge => FakeNetwork::default()
            .with(
                &format!("{NEOFORGE}/maven-metadata.xml"),
                maven_metadata(&[version, "20.2.92"]),
            )
            .with(
                &format!("{NEOFORGE}/{version}/neoforge-{version}-installer.jar.sha1"),
                SHA1,
            ),
        LoaderKind::OptiFine => FakeNetwork::default(),
    }
}

fn supported_kinds() -> impl Iterator<Item = LoaderKind> {
    LoaderKind::ALL
        .into_iter()
        .filter(|kind| *kind != LoaderKind::OptiFine)
}

fn resolve_profile(kind: LoaderKind, network: FakeNetwork) -> LoaderProfile {
    let (game, version) = fixture(kind);
    let provider = axlauncher_loader::provider(network, kind).expect("provider");
    let resolution = block_on(provider.resolve(LoaderRequest {
        game_version: game.into(),
        loader_version: Some(version.into()),
    }))
    .expect("resolve");
    match resolution {
        LoaderResolution::Profile(profile) => *profile,
        LoaderResolution::Installer { primary, .. } => {
            assert!(primary.url.ends_with("-installer.jar"));
            assert_eq!(primary.sha1.as_deref(), Some(SHA1));
            provider
                .installer_profile(&installer(game, &format!("{kind}-{version}")), game)
                .expect("installer profile")
        }
    }
}

#[test]
fn an_empty_listing_is_no_versions_for_every_adapter() {
    for kind in supported_kinds() {
        let (game, _) = fixture(kind);
        let network = match kind {
            LoaderKind::Fabric => {
                FakeNetwork::default().with(&format!("{FABRIC}/versions/loader/{game}"), "[]")
            }
            LoaderKind::LegacyFabric => FakeNetwork::default()
                .with(&format!("{LEGACY_FABRIC}/versions/loader/{game}"), "[]"),
            LoaderKind::Quilt => {
                FakeNetwork::default().with(&format!("{QUILT}/versions/loader/{game}"), "[]")
            }
            LoaderKind::Forge => FakeNetwork::default()
                .with(
                    &format!("{FORGE}/maven-metadata.xml"),
                    maven_metadata(&["1.19.2-43.3.0"]),
                )
                .with(PROMOTIONS, r#"{"promos":{}}"#),
            _ => FakeNetwork::default().with(
                &format!("{NEOFORGE}/maven-metadata.xml"),
                maven_metadata(&["20.2.93"]),
            ),
        };
        let provider = axlauncher_loader::provider(network, kind).expect("provider");
        let game = if kind == LoaderKind::NeoForge {
            "1.20.4"
        } else {
            game
        };
        let result = block_on(provider.versions(game));
        assert!(
            matches!(result, Err(LoaderError::NoVersions { .. })),
            "{kind}: {result:?}"
        );
    }
}

#[test]
fn an_unreachable_service_is_unavailable_for_every_adapter() {
    for kind in supported_kinds() {
        let (game, _) = fixture(kind);
        let provider = axlauncher_loader::provider(FakeNetwork::default(), kind).expect("provider");
        let result = block_on(provider.versions(game));
        assert!(
            matches!(result, Err(LoaderError::Unavailable { .. })),
            "{kind}: {result:?}"
        );
    }
}

#[test]
fn malformed_metadata_is_reported_for_every_adapter() {
    for kind in supported_kinds() {
        let (game, _) = fixture(kind);
        let network = match kind {
            LoaderKind::Fabric => {
                FakeNetwork::default().with(&format!("{FABRIC}/versions/loader/{game}"), "not json")
            }
            LoaderKind::LegacyFabric => FakeNetwork::default().with(
                &format!("{LEGACY_FABRIC}/versions/loader/{game}"),
                "not json",
            ),
            LoaderKind::Quilt => {
                FakeNetwork::default().with(&format!("{QUILT}/versions/loader/{game}"), "not json")
            }
            LoaderKind::Forge => FakeNetwork::default()
                .with(&format!("{FORGE}/maven-metadata.xml"), "<not-xml")
                .with(PROMOTIONS, r#"{"promos":{}}"#),
            _ => FakeNetwork::default().with(&format!("{NEOFORGE}/maven-metadata.xml"), "<not-xml"),
        };
        let provider = axlauncher_loader::provider(network, kind).expect("provider");
        let result = block_on(provider.versions(game));
        assert!(
            matches!(result, Err(LoaderError::Malformed { .. })),
            "{kind}: {result:?}"
        );
    }
}

#[test]
fn a_pinned_version_that_escapes_the_profile_path_is_unknown() {
    for kind in supported_kinds() {
        let (game, _) = fixture(kind);
        let provider = axlauncher_loader::provider(network(kind), kind).expect("provider");
        let result = block_on(provider.resolve(LoaderRequest {
            game_version: game.into(),
            loader_version: Some("../escape".into()),
        }));
        assert!(
            matches!(result, Err(LoaderError::UnknownVersion { .. })),
            "{kind}: {result:?}"
        );
    }
}

#[test]
fn every_adapter_resolves_a_profile_with_a_safe_id_and_normalized_launch_view() {
    for kind in supported_kinds() {
        let (game, _) = fixture(kind);
        let profile = resolve_profile(kind, network(kind));
        assert!(!profile.version_id.is_empty(), "{kind}");
        assert!(
            !profile.version_id.contains('/')
                && !profile.version_id.contains('\\')
                && !profile.version_id.contains(".."),
            "{kind}: unsafe version id {}",
            profile.version_id
        );
        assert_eq!(
            profile.launch.inherits_from.as_deref(),
            Some(game),
            "{kind}"
        );
        assert!(!profile.launch.main_class.is_empty(), "{kind}");
        assert!(!profile.document.persistence_bytes().is_empty(), "{kind}");
        if kind == LoaderKind::LegacyFabric {
            assert!(profile.version_id.starts_with("legacy-"), "{kind}");
        }
    }
}

#[test]
fn metadata_adapters_keep_their_arguments_and_libraries_in_the_launch_view() {
    for kind in [
        LoaderKind::Fabric,
        LoaderKind::LegacyFabric,
        LoaderKind::Quilt,
    ] {
        let profile = resolve_profile(kind, network(kind));
        let arguments = profile.launch.arguments.expect("launch arguments");
        let [
            Argument::Plain(demo),
            Argument::Conditional { rules, value },
        ] = arguments.game.as_slice()
        else {
            panic!("{kind}: expected plain and rule-conditioned game arguments");
        };
        assert_eq!(demo, "--demo");
        assert_eq!(rules[0].features["is_demo_user"], Some(true));
        assert_eq!(value.as_slice(), ["--conditional"]);
        assert_eq!(arguments.jvm, [Argument::Plain("-Xmx2G".into())], "{kind}");
        assert_eq!(profile.launch.libraries.len(), 1, "{kind}");
        assert_eq!(profile.launch.libraries[0].name, "net.example:lib:1");
    }
}

#[test]
fn a_profile_that_does_not_extend_the_requested_game_is_malformed() {
    for (kind, base, game, version) in [
        (LoaderKind::Fabric, FABRIC, "1.21.11", "0.20.1"),
        (LoaderKind::LegacyFabric, LEGACY_FABRIC, "1.8.9", "0.15.1"),
        (LoaderKind::Quilt, QUILT, "1.21.11", "0.20.0-beta.9"),
    ] {
        let network = FakeNetwork::default().with(
            &format!("{base}/versions/loader/{game}/{version}/profile/json"),
            profile_document("wrong-parent", "1.0.0", "net.example.Main"),
        );
        let provider = axlauncher_loader::provider(network, kind).expect("provider");
        let result = block_on(provider.resolve(LoaderRequest {
            game_version: game.into(),
            loader_version: Some(version.into()),
        }));
        assert!(
            matches!(result, Err(LoaderError::Malformed { .. })),
            "{kind}: {result:?}"
        );
    }
}

#[test]
fn installer_adapters_reject_an_installer_for_another_game() {
    for kind in [LoaderKind::Forge, LoaderKind::NeoForge] {
        let provider = axlauncher_loader::provider(FakeNetwork::default(), kind).expect("provider");
        let archive = installer("1.20.1", "fixture-1.0");
        let result = provider.installer_profile(&archive, "1.19.2");
        assert!(
            matches!(result, Err(LoaderError::Malformed { .. })),
            "{kind}: {result:?}"
        );
    }
}

#[test]
fn resolved_profiles_install_into_the_version_tree_for_every_adapter() {
    for kind in supported_kinds() {
        let (game, _) = fixture(kind);
        let profile = resolve_profile(kind, network(kind));
        let temporary = tempfile::tempdir().expect("temp dir");
        let root = temporary.path();
        let parent = root.join("versions").join(game);
        std::fs::create_dir_all(&parent).expect("parent version");
        let parent_document = format!(
            r#"{{"id":"{game}","downloads":{{"client":{{"url":"https://example.com/client.jar"}}}}}}"#
        );
        std::fs::write(parent.join(format!("{game}.json")), parent_document)
            .expect("parent document");
        let placed = axlauncher_install_runtime::loader::place(
            &axlauncher_storage::GameDir::new(root, axlauncher_storage::GameLayout::Axolotl),
            &profile,
        )
        .expect("place");
        assert_eq!(placed.version_id, profile.version_id, "{kind}");
        assert!(placed.document.is_file(), "{kind}");
    }
}

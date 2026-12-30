use axlauncher_network_spi::{FetchError, Network};
use axlauncher_spi::{LoaderKind, LoaderRequest, LoaderResolution, ModLoader};

use super::{DroppedFile, Fixture, VERSION, block_on, discover, game_ready, zip};
use std::fs;

const MAVEN: &str = "https://maven.neoforged.net/releases/net/neoforged/forge";
const COORDINATE: &str = "1.20.1-47.1.5";
const SHA1: &str = "a9993e364706816aba3e25717850c26c9cd0d89d";

#[test]
fn inspection_is_a_read_only_reply_on_the_command_scheduler() {
    let fixture = Fixture::new(game_ready);
    let pack = fixture.pack();
    assert_eq!(pack.name(), "Fixture");
    assert_eq!(pack.source_label(), "Modrinth");
    assert_eq!(pack.minecraft_version(), VERSION);
    assert_eq!(pack.bundled_count(), 1);
    assert_eq!(pack.required_count(), 0);
    assert!(!pack.has_restricted_downloads());
    assert!(discover(fixture.profiles()).instances.is_empty());
    let error = block_on(
        fixture
            .client
            .inspect(fixture.root.path().join("missing.zip")),
    )
    .err()
    .unwrap()
    .to_string();
    assert!(
        !error.contains("deadline") && !error.contains("scheduler"),
        "{error}"
    );
    fixture.events.close_commands();
    let error = block_on(
        fixture
            .client
            .inspect(fixture.root.path().join("fixture.mrpack")),
    )
    .err()
    .unwrap()
    .to_string();
    assert_eq!(error, "the scheduler is closed");
}

struct PublishedBuild;

impl Network for PublishedBuild {
    async fn fetch(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        if url == format!("{MAVEN}/maven-metadata.xml") {
            return Ok(format!(
                "<metadata><versioning><versions><version>{COORDINATE}</version></versions></versioning></metadata>"
            ).into_bytes());
        }
        assert_eq!(
            url,
            format!("{MAVEN}/{COORDINATE}/forge-{COORDINATE}-installer.jar.sha1")
        );
        Ok(SHA1.as_bytes().to_vec())
    }
}

#[test]
fn inspected_curseforge_neoforge_builds_resolve_to_the_same_artifact_as_the_picker() {
    let fixture = Fixture::new(game_ready);
    let provider = axlauncher_loader::provider(PublishedBuild, LoaderKind::NeoForge).unwrap();
    assert_eq!(
        block_on(provider.versions(VERSION)).unwrap()[0].version,
        COORDINATE
    );
    for build in [COORDINATE, "47.1.5"] {
        let archive = fixture.root.path().join(format!("{build}.zip"));
        zip(
            &archive,
            "manifest.json",
            &format!(
                r#"{{
            "name": "Fixture", "manifestType": "minecraftModpack", "manifestVersion": 1,
            "minecraft": {{"version": "{VERSION}", "modLoaders": [{{"id": "neoforge-{build}", "primary": true}}]}}
        }}"#
            ),
        );
        let pack = block_on(fixture.client.inspect(archive)).unwrap();
        let (kind, imported) = pack.loader().unwrap();
        assert_eq!((kind, imported), ("neoforge", build));
        let resolution = block_on(provider.resolve(LoaderRequest {
            game_version: pack.minecraft_version().into(),
            loader_version: Some(imported.into()),
        }))
        .unwrap();
        let LoaderResolution::Installer {
            primary,
            alternate: None,
        } = resolution
        else {
            panic!("expected an installer");
        };
        assert_eq!(
            primary.url,
            format!("{MAVEN}/{COORDINATE}/forge-{COORDINATE}-installer.jar")
        );
        assert_eq!(primary.sha1.as_deref(), Some(SHA1));
    }
}

#[test]
fn drop_inspection_reuses_pack_readers() {
    let fixture = Fixture::new(game_ready);
    let pack = fixture.pack();
    let path = fixture.root.path().join("fixture.mrpack");
    let inspected = block_on(fixture.client.inspect_drop(path)).unwrap();
    assert!(matches!(inspected, DroppedFile::Pack(view) if view.name() == pack.name()));
}

#[test]
fn drop_inspection_accepts_a_littleskin_shortcut() {
    let fixture = Fixture::new(game_ready);
    let shortcut = fixture.root.path().join("login.url");
    fs::write(
        &shortcut,
        "[InternetShortcut]\nURL=https://littleskin.cn/api/yggdrasil\n",
    )
    .unwrap();
    assert!(matches!(
        block_on(fixture.client.inspect_drop(shortcut)).unwrap(),
        DroppedFile::Shortcut(_)
    ));
}

#[test]
fn drop_inspection_rejects_an_untrusted_shortcut() {
    let fixture = Fixture::new(game_ready);
    let shortcut = fixture.root.path().join("login.url");
    fs::write(
        &shortcut,
        "[InternetShortcut]\nURL=https://example.org/api/yggdrasil\n",
    )
    .unwrap();
    assert!(block_on(fixture.client.inspect_drop(shortcut)).is_err());
}

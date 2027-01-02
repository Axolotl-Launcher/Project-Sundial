// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_storage::InstanceFiles;
use std::{
    io::Cursor,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use super::{
    native::{native_ready, registered},
    options_tests::waiting_pack_for,
    *,
};
use crate::desktop::{
    downloads::DownloadTaskKind,
    instance_discovery::discover_root,
    instance_model::{Instance, InstanceRoot},
    instance_queries::{ArtworkImage, InstanceArt, load_artwork, save_artwork},
    modpacks::{
        artwork::{ArtworkSource, ImageSource},
        finalize::finish_options,
    },
};

#[test]
fn installed_pack_images_survive_offline_discovery_and_custom_reset() {
    let fixture = Fixture::new(game_ready);
    let entry = install(&fixture, InstanceRoot::Workspace, png(640, 360));
    let icon = load(&fixture, &entry, InstanceArt::Icon);
    let cover = load(&fixture, &entry, InstanceArt::Cover);
    assert_eq!(icon, Some(ArtworkImage::Pack(png(32, 32))));
    assert_eq!(cover, Some(ArtworkImage::Pack(png(640, 360))));
    let source = fixture.root.path().join("override.png");
    fs::write(&source, png(80, 40)).unwrap();
    let save = |path| {
        block_on(save_artwork(
            InstanceArt::Cover,
            &fixture.events,
            fixture.data.clone().into(),
            entry.clone(),
            path,
        ))
        .unwrap()
    };
    assert_eq!(save(Some(source)), Some(ArtworkImage::Custom(png(80, 40))));
    assert_eq!(
        load(&fixture, &entry, InstanceArt::Cover),
        Some(ArtworkImage::Custom(png(80, 40)))
    );
    assert_eq!(save(None), cover);
    assert_eq!(load(&fixture, &entry, InstanceArt::Cover), cover);
}

#[test]
fn invalid_cover_leaves_native_instance_empty_without_losing_its_icon() {
    let fixture = Fixture::new(native_ready);
    let root = InstanceRoot::Minecraft(registered(&fixture));
    let entry = install(&fixture, root, b"broken".to_vec());
    assert_eq!(
        load(&fixture, &entry, InstanceArt::Icon),
        Some(ArtworkImage::Pack(png(32, 32)))
    );
    assert_eq!(load(&fixture, &entry, InstanceArt::Cover), None);
    assert!(
        !InstanceArt::Cover
            .pack_path(entry.location().directory())
            .exists()
    );
}

#[test]
fn reset_clears_the_override_even_when_the_installed_cover_is_corrupt() {
    let fixture = Fixture::new(game_ready);
    let entry = install(&fixture, InstanceRoot::Workspace, png(64, 36));
    let directory = entry.location().directory();
    let kind = InstanceArt::Cover;
    let files = InstanceFiles::new(directory);
    files.set_artwork(kind, Some(&png(80, 40))).unwrap();
    files
        .set_pack_artwork(kind, b"\x89PNG\r\n\x1a\ntruncated")
        .unwrap();
    assert!(matches!(
        load(&fixture, &entry, kind),
        Some(ArtworkImage::Custom(_))
    ));
    let reset = save_artwork(
        kind,
        &fixture.events,
        fixture.data.clone().into(),
        entry.clone(),
        None,
    );
    assert_eq!(block_on(reset).unwrap(), None);
    assert_eq!(load(&fixture, &entry, kind), None);
}

#[test]
fn resuming_retries_missing_artwork_without_downloading_the_saved_icon_again() {
    let fixture = Fixture::new(|data, _, _, _, _, _, _| {
        Box::pin(async move {
            fs::read_to_string(data.path(DataPath::Profiles).join("ready"))
                .map_err(|error| error.to_string())
        })
    });
    let icons = Arc::new(AtomicUsize::new(0));
    let attempts = icons.clone();
    let covers = AtomicUsize::new(0);
    let artwork = ArtworkSource::Urls {
        icon: Some(ImageSource::Fixture(Box::new(move || {
            attempts.fetch_add(1, Ordering::Relaxed);
            Some(png(32, 32))
        }))),
        cover: Some(ImageSource::Fixture(Box::new(move || {
            (covers.fetch_add(1, Ordering::Relaxed) > 0).then(|| png(64, 36))
        }))),
    };
    let root = InstanceRoot::Workspace;
    let first = start(&fixture, &root, artwork);
    assert!(matches!(
        first.outcome(),
        ModpackTerminalOutcome::NeedsFiles { error: Some(_), .. }
    ));
    fs::create_dir_all(fixture.profiles()).unwrap();
    fs::write(fixture.profiles().join("ready"), VERSION).unwrap();
    let result = fixture.attempt(ModpackRequest::resume(
        first.into_resume().0.unwrap(),
        "Fixture".into(),
        options(),
        BTreeMap::new(),
    ));
    assert!(matches!(
        result.outcome(),
        ModpackTerminalOutcome::Installed { .. }
    ));
    let entry = discover_root(&fixture.data, &root).instances.remove(0);
    assert_eq!(icons.load(Ordering::Relaxed), 1);
    assert_eq!(
        load(&fixture, &entry, InstanceArt::Icon),
        Some(ArtworkImage::Pack(png(32, 32)))
    );
    assert_eq!(
        load(&fixture, &entry, InstanceArt::Cover),
        Some(ArtworkImage::Pack(png(64, 36)))
    );
}

fn start(fixture: &Fixture, root: &InstanceRoot, artwork: ArtworkSource) -> ModpackInstallResult {
    let (mut waiting, _) = waiting_pack_for(fixture, DownloadTaskKind::Modpack, VERSION);
    if let InstanceRoot::Minecraft(root) = root {
        waiting.minecraft = Some((root.clone(), "Fixture".into()));
    }
    waiting.catalog.artwork = artwork;
    let paused = finish_options(Box::new(waiting), &fixture.suspended, &fixture.events);
    let (resume, _) = paused.into_resume();
    fixture.attempt(ModpackRequest::choose_options(
        resume.unwrap(),
        BTreeSet::new(),
        "Fixture".into(),
        options(),
    ))
}

fn install(fixture: &Fixture, root: InstanceRoot, cover: Vec<u8>) -> Instance {
    let mut icon = Cursor::new(Vec::new());
    image::RgbaImage::new(32, 32)
        .write_to(&mut icon, image::ImageFormat::Gif)
        .unwrap();
    let artwork = ArtworkSource::Urls {
        icon: Some(ImageSource::Fixture(Box::new(move || {
            Some(icon.get_ref().clone())
        }))),
        cover: Some(ImageSource::Fixture(Box::new(move || Some(cover.clone())))),
    };
    let result = start(fixture, &root, artwork);
    assert!(
        matches!(result.outcome(), ModpackTerminalOutcome::Installed { .. }),
        "{:?}",
        result.outcome()
    );
    let entry = discover_root(&fixture.data, &root).instances.remove(0);
    let tasks = fixture.events.download_center().snapshot().1;
    let art = tasks
        .iter()
        .find(|task| task.kind() == DownloadTaskKind::Modpack)
        .unwrap()
        .artwork();
    assert_eq!(art.instance.as_deref(), Some(entry.location().directory()));
    assert!(art.icons.is_empty() && art.cover.is_none());
    assert!(
        InstanceArt::Icon
            .pack_path(entry.location().directory())
            .is_file()
    );
    entry
}

fn load(fixture: &Fixture, entry: &Instance, kind: InstanceArt) -> Option<ArtworkImage> {
    block_on(load_artwork(kind, &fixture.events, entry)).unwrap()
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    image::RgbaImage::new(width, height)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}

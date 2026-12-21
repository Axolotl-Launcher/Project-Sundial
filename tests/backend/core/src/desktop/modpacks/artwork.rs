// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{
    io::{BufRead, BufReader, Cursor, Write},
    net::TcpListener,
    thread,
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
    modpacks::{artwork::ArtworkSource, finalize::finish_options},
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

fn install(fixture: &Fixture, root: InstanceRoot, cover: Vec<u8>) -> Instance {
    let (mut waiting, _) = waiting_pack_for(fixture, DownloadTaskKind::Modpack, VERSION);
    if let InstanceRoot::Minecraft(root) = &root {
        waiting.minecraft = Some((root.clone(), "Fixture".into()));
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = listener.local_addr().unwrap();
    let server = thread::spawn(move || serve(listener, cover));
    waiting.catalog.artwork = ArtworkSource::Urls {
        icon: Some(format!("http://{host}/icon")),
        cover: Some(format!("http://{host}/cover")),
    };
    let paused = finish_options(Box::new(waiting), &fixture.suspended, &fixture.events);
    let (resume, _) = paused.into_resume();
    let result = fixture.attempt(ModpackRequest::choose_options(
        resume.unwrap(),
        BTreeSet::new(),
        "Fixture".into(),
        options(),
    ));
    assert!(
        matches!(result.outcome(), ModpackTerminalOutcome::Installed { .. }),
        "{:?}",
        result.outcome()
    );
    let entry = discover_root(&fixture.data, &root).instances.remove(0);
    assert!(
        InstanceArt::Icon
            .pack_path(entry.location().directory())
            .is_file()
    );
    server.join().unwrap();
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

fn serve(listener: TcpListener, cover: Vec<u8>) {
    let mut icon = Cursor::new(Vec::new());
    image::RgbaImage::new(32, 32)
        .write_to(&mut icon, image::ImageFormat::Gif)
        .unwrap();
    for _ in 0..2 {
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(DEADLINE)).unwrap();
        let mut lines = BufReader::new(&stream).lines();
        let request = lines.next().unwrap().unwrap();
        let bytes = match request.split_whitespace().nth(1) {
            Some("/icon") => icon.get_ref(),
            Some("/cover") => &cover,
            _ => panic!("unexpected image request"),
        };
        assert!(lines.any(|line| line.unwrap().is_empty()));
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            bytes.len()
        )
        .unwrap();
        stream.write_all(bytes).unwrap();
    }
}

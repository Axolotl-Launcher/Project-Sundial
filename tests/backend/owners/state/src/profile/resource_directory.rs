// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only
use super::*;
const DESTINATIONS: [ContentDestination; 4] = [
    ContentDestination::Mods,
    ContentDestination::ResourcePacks,
    ContentDestination::ShaderPacks,
    ContentDestination::DataPacks(String::new()),
];
fn destination(index: usize, world: &str) -> ContentDestination {
    match index {
        3 => ContentDestination::DataPacks(world.to_owned()),
        _ => DESTINATIONS[index].clone(),
    }
}
fn extension(index: usize) -> &'static str {
    if index == 0 { "jar" } else { "zip" }
}
#[test]
fn reserved_device_names_and_trailing_characters_are_rejected() {
    for index in 0..DESTINATIONS.len() {
        let destination = destination(index, "world");
        let ext = extension(index);
        for stem in [
            "CON", "con", "PRN", "AUX", "NUL", "COM1", "com9", "LPT1", "lpt9", "CONIN$", "CONOUT$",
        ] {
            let rejected = format!("{stem}.{ext}");
            assert!(
                !destination.accepts(&rejected),
                "{destination:?} accepted {rejected:?}"
            );
        }
        for rejected in [
            format!("sodium.{ext}."),
            format!("sodium.{ext} "),
            format!("sodium\u{0007}.{ext}"),
            format!("sodium.{ext}.disabled"),
            String::new(),
            format!("../sodium.{ext}"),
            format!("mods/sodium.{ext}"),
            format!("sodium.{ext}x"),
        ] {
            assert!(
                !destination.accepts(&rejected),
                "{destination:?} accepted {rejected:?}"
            );
        }
    }
}
#[test]
fn ordinary_content_file_names_are_accepted() {
    for index in 0..DESTINATIONS.len() {
        let destination = destination(index, "world");
        let ext = extension(index);
        for name in [
            format!("sodium.{ext}"),
            format!("Fabric API 0.18.{ext}"),
            format!("console.{ext}"),
            format!("COM10.{ext}"),
            format!("a.b.c.{ext}"),
        ] {
            assert!(
                destination.accepts(&name),
                "{destination:?} rejected {name:?}"
            );
        }
    }
}

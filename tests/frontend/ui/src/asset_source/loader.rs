// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn stored_loader_kinds_pick_their_drawn_marks() {
    assert_eq!(LoaderMark::for_kind("fabric"), Some(LoaderMark::Fabric));
    assert_eq!(
        LoaderMark::for_kind("Legacy-Fabric"),
        Some(LoaderMark::Fabric)
    );
    assert_eq!(LoaderMark::for_kind(" forge "), Some(LoaderMark::Forge));
    assert_eq!(LoaderMark::for_kind("NeoForge"), Some(LoaderMark::NeoForge));
    assert_eq!(LoaderMark::for_kind(" Quilt "), Some(LoaderMark::Quilt));
    assert_eq!(LoaderMark::for_kind("vanilla"), None);
}

#[test]
fn quilt_keeps_the_official_purple_mark_on_both_surfaces() -> crate::Result<()> {
    let mark = LoaderMark::Quilt.image(Palette::Dark);
    assert_eq!(
        mark.bytes(),
        LoaderMark::Quilt.image(Palette::Light).bytes()
    );
    let renderer = crate::SvgRenderer::new(Arc::new(crate::LauncherAssets));
    let image = mark.to_image_data(renderer)?;
    let pixels = image.as_bytes(0).expect("decoded Quilt mark");
    assert!(
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| { pixel[3] == 255 && pixel[0] > 130 && pixel[1] < 60 && pixel[2] > 130 })
    );
    Ok(())
}

#[test]
fn forge_switches_its_anvil_tone_with_the_theme() {
    let dark = LoaderMark::Forge.image(Palette::Dark);
    let light = LoaderMark::Forge.image(Palette::Light);
    assert_ne!(dark.bytes(), light.bytes());
    assert_eq!(
        LoaderMark::Fabric.image(Palette::Dark).bytes(),
        LoaderMark::Fabric.image(Palette::Light).bytes()
    );
}

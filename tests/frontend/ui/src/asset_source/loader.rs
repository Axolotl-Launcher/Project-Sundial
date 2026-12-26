// SPDX-FileCopyrightText: 2026 Axolotl Team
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
fn quilt_uses_the_white_mark_on_dark_surfaces_and_color_on_light_surfaces() -> crate::Result<()> {
    for palette in [Palette::Dark, Palette::Light] {
        let renderer = crate::SvgRenderer::new(Arc::new(crate::LauncherAssets));
        let image = LoaderMark::Quilt.image(palette).to_image_data(renderer)?;
        let pixels = image.as_bytes(0).expect("decoded Quilt mark");
        let mut opaque = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| pixel[3] == 255);
        assert!(opaque.clone().next().is_some());
        match palette {
            Palette::Dark => assert!(opaque.all(|pixel| pixel[..3] == [255; 3])),
            Palette::Light => assert!(opaque.any(|pixel| pixel[0] != pixel[1])),
        }
    }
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

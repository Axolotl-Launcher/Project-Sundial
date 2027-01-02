// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::banner_designer::DyeColor;
use axlauncher_ui::{Palette, kit};

#[test]
fn banner_images_upscale_with_nearest_neighbour_and_cache_by_design() -> gpui::Result<()> {
    let app = gpui::TestAppContext::single();
    let mut images = BannerImages::default();
    let design = BannerDesign::new(DyeColor::Red);
    let image = images.image(&design, 2);
    assert_eq!(images.len(), 1);
    assert_eq!(image.size(0).width.0, 40);
    assert_eq!(image.size(0).height.0, 80);
    let bytes = image.as_bytes(0).unwrap();
    assert_eq!(&bytes[..4], &[0x26, 0x2e, 0xb0, 255]);
    let again = images.image(&design, 2);
    assert!(std::sync::Arc::ptr_eq(&image, &again));
    assert_eq!(images.len(), 1);
    let larger = images.image(&design, 4);
    assert_eq!(images.len(), 2);
    assert_eq!(larger.size(0).width.0, 80);

    app.update(|cx| {
        kit::init(cx);
        Palette::Dark.install(cx);
        images.clear(cx);
    });
    assert_eq!(images.len(), 0);
    Ok(())
}

// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::BBSMC;
use crate::{LauncherAssets, SvgRenderer, size};
use std::sync::Arc;

#[test]
fn gpui_decodes_the_bbsmc_site_icon() -> crate::Result<()> {
    let renderer = SvgRenderer::new(Arc::new(LauncherAssets));
    let image = BBSMC.to_image_data(renderer)?;
    assert_eq!(image.size(0), size(64.into(), 64.into()));
    Ok(())
}

// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{SAKURA, TERRACOTTA};
use crate::{LauncherAssets, SvgRenderer, size};
use std::sync::Arc;

#[test]
fn both_room_providers_have_decodable_square_icons() -> crate::Result<()> {
    for (image, side) in [(&*TERRACOTTA, 256), (&*SAKURA, 248)] {
        let renderer = SvgRenderer::new(Arc::new(LauncherAssets));
        let decoded = image.to_image_data(renderer)?;
        assert_eq!(decoded.size(0), size(side.into(), side.into()));
    }
    Ok(())
}

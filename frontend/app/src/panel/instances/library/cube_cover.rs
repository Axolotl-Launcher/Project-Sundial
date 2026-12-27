// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::Instance;
use axlauncher_ui::{Image, ImageFormat};
use std::sync::{Arc, LazyLock};

static CUBE_COVERS: LazyLock<[Arc<Image>; 12]> = LazyLock::new(|| {
    let covers: [&[u8]; 12] = [
        include_bytes!("../../../../assets/cube-covers/00.webp"),
        include_bytes!("../../../../assets/cube-covers/01.webp"),
        include_bytes!("../../../../assets/cube-covers/02.webp"),
        include_bytes!("../../../../assets/cube-covers/03.webp"),
        include_bytes!("../../../../assets/cube-covers/04.webp"),
        include_bytes!("../../../../assets/cube-covers/05.webp"),
        include_bytes!("../../../../assets/cube-covers/06.webp"),
        include_bytes!("../../../../assets/cube-covers/07.webp"),
        include_bytes!("../../../../assets/cube-covers/08.webp"),
        include_bytes!("../../../../assets/cube-covers/09.webp"),
        include_bytes!("../../../../assets/cube-covers/10.webp"),
        include_bytes!("../../../../assets/cube-covers/11.webp"),
    ];
    covers.map(|bytes| Arc::new(Image::from_bytes(ImageFormat::Webp, bytes.to_vec())))
});

pub(super) fn default_cover(entry: &Instance) -> Arc<Image> {
    // The preference key survives restarts, unlike the session-local instance id.
    let seed = entry
        .preference_key()
        .bytes()
        .fold(0u32, |n, b| n.wrapping_mul(31).wrapping_add(u32::from(b)));
    CUBE_COVERS[seed as usize % CUBE_COVERS.len()].clone()
}

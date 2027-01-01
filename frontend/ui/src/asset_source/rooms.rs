// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::{Image, ImageFormat, Img, ObjectFit, Styled, StyledImage as _, img, px};
use std::sync::{Arc, LazyLock};

static TERRACOTTA: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Webp,
        include_bytes!("../../assets/rooms/terracotta.webp").to_vec(),
    ))
});
static SAKURA: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Ico,
        include_bytes!("../../assets/rooms/sakurafrp.ico").to_vec(),
    ))
});

#[derive(Clone, Copy)]
pub enum RoomMark {
    Terracotta,
    Sakura,
}

impl RoomMark {
    pub fn render(self) -> Img {
        let image = match self {
            Self::Terracotta => TERRACOTTA.clone(),
            Self::Sakura => SAKURA.clone(),
        };
        img(image)
            .size(px(20.))
            .flex_shrink_0()
            .object_fit(ObjectFit::Contain)
    }
}

#[cfg(test)]
#[path = "../../../../tests/frontend/ui/src/asset_source/rooms.rs"]
mod tests;

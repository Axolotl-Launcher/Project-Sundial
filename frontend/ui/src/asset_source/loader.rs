// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::{Arc, LazyLock};

use crate::{App, Image, ImageFormat, Img, Palette, Pixels, Styled, StyledImage as _, img};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoaderMark {
    Fabric,
    Forge,
    NeoForge,
    Quilt,
}

impl LoaderMark {
    pub fn for_kind(kind: &str) -> Option<Self> {
        match kind.trim().to_ascii_lowercase().as_str() {
            "fabric" | "legacy-fabric" => Some(Self::Fabric),
            "forge" => Some(Self::Forge),
            "neoforge" => Some(Self::NeoForge),
            "quilt" => Some(Self::Quilt),
            _ => None,
        }
    }

    pub(crate) fn image(self, palette: Palette) -> Arc<Image> {
        match (self, palette) {
            (Self::Fabric, _) => FABRIC.clone(),
            (Self::NeoForge, _) => NEOFORGE.clone(),
            (Self::Forge, Palette::Dark) => FORGE_DARK.clone(),
            (Self::Forge, Palette::Light) => FORGE_LIGHT.clone(),
            (Self::Quilt, _) => QUILT.clone(),
        }
    }
}

fn svg(bytes: &'static [u8]) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Svg, bytes.to_vec()))
}

fn png(bytes: &'static [u8]) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_vec()))
}

static FABRIC: LazyLock<Arc<Image>> =
    LazyLock::new(|| png(include_bytes!("../../assets/loaders/fabric.png")));
static NEOFORGE: LazyLock<Arc<Image>> =
    LazyLock::new(|| png(include_bytes!("../../assets/loaders/neoforge.png")));
static FORGE_DARK: LazyLock<Arc<Image>> =
    LazyLock::new(|| svg(include_bytes!("../../assets/loaders/forge-dark.svg")));
static FORGE_LIGHT: LazyLock<Arc<Image>> =
    LazyLock::new(|| svg(include_bytes!("../../assets/loaders/forge-light.svg")));
static QUILT: LazyLock<Arc<Image>> =
    LazyLock::new(|| svg(include_bytes!("../../assets/loaders/quilt.svg")));

pub fn loader_mark(mark: LoaderMark, size: Pixels, cx: &App) -> Img {
    img(mark.image(Palette::current(cx)))
        .size(size)
        .flex_shrink_0()
        .object_fit(crate::ObjectFit::Contain)
}

#[cfg(test)]
#[path = "../../../../tests/frontend/ui/src/asset_source/loader.rs"]
mod tests;

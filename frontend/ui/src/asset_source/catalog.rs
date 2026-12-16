// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Catalog imagery shared by the search control and the source menu.

use std::sync::{Arc, LazyLock};

use crate::{
    AnyElement, App, Icon, Image, ImageFormat, IntoElement, ObjectFit, Palette, ParentElement,
    Pixels, Styled, StyledImage as _, h_flex, img, px, rgb,
};

const DISC: Pixels = px(30.);
const OVERLAP: Pixels = px(9.);
const MARK_SIZE: Pixels = px(22.);
const STACKED_MARK_SIZE: Pixels = px(20.);

static BBSMC: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Ico,
        include_bytes!("../../assets/catalog/bbsmc.ico").to_vec(),
    ))
});

/// The aggregate pairs two catalog marks in overlapping circular wells.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CatalogMark {
    Aggregate,
    Modrinth,
    CurseForge,
    BbsMc,
}

impl CatalogMark {
    pub fn render(self, cx: &App) -> AnyElement {
        let colors = Palette::current(cx).colors();
        let modern = || {
            Icon::default()
                .data(include_bytes!("../../assets/catalog/modrinth.svg"))
                .text_color(rgb(colors.modrinth))
        };
        let forge = || {
            Icon::default()
                .data(include_bytes!("../../assets/catalog/curseforge.svg"))
                .text_color(rgb(colors.curseforge))
        };
        let disc = |icon: Icon| {
            h_flex()
                .size(DISC)
                .flex_shrink_0()
                .rounded_full()
                .justify_center()
                .bg(rgb(colors.preview_surface))
                .child(icon.size(STACKED_MARK_SIZE))
        };
        match self {
            Self::Aggregate => h_flex()
                .flex_shrink_0()
                .child(disc(modern()))
                .child(disc(forge()).ml(-OVERLAP))
                .into_any_element(),
            Self::Modrinth => modern().size(MARK_SIZE).into_any_element(),
            Self::CurseForge => forge().size(MARK_SIZE).into_any_element(),
            Self::BbsMc => img(BBSMC.clone())
                .size(MARK_SIZE)
                .flex_shrink_0()
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/frontend/ui/src/asset_source/catalog.rs"]
mod tests;

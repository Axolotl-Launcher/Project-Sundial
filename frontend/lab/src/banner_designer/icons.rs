// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Minecraft item icons sourced from the shared Lab bundle for dye, banner and pattern rows.

use axlauncher_core::desktop::banner_designer::{
    BANNER_PATTERN_CATEGORIES, DyeColor, pattern_definition, patterns_in_category,
};
use axlauncher_core::desktop::data::DataRoot;
use axlauncher_core::desktop::lab_minecraft::{self, Bundle};
use axlauncher_lab_minecraft::JavaVersionId;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{ActiveTheme, AnyElement, App, Context, RenderImage, div, img, px};
use image::Frame;
use std::{collections::HashMap, sync::Arc};

use super::BannerDesigner;

#[derive(Default)]
pub(super) struct ItemIcons {
    art: HashMap<String, Arc<RenderImage>>,
    loaded: bool,
    _bundle: Option<Arc<Bundle>>,
}

impl ItemIcons {
    pub(super) fn load(root: &DataRoot) -> Result<Self, String> {
        let bundle = lab_minecraft::bundle(root)?;
        let icons = bundle
            .resources()
            .item_icons(JavaVersionId::V26p3)
            .map_err(|error| error.to_string())?;
        let wanted = required_item_ids();
        let art = icons
            .into_iter()
            .filter(|(id, _)| wanted.contains(id))
            .map(|(id, pixels)| (id, display_image(pixels)))
            .collect();
        Ok(Self {
            art,
            loaded: true,
            _bundle: Some(bundle),
        })
    }

    pub(super) fn icon(&self, id: &str) -> Option<Arc<RenderImage>> {
        let id = id.trim().to_ascii_lowercase();
        self.art.get(&id).cloned()
    }

    pub(super) fn release_images(&self, cx: &mut App) {
        for image in self.art.values() {
            cx.drop_image(image.clone(), None);
        }
    }
}

impl BannerDesigner {
    pub(super) fn release_items(&mut self, cx: &mut Context<'_, Self>) {
        self.items_loading = None;
        if !self.items.read(cx).loaded {
            return;
        }
        self.items.update(cx, |icons, cx| {
            icons.release_images(cx);
            *icons = ItemIcons::default();
        });
    }

    pub(super) fn load_items(&mut self, cx: &mut Context<'_, Self>) {
        if self.items.read(cx).loaded || self.items_loading.is_some() {
            return;
        }
        let Some(root) = self.root.clone() else {
            return;
        };
        let job = cx.background_spawn(async move { ItemIcons::load(&root) });
        self.items_loading = Some(cx.spawn(async move |view, cx| {
            let loaded = job.await;
            let update = view.update(cx, |this, cx| this.items_loaded(loaded, cx));
            update.unwrap_or_else(|error| tracing::debug!(%error, "Banner designer closed"));
        }));
    }

    fn items_loaded(&mut self, loaded: Result<ItemIcons, String>, cx: &mut Context<'_, Self>) {
        self.items_loading = None;
        match loaded {
            Ok(icons) => self.items.write(cx, icons),
            Err(error) => tracing::warn!(%error, "Could not load shared Minecraft item icons"),
        }
        cx.notify();
    }
}

pub(super) fn item_icon(
    items: &axlauncher_ui::Entity<ItemIcons>,
    id: &str,
    size: f32,
    cx: &App,
) -> AnyElement {
    let Some(image) = items.read(cx).icon(id) else {
        return div()
            .size(px(size))
            .flex_shrink_0()
            .rounded(px(2.))
            .bg(cx.theme().secondary)
            .into_any_element();
    };
    img(image)
        .w(px(size))
        .h(px(size))
        .flex_shrink_0()
        .rounded(px(2.))
        .into_any_element()
}

fn required_item_ids() -> Vec<String> {
    let mut ids = Vec::new();
    for color in DyeColor::ALL {
        ids.push(color.dye_item());
        ids.push(color.banner_item());
    }
    let mut pattern_items = BANNER_PATTERN_CATEGORIES
        .into_iter()
        .flat_map(patterns_in_category)
        .filter_map(|pattern| pattern_definition(pattern).pattern_item)
        .map(str::to_owned)
        .collect::<Vec<_>>();
    pattern_items.sort();
    pattern_items.dedup();
    ids.extend(pattern_items);
    ids
}

fn display_image(mut pixels: image::RgbaImage) -> Arc<RenderImage> {
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![Frame::new(pixels)]))
}

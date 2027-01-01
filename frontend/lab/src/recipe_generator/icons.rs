// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;

use super::RecipeGenerator;
use std::sync::Arc;

use axlauncher_recipe::{ALL_RECIPE_TYPES, RecipeType, get_recipe_layout};
use axlauncher_ui::{App, RenderImage};
use image::{Frame, RgbaImage};

#[derive(Default)]
pub(super) struct Icons {
    textures: HashMap<String, RgbaImage>,
    images: HashMap<String, Arc<RenderImage>>,
    backgrounds: HashMap<RecipeType, Arc<RenderImage>>,
}

impl RecipeGenerator {
    pub(super) fn tag_texture(&self, tag: &str) -> Option<String> {
        self.context.tag_members(tag).iter().find_map(|member| {
            self.context
                .item(member)
                .and_then(|item| item.texture.clone())
        })
    }
}

impl Icons {
    pub(super) fn set_textures(&mut self, textures: HashMap<String, RgbaImage>, cx: &mut App) {
        for (_, image) in self.images.drain() {
            cx.drop_image(image, None);
        }
        self.textures = textures;
    }

    pub(super) fn clear(&mut self, cx: &mut App) {
        self.set_textures(HashMap::new(), cx);
        for (_, image) in self.backgrounds.drain() {
            cx.drop_image(image, None);
        }
    }

    pub(super) fn ensure_backgrounds(&mut self) {
        if !self.backgrounds.is_empty() {
            return;
        }
        let decoded = ALL_RECIPE_TYPES.into_iter().filter_map(|recipe_type| {
            let image = decode_background(get_recipe_layout(recipe_type).image)?;
            Some((recipe_type, image))
        });
        for (recipe_type, image) in decoded {
            self.backgrounds.insert(recipe_type, image);
        }
    }

    pub(super) fn background(&self, recipe_type: RecipeType) -> Option<Arc<RenderImage>> {
        self.backgrounds.get(&recipe_type).cloned()
    }

    pub(super) fn icon(&mut self, texture: &str) -> Option<Arc<RenderImage>> {
        if let Some(image) = self.images.get(texture) {
            return Some(Arc::clone(image));
        }
        let pixels = self.textures.get(texture)?.clone();
        let image = render_image(pixels);
        self.images.insert(texture.to_string(), Arc::clone(&image));
        Some(image)
    }

    pub(super) fn cached(&self, texture: &str) -> Option<Arc<RenderImage>> {
        self.images.get(texture).cloned()
    }

    pub(super) fn pixels(&self, texture: &str) -> Option<&RgbaImage> {
        self.textures.get(texture)
    }
}

fn decode_background(bytes: &[u8]) -> Option<Arc<RenderImage>> {
    let decoded = image::load_from_memory(bytes).ok()?;
    Some(render_image(decoded.into_rgba8()))
}

pub(super) fn render_image(mut pixels: RgbaImage) -> Arc<RenderImage> {
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![Frame::new(pixels)]))
}

// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Decoded stage backgrounds and lazily converted item icons.

use std::collections::HashMap;
use std::sync::Arc;

use axlauncher_recipe::{ALL_RECIPE_TYPES, RecipeType, get_recipe_layout};
use axlauncher_ui::RenderImage;
use image::{Frame, RgbaImage};

/// GPU-ready images for the recipe stage, kept for the tool's lifetime.
#[derive(Default)]
pub(super) struct Icons {
    textures: HashMap<String, RgbaImage>,
    images: HashMap<String, Arc<RenderImage>>,
    backgrounds: HashMap<RecipeType, Arc<RenderImage>>,
}

impl Icons {
    /// Replaces the cropped item textures for the selected version.
    pub(super) fn set_textures(&mut self, textures: HashMap<String, RgbaImage>) {
        self.textures = textures;
    }

    /// Decodes every recipe preview background once.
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

    /// The preview background for a recipe type.
    pub(super) fn background(&self, recipe_type: RecipeType) -> Option<Arc<RenderImage>> {
        self.backgrounds.get(&recipe_type).cloned()
    }

    /// The GPU image for a texture key, converted on first use.
    pub(super) fn icon(&mut self, texture: &str) -> Option<Arc<RenderImage>> {
        if let Some(image) = self.images.get(texture) {
            return Some(Arc::clone(image));
        }
        let pixels = self.textures.get(texture)?.clone();
        let image = render_image(pixels);
        self.images.insert(texture.to_string(), Arc::clone(&image));
        Some(image)
    }

    /// The GPU image for a texture key that was warmed earlier.
    pub(super) fn cached(&self, texture: &str) -> Option<Arc<RenderImage>> {
        self.images.get(texture).cloned()
    }

    /// The cropped RGBA pixels for a texture key.
    pub(super) fn pixels(&self, texture: &str) -> Option<&RgbaImage> {
        self.textures.get(texture)
    }
}

fn decode_background(bytes: &[u8]) -> Option<Arc<RenderImage>> {
    let decoded = image::load_from_memory(bytes).ok()?;
    Some(render_image(decoded.into_rgba8()))
}

/// Converts RGBA pixels into the BGRA frame layout GPUI uploads.
pub(super) fn render_image(mut pixels: RgbaImage) -> Arc<RenderImage> {
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![Frame::new(pixels)]))
}

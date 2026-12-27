// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Vanilla item artwork and names from the shared Lab Minecraft bundle.

use axlauncher_core::desktop::data::DataRoot;
use axlauncher_core::desktop::lab_minecraft::{self, Bundle};
use axlauncher_lab_minecraft::{ItemInfo, JavaVersionId, NameIndex, ResourceError};
use axlauncher_ui::{App, RenderImage};
use image::RgbaImage;
use std::{
    collections::HashMap,
    fmt,
    sync::{Arc, OnceLock},
};

struct Icon {
    pixels: RgbaImage,
    display: OnceLock<Arc<RenderImage>>,
}

/// Decoded item icons keyed by `minecraft:` id, plus their localized names.
#[derive(Default)]
pub(super) struct Items {
    art: HashMap<String, Icon>,
    readable: HashMap<String, String>,
    names: Option<Arc<NameIndex>>,
    // Keeps a scratch-extracted bundle alive for as long as these names are used.
    _bundle: Option<Arc<Bundle>>,
}

/// Errors from loading the shared bundle or decoding its atlas.
#[derive(Debug)]
pub(super) enum ItemsError {
    Bundle(String),
    Data(ResourceError),
}

impl fmt::Display for ItemsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bundle(message) => formatter.write_str(message),
            Self::Data(error) => error.fmt(formatter),
        }
    }
}

impl From<ResourceError> for ItemsError {
    fn from(error: ResourceError) -> Self {
        Self::Data(error)
    }
}

impl Items {
    /// Blocking load of the bundle's atlas, item manifest and names; run off the UI thread.
    pub fn load(root: &DataRoot) -> Result<Self, ItemsError> {
        let bundle = lab_minecraft::bundle(root).map_err(ItemsError::Bundle)?;
        let resources = bundle.resources();
        let atlas = resources.atlas_image()?;
        let layout = resources.atlas_layout()?;
        let manifest = resources.items(JavaVersionId::V26_3)?;
        let names = resources.name_index()?;
        let mut items = Self {
            names: Some(names),
            _bundle: Some(bundle),
            ..Self::default()
        };
        for item in manifest.iter() {
            let pixels = item
                .texture
                .as_deref()
                .and_then(|texture| layout.get(texture))
                .and_then(|rect| axlauncher_lab_minecraft::crop(&atlas, *rect));
            items.add(item, pixels);
        }
        Ok(items)
    }

    fn add(&mut self, item: &ItemInfo, pixels: Option<RgbaImage>) {
        if let Some(pixels) = pixels {
            self.art.insert(
                item.id.clone(),
                Icon {
                    pixels,
                    display: OnceLock::new(),
                },
            );
        }
        self.readable.insert(item.id.clone(), item.name.clone());
    }

    pub fn is_loaded(&self) -> bool {
        self.names.is_some()
    }

    pub fn icon(&self, id: &str) -> Option<Arc<RenderImage>> {
        let icon = self.art.get(&namespaced(id))?;
        let display = icon
            .display
            .get_or_init(|| super::icons::render_image(icon.pixels.clone()));
        Some(display.clone())
    }

    pub fn release_images(&self, cx: &mut App) {
        for image in self.art.values().filter_map(|icon| icon.display.get()) {
            cx.drop_image(image.clone(), None);
        }
    }

    /// The raw 32 px icon pixels, for callers that derive their own artwork.
    pub fn pixels(&self, id: &str) -> Option<&RgbaImage> {
        self.art.get(&namespaced(id)).map(|icon| &icon.pixels)
    }

    /// The vanilla translation, falling back to English, the manifest name, then the id.
    pub fn name(&self, id: &str, language: &str) -> String {
        let id = namespaced(id);
        let path = id.trim_start_matches("minecraft:");
        let lookup = |key: &str| self.translate(key, language);
        lookup(&format!("block.minecraft.{path}"))
            .or_else(|| lookup(&format!("item.minecraft.{path}")))
            .or_else(|| self.readable.get(&id).cloned())
            .unwrap_or(id)
    }

    /// A translation key such as `enchantment.minecraft.sharpness`.
    pub fn translate(&self, key: &str, language: &str) -> Option<String> {
        self.names.as_ref()?.translate(key, language)
    }
}

fn namespaced(id: &str) -> String {
    let id = id.trim().to_lowercase();
    if id.contains(':') {
        id
    } else {
        format!("minecraft:{id}")
    }
}

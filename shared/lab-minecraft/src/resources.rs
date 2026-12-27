// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Loads and caches the bundled Minecraft documents from an extracted bundle root.

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, RwLock, RwLockReadGuard, RwLockWriteGuard};

use image::RgbaImage;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::atlas::{self, AtlasLayout};
use crate::item_names::{AttributeCategory, NameIndex};
use crate::types::{ItemInfo, JavaVersionId, LoadedVersionResources, VanillaTags};
use crate::versions::LATEST_JAVA_VERSION;

/// An error reading or decoding a bundled data file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceError(String);

impl ResourceError {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for ResourceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for ResourceError {}

/// A potion item variant from the bundled vanilla list.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PotionItem {
    pub id: String,
    pub potion: String,
    #[serde(default)]
    pub bedrock_potion: Option<String>,
    #[serde(default)]
    pub readable: String,
    #[serde(default)]
    pub texture: Option<String>,
    #[serde(default)]
    pub tooltip: Vec<String>,
}

#[derive(Deserialize)]
struct ItemManifest {
    items: Vec<RawItem>,
}

#[derive(Deserialize)]
struct RawItem {
    id: String,
    readable: String,
    #[serde(default)]
    texture: String,
}

/// Decoded access to the version manifests, tags, atlas and names under one
/// extracted bundle root. Every document is decoded at most once.
pub struct Resources {
    root: PathBuf,
    versions: RwLock<HashMap<JavaVersionId, Arc<LoadedVersionResources>>>,
    items: RwLock<HashMap<JavaVersionId, Arc<[ItemInfo]>>>,
    tags: RwLock<HashMap<JavaVersionId, Arc<VanillaTags>>>,
    names: OnceLock<Result<Arc<NameIndex>, ResourceError>>,
    layout: OnceLock<Result<Arc<AtlasLayout>, ResourceError>>,
    atlas: OnceLock<Result<Arc<RgbaImage>, ResourceError>>,
    potions: OnceLock<Result<Arc<[String]>, ResourceError>>,
    potion_items: OnceLock<Result<Arc<[PotionItem]>, ResourceError>>,
}

impl Resources {
    /// Opens an extracted bundle root. Files are read lazily on first use.
    pub fn open(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            versions: RwLock::new(HashMap::new()),
            items: RwLock::new(HashMap::new()),
            tags: RwLock::new(HashMap::new()),
            names: OnceLock::new(),
            layout: OnceLock::new(),
            atlas: OnceLock::new(),
            potions: OnceLock::new(),
            potion_items: OnceLock::new(),
        }
    }

    /// The directory the bundle was extracted into.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The item manifest for a version.
    pub fn items(&self, version: JavaVersionId) -> Result<Arc<[ItemInfo]>, ResourceError> {
        if let Some(items) = read_cache(&self.items, &version) {
            return Ok(items);
        }
        let relative = format!("items/{}.json", version.as_str());
        let manifest: ItemManifest = match fs::read(self.root.join(&relative)) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|error| ResourceError::new(format!("invalid {relative}: {error}")))?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(ResourceError::new(format!(
                    "No item manifest for {}",
                    version.as_str()
                )));
            }
            Err(error) => {
                return Err(ResourceError::new(format!(
                    "cannot read {relative}: {error}"
                )));
            }
        };
        let items: Arc<[ItemInfo]> = manifest
            .items
            .into_iter()
            .map(|item| ItemInfo {
                id: item.id,
                name: item.readable,
                texture: (!item.texture.is_empty()).then_some(item.texture),
            })
            .collect();
        write_cache(&self.items, version, Arc::clone(&items));
        Ok(items)
    }

    /// The vanilla item tags for a version; versions without tags yield an empty map.
    pub fn vanilla_tags(&self, version: JavaVersionId) -> Result<Arc<VanillaTags>, ResourceError> {
        if let Some(tags) = read_cache(&self.tags, &version) {
            return Ok(tags);
        }
        let relative = format!("tags/{}.json", version.as_str());
        let tags: VanillaTags = match fs::read(self.root.join(&relative)) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|error| ResourceError::new(format!("invalid {relative}: {error}")))?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => VanillaTags::new(),
            Err(error) => {
                return Err(ResourceError::new(format!(
                    "cannot read {relative}: {error}"
                )));
            }
        };
        let tags = Arc::new(tags);
        write_cache(&self.tags, version, Arc::clone(&tags));
        Ok(tags)
    }

    /// The item manifest and vanilla tags for a version, decoded together.
    pub fn load_version_resources(
        &self,
        version: JavaVersionId,
    ) -> Result<Arc<LoadedVersionResources>, ResourceError> {
        if let Some(resources) = read_cache(&self.versions, &version) {
            return Ok(resources);
        }
        let items = self.items(version)?;
        let vanilla_tags = self.vanilla_tags(version)?;
        let resources = Arc::new(LoadedVersionResources::new(version, items, vanilla_tags));
        write_cache(&self.versions, version, Arc::clone(&resources));
        Ok(resources)
    }

    /// Atlas rectangles keyed by texture file name.
    pub fn atlas_layout(&self) -> Result<Arc<AtlasLayout>, ResourceError> {
        cached(&self.layout, || {
            let layout: AtlasLayout = self.read_json("texture-atlas.json")?;
            Ok(Arc::new(layout))
        })
    }

    /// The decoded item texture atlas.
    pub fn atlas_image(&self) -> Result<Arc<RgbaImage>, ResourceError> {
        cached(&self.atlas, || {
            let bytes = self.read_bytes("texture-atlas.webp")?;
            Ok(Arc::new(decode_atlas(&bytes)?))
        })
    }

    /// The atlas rectangle for a texture file name, when present.
    pub fn icon_rect(&self, texture: &str) -> Option<[f64; 4]> {
        self.atlas_layout().ok()?.get(texture).copied()
    }

    /// The cropped icon pixels for a latest-version item id.
    pub fn item_icon_pixels(&self, id: &str) -> Option<RgbaImage> {
        let items = self.items(LATEST_JAVA_VERSION).ok()?;
        let item = items.iter().find(|item| item.id == id)?;
        let rect = self.icon_rect(item.texture.as_deref()?)?;
        let atlas = self.atlas_image().ok()?;
        atlas::crop(&atlas, rect)
    }

    /// The bundled vanilla localization index.
    pub fn name_index(&self) -> Result<Arc<NameIndex>, ResourceError> {
        cached(&self.names, || {
            let names: NameIndex = self.read_json("vanilla/item-name-index.json")?;
            Ok(Arc::new(names))
        })
    }

    /// The localized item name for an id, falling back to `readable`.
    pub fn resolve_recipe_item_name(
        &self,
        id: &str,
        locale: &str,
        readable: &str,
    ) -> Result<String, ResourceError> {
        Ok(self.name_index()?.resolve_item_name(id, locale, readable))
    }

    /// The localized potion name for an id, falling back to the id.
    pub fn resolve_recipe_potion_name(
        &self,
        id: &str,
        locale: &str,
    ) -> Result<String, ResourceError> {
        Ok(self.name_index()?.resolve_potion_name(id, locale))
    }

    /// The localized enchantment or status effect name, when the index has one.
    pub fn resolve_minecraft_attribute_name(
        &self,
        category: AttributeCategory,
        id: &str,
        locale: &str,
    ) -> Result<Option<String>, ResourceError> {
        Ok(self.name_index()?.attribute_name(category, id, locale))
    }

    /// The English numeral for an enchantment level.
    pub fn minecraft_enchantment_level(&self, level: u32) -> Result<String, ResourceError> {
        Ok(self.name_index()?.enchantment_level(level))
    }

    /// A raw translation key, falling back to English.
    pub fn translate(&self, key: &str, locale: &str) -> Option<String> {
        self.name_index().ok()?.translate(key, locale)
    }

    /// Every potion id in the bundled vanilla list.
    pub fn potion_ids(&self) -> Result<Arc<[String]>, ResourceError> {
        cached(&self.potions, || {
            let ids: Vec<String> = self.read_json("vanilla/potions.json")?;
            Ok(ids.into())
        })
    }

    /// Every potion item variant in the bundled vanilla list.
    pub fn potion_items(&self) -> Result<Arc<[PotionItem]>, ResourceError> {
        cached(&self.potion_items, || {
            let items: Vec<PotionItem> = self.read_json("vanilla/potion-items.json")?;
            Ok(items.into())
        })
    }

    fn read_bytes(&self, relative: &str) -> Result<Vec<u8>, ResourceError> {
        fs::read(self.root.join(relative))
            .map_err(|error| ResourceError::new(format!("cannot read {relative}: {error}")))
    }

    fn read_json<T: DeserializeOwned>(&self, relative: &str) -> Result<T, ResourceError> {
        let bytes = self.read_bytes(relative)?;
        serde_json::from_slice(&bytes)
            .map_err(|error| ResourceError::new(format!("invalid {relative}: {error}")))
    }
}

fn cached<T: Clone>(
    slot: &OnceLock<Result<T, ResourceError>>,
    load: impl FnOnce() -> Result<T, ResourceError>,
) -> Result<T, ResourceError> {
    slot.get_or_init(load).clone()
}

fn decode_atlas(bytes: &[u8]) -> Result<RgbaImage, ResourceError> {
    let image = image::load_from_memory(bytes)
        .map_err(|error| ResourceError::new(format!("invalid texture-atlas.webp: {error}")))?;
    Ok(image.into_rgba8())
}

fn read_cache<K, V>(cache: &RwLock<HashMap<K, V>>, key: &K) -> Option<V>
where
    K: Eq + std::hash::Hash,
    V: Clone,
{
    let guard: RwLockReadGuard<'_, _> = cache
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.get(key).cloned()
}

fn write_cache<K, V>(cache: &RwLock<HashMap<K, V>>, key: K, value: V)
where
    K: Eq + std::hash::Hash,
{
    let mut guard: RwLockWriteGuard<'_, _> = cache
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.insert(key, value);
}

#[cfg(test)]
#[path = "../../../tests/shared/lab-minecraft/src/resources.rs"]
mod tests;

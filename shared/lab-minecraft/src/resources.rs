// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Loads and caches the bundled Minecraft documents from an extracted bundle root.

use std::collections::HashMap;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock, RwLockReadGuard, RwLockWriteGuard};

use image::RgbaImage;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::atlas::{self, AtlasLayout};
use crate::bundle;
use crate::item_names::{AttributeCategory, NameIndex};
use crate::types::{ItemInfo, JavaVersionId, LoadedVersionResources, VanillaTags};
use crate::versions::LATEST_JAVA_VERSION;

const ITEMS_DIRECTORY: &str = "items";
const TAGS_DIRECTORY: &str = "tags";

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
/// extracted bundle root. Successful loads are cached; failures can retry.
pub struct Resources {
    root: PathBuf,
    versions: RwLock<HashMap<JavaVersionId, Arc<LoadedVersionResources>>>,
    items: RwLock<HashMap<JavaVersionId, Arc<[ItemInfo]>>>,
    tags: RwLock<HashMap<JavaVersionId, Arc<VanillaTags>>>,
    names: Mutex<Option<Arc<NameIndex>>>,
    layout: Mutex<Option<Arc<AtlasLayout>>>,
    atlas: Mutex<Option<Arc<RgbaImage>>>,
    potions: Mutex<Option<Arc<[String]>>>,
    potion_items: Mutex<Option<Arc<[PotionItem]>>>,
}

impl Resources {
    /// Opens an extracted bundle root. Files are read lazily on first use.
    pub fn open(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            versions: RwLock::new(HashMap::new()),
            items: RwLock::new(HashMap::new()),
            tags: RwLock::new(HashMap::new()),
            names: Mutex::new(None),
            layout: Mutex::new(None),
            atlas: Mutex::new(None),
            potions: Mutex::new(None),
            potion_items: Mutex::new(None),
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
        let relative = format!("{ITEMS_DIRECTORY}/{}.json", version.as_str());
        let bytes = match bundle::read_verified(&self.root, &relative) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(ResourceError::new(format!(
                    "No item manifest for {}",
                    version.as_str()
                )));
            }
            Err(error) => return Err(read_error(&relative, error)),
        };
        let manifest: ItemManifest = serde_json::from_slice(&bytes)
            .map_err(|error| ResourceError::new(format!("invalid {relative}: {error}")))?;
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
        let tags = if version.meta().has_vanilla_tags {
            self.required_tags(version)?
        } else {
            VanillaTags::new()
        };
        let tags = Arc::new(tags);
        write_cache(&self.tags, version, Arc::clone(&tags));
        Ok(tags)
    }

    fn required_tags(&self, version: JavaVersionId) -> Result<VanillaTags, ResourceError> {
        let relative = format!("{TAGS_DIRECTORY}/{}.json", version.as_str());
        let bytes = match bundle::read_verified(&self.root, &relative) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(ResourceError::new(format!(
                    "missing vanilla tags for {}",
                    version.as_str()
                )));
            }
            Err(error) => return Err(read_error(&relative, error)),
        };
        serde_json::from_slice(&bytes)
            .map_err(|error| ResourceError::new(format!("invalid {relative}: {error}")))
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

    /// The decoded item texture atlas, cached for repeated single-icon lookups.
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

    /// Crops every icon in a version manifest, keyed by item id.
    ///
    /// The atlas is decoded once and dropped after cropping rather than kept
    /// in the bundle cache, so callers that only need icons do not retain it.
    pub fn item_icons(
        &self,
        version: JavaVersionId,
    ) -> Result<HashMap<String, RgbaImage>, ResourceError> {
        let items = self.items(version)?;
        let layout = self.atlas_layout()?;
        let atlas = decode_atlas(&self.read_bytes("texture-atlas.webp")?)?;
        Ok(items
            .iter()
            .filter_map(|item| Some((item.id.clone(), crop_item(item, &layout, &atlas)?)))
            .collect())
    }

    /// The cropped icon pixels for a latest-version item id.
    pub fn item_icon_pixels(&self, id: &str) -> Option<RgbaImage> {
        let items = self.items(LATEST_JAVA_VERSION).ok()?;
        let item = items.iter().find(|item| item.id == id)?;
        let layout = self.atlas_layout().ok()?;
        let atlas = self.atlas_image().ok()?;
        crop_item(item, &layout, &atlas)
    }

    /// The bundled vanilla localization index.
    pub fn name_index(&self) -> Result<Arc<NameIndex>, ResourceError> {
        cached(&self.names, || {
            let names: NameIndex = self.read_json("vanilla/item-name-index.json")?;
            Ok(Arc::new(names))
        })
    }

    /// The localized item name for an id, falling back to `readable` and then the id.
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
        bundle::read_verified(&self.root, relative).map_err(|error| read_error(relative, error))
    }

    fn read_json<T: DeserializeOwned>(&self, relative: &str) -> Result<T, ResourceError> {
        let bytes = self.read_bytes(relative)?;
        serde_json::from_slice(&bytes)
            .map_err(|error| ResourceError::new(format!("invalid {relative}: {error}")))
    }
}

fn cached<T: ?Sized>(
    slot: &Mutex<Option<Arc<T>>>,
    load: impl FnOnce() -> Result<Arc<T>, ResourceError>,
) -> Result<Arc<T>, ResourceError> {
    if let Some(value) = slot
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
    {
        return Ok(Arc::clone(value));
    }
    let value = load()?;
    let mut guard = slot
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    Ok(Arc::clone(guard.get_or_insert(value)))
}

fn decode_atlas(bytes: &[u8]) -> Result<RgbaImage, ResourceError> {
    let image = image::load_from_memory(bytes)
        .map_err(|error| ResourceError::new(format!("invalid texture-atlas.webp: {error}")))?;
    Ok(image.into_rgba8())
}

fn crop_item(item: &ItemInfo, layout: &AtlasLayout, atlas: &RgbaImage) -> Option<RgbaImage> {
    let texture = item.texture.as_deref()?;
    atlas::crop(atlas, *layout.get(texture)?)
}

fn read_error(relative: &str, error: io::Error) -> ResourceError {
    ResourceError::new(format!("cannot read {relative}: {error}"))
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

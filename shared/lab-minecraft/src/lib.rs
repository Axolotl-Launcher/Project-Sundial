// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

mod atlas;
mod bundle;
mod item_names;
mod resources;
mod types;
mod versions;

pub use atlas::{AtlasLayout, TEXTURE_ATLAS_HEIGHT, TEXTURE_ATLAS_WIDTH, crop};
pub use bundle::{
    BundleFile, archive_bytes, archive_digest_hex, manifest, read_verified, unpack_into, verify,
};
pub use item_names::{AttributeCategory, NameIndex};
pub use resources::{PotionItem, ResourceError, Resources};
pub use types::{
    ItemInfo, JavaVersionId, JavaVersionMeta, LoadedVersionResources, PackFormatVersion,
    VanillaTags,
};
pub use versions::{
    JAVA_VERSIONS, LATEST_JAVA_VERSION, compare_minecraft_versions, get_java_version_meta,
    is_version_at_least,
};

#[cfg(test)]
#[path = "../../../tests/shared/lab-minecraft/src/lib.rs"]
mod tests;

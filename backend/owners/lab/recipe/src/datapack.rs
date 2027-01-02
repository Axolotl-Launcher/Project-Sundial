// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeSet;
use std::fmt;
use std::io::{Cursor, Write};

use axlauncher_domain::pack::PackPath;
use axlauncher_lab_minecraft::{JavaVersionId, PackFormatVersion, get_java_version_meta};
use serde_json::{Map, Value};

use crate::identifier::ItemRef;
use crate::model::{CustomTag, TagEntryKind};
use crate::validation::valid_identifier_part;

pub const PACK_DESCRIPTION: &str = "Axolotl Recipe Generator";
const PACK_ICON: &[u8] = include_bytes!("../assets/datapack.png");
const RECIPE_NAMESPACE: &str = "crafting";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackContent {
    Text(String),
    Bytes(Vec<u8>),
}

impl PackContent {
    // no-trace: in-memory datapack layout and zip byte encoding.
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Text(text) => text.as_bytes(),
            Self::Bytes(bytes) => bytes,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackFile {
    pub path: String,
    pub content: PackContent,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DatapackRecipe {
    pub name: String,
    pub json: Value,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DatapackTag {
    pub namespace: String,
    pub id: String,
    pub values: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DatapackError {
    Unavailable(JavaVersionId),
    InvalidPath,
    Archive(String),
}

impl fmt::Display for DatapackError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable(version) => {
                write!(
                    formatter,
                    "Datapack export is not available for {}",
                    version.as_str()
                )
            }
            Self::InvalidPath => formatter.write_str("Invalid datapack entry path"),
            Self::Archive(detail) => {
                write!(formatter, "Unable to write the datapack archive: {detail}")
            }
        }
    }
}

impl std::error::Error for DatapackError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DatapackTimestamp {
    pub year: i16,
    pub month: i8,
    pub day: i8,
    pub hour: i8,
    pub minute: i8,
    pub second: i8,
}

impl DatapackTimestamp {
    // no-trace: in-memory datapack layout and zip byte encoding.
    pub fn now() -> Self {
        let now = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::system());
        Self {
            year: now.year(),
            month: now.month(),
            day: now.day(),
            hour: now.hour(),
            minute: now.minute(),
            second: now.second(),
        }
    }

    // no-trace: in-memory datapack layout and zip byte encoding.
    pub fn format(&self) -> String {
        format!(
            "{:04}{:02}{:02}-{:02}{:02}{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }
}

// no-trace: in-memory datapack layout and zip byte encoding.
pub fn create_datapack_file_name(version: JavaVersionId, timestamp: DatapackTimestamp) -> String {
    format!(
        "axolotl-recipes-{}-{}.zip",
        version.as_str(),
        timestamp.format()
    )
}

// no-trace: in-memory datapack layout and zip byte encoding.
pub fn current_datapack_file_name(version: JavaVersionId) -> String {
    create_datapack_file_name(version, DatapackTimestamp::now())
}

// no-trace: in-memory datapack layout and zip byte encoding.
pub fn create_datapack_description(product_names: &[String]) -> String {
    let names: Vec<String> = product_names
        .iter()
        .map(|name| name.trim())
        .filter(|name| !name.is_empty())
        .map(|name| format!("[{name}]"))
        .collect();
    if names.is_empty() {
        PACK_DESCRIPTION.to_string()
    } else {
        format!("{PACK_DESCRIPTION}\n{}", names.join(" "))
    }
}

// no-trace: in-memory datapack layout and zip byte encoding.
pub fn create_pack_mcmeta(pack_format: PackFormatVersion, description: &str) -> String {
    let mut pack = Map::new();
    pack.insert(
        "description".to_string(),
        Value::String(description.to_string()),
    );
    match pack_format {
        PackFormatVersion::Single(format) => {
            pack.insert("pack_format".to_string(), Value::from(format));
        }
        PackFormatVersion::MajorMinor { major, minor } => {
            let range = Value::Array(vec![Value::from(major), Value::from(minor)]);
            pack.insert("min_format".to_string(), range.clone());
            pack.insert("max_format".to_string(), range);
        }
    }
    let mut root = Map::new();
    root.insert("pack".to_string(), Value::Object(pack));
    serde_json::to_string_pretty(&Value::Object(root)).unwrap_or_default()
}

// no-trace: in-memory datapack layout and zip byte encoding.
pub fn create_datapack_files(
    version: JavaVersionId,
    recipes: &[DatapackRecipe],
    tags: &[DatapackTag],
    description: &str,
) -> Result<Vec<PackFile>, DatapackError> {
    let meta = get_java_version_meta(version);
    let (Some(pack_format), Some(recipe_dir), Some(tag_dir)) =
        (meta.pack_format, meta.recipe_dir, meta.tag_dir)
    else {
        return Err(DatapackError::Unavailable(version));
    };
    let mut files = vec![
        PackFile {
            path: "pack.mcmeta".to_string(),
            content: PackContent::Text(create_pack_mcmeta(pack_format, description)),
        },
        PackFile {
            path: "pack.png".to_string(),
            content: PackContent::Bytes(PACK_ICON.to_vec()),
        },
    ];
    for recipe in recipes {
        if !valid_identifier_part(&recipe.name, true) {
            return Err(DatapackError::InvalidPath);
        }
        files.push(PackFile {
            path: format!("data/{RECIPE_NAMESPACE}/{recipe_dir}/{}.json", recipe.name),
            content: PackContent::Text(pretty(&recipe.json)),
        });
    }
    for tag in tags {
        if !valid_identifier_part(&tag.namespace, false) || !valid_identifier_part(&tag.id, true) {
            return Err(DatapackError::InvalidPath);
        }
        let body = serde_json::json!({ "replace": false, "values": tag.values });
        files.push(PackFile {
            path: format!("data/{}/{tag_dir}/{}.json", tag.namespace, tag.id),
            content: PackContent::Text(pretty(&body)),
        });
    }
    validate_paths(&files)?;
    Ok(files)
}

fn validate_paths(files: &[PackFile]) -> Result<(), DatapackError> {
    let mut paths = BTreeSet::new();
    for file in files {
        let path = file.path.as_str();
        if !valid_identifier_part(path, true)
            || PackPath::parse(path).is_err()
            || !paths.insert(path)
        {
            return Err(DatapackError::InvalidPath);
        }
    }
    Ok(())
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}

// no-trace: in-memory datapack layout and zip byte encoding.
pub fn create_tag_files(custom_tags: &[CustomTag]) -> Vec<DatapackTag> {
    custom_tags
        .iter()
        .map(|tag| {
            let reference = ItemRef::parse(&tag.id);
            let values = tag
                .values
                .iter()
                .map(|entry| match entry.kind {
                    TagEntryKind::Tag => format!("#{}", entry.id),
                    TagEntryKind::Item => entry.id.clone(),
                })
                .collect();
            DatapackTag {
                namespace: reference.namespace,
                id: reference.id,
                values,
            }
        })
        .collect()
}

// no-trace: in-memory datapack layout and zip byte encoding.
pub fn create_datapack_zip(files: &[PackFile]) -> Result<Vec<u8>, DatapackError> {
    validate_paths(files)?;
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for file in files {
        writer
            .start_file(file.path.clone(), options)
            .map_err(archive_error)?;
        writer
            .write_all(file.content.as_bytes())
            .map_err(archive_error)?;
    }
    let cursor = writer.finish().map_err(archive_error)?;
    Ok(cursor.into_inner())
}

fn archive_error(error: impl fmt::Display) -> DatapackError {
    DatapackError::Archive(error.to_string())
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/recipe/src/datapack.rs"]
mod tests;

// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Banner item data: design JSON, give commands and the item NBT dialects of
//! older game versions, plus the importer for that same text.

mod command;
mod snbt;

use crate::colors::{DyeColor, DyeColor as Color};
use crate::design::{BannerDesign, BannerLayer};
use crate::patterns::{
    BannerPattern, MAX_BANNER_LAYERS, normalize_banner_pattern, pattern_definition,
};
use serde::{Deserialize, Serialize};
use std::fmt;

pub const BANNER_DESIGN_FORMAT: &str = "axolotl-banner";
pub const BANNER_DESIGN_VERSION: u32 = 1;

/// Largest import the parser accepts. A six layer design is a few hundred bytes.
pub const MAX_IMPORT_BYTES: usize = 256 * 1024;

/// Newest game version that still reads the legacy item NBT.
pub const BANNER_ITEM_NBT_MAX_VERSION: &str = "1.20.4";
/// Newest game version that still has one banner item for every dye.
pub const BANNER_CLASSIC_MAX_VERSION: &str = "1.12.2";

/// The item 1.12.2 and older use for every dye; the color lives in the damage value.
const CLASSIC_BANNER_ITEM: &str = "minecraft:banner";

/// Item data dialect to emit; defaults to the 1.20.5+ components.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BannerGameVersion {
    #[default]
    Modern,
    ItemNbt,
    Classic,
}

/// Shapes the export view can copy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BannerExportFormat {
    #[default]
    Give,
    Data,
    Json,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BannerParseErrorCode {
    Empty,
    Unsupported,
    TooLarge,
    InvalidColor,
    InvalidPattern,
    InvalidData,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BannerParseError {
    pub code: BannerParseErrorCode,
    pub detail: Option<String>,
}

impl BannerParseError {
    pub(super) fn new(code: BannerParseErrorCode, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: Some(detail.into()),
        }
    }

    pub(super) fn bare(code: BannerParseErrorCode) -> Self {
        Self { code, detail: None }
    }
}

impl fmt::Display for BannerParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.detail {
            Some(detail) => write!(f, "{:?}: {detail}", self.code),
            None => write!(f, "{:?}", self.code),
        }
    }
}

impl std::error::Error for BannerParseError {}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DesignFile<'a> {
    format: &'static str,
    version: u32,
    base_color: &'a DyeColor,
    layers: Vec<LayerEntry<'a>>,
}

#[derive(Serialize)]
struct LayerEntry<'a> {
    pattern: &'a BannerPattern,
    color: &'a DyeColor,
}

pub fn to_design_json(design: &BannerDesign) -> String {
    let file = DesignFile {
        format: BANNER_DESIGN_FORMAT,
        version: BANNER_DESIGN_VERSION,
        base_color: &design.base_color,
        layers: design
            .layers
            .iter()
            .map(|layer| LayerEntry {
                pattern: &layer.pattern,
                color: &layer.color,
            })
            .collect(),
    };
    let mut text = serde_json::to_string_pretty(&file).expect("banner design serializes");
    text.push('\n');
    text
}

/// `[{pattern:"minecraft:stripe_bottom",color:"red"}]`, empty when the banner is plain.
pub fn to_patterns_component(design: &BannerDesign) -> String {
    if design.layers.is_empty() {
        return "[]".into();
    }
    let entries = join_comma(design.layers.iter().map(|layer| {
        format!(
            "{{pattern:\"minecraft:{}\",color:\"{}\"}}",
            pattern_definition(layer.pattern).id,
            layer.color.id()
        )
    }));
    format!("[{entries}]")
}

fn join_comma(items: impl Iterator<Item = String>) -> String {
    let mut joined = String::new();
    for (index, item) in items.enumerate() {
        if index > 0 {
            joined.push(',');
        }
        joined.push_str(&item);
    }
    joined
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BannerCommandOptions {
    pub target: Option<String>,
    pub count: Option<i32>,
    pub version: BannerGameVersion,
}

/// Patterns the chosen export target cannot carry. Unknown pattern ids are
/// skipped by the game, so the caller warns before copying the command.
pub fn unsupported_patterns(
    design: &BannerDesign,
    version: BannerGameVersion,
) -> Vec<BannerPattern> {
    let newest = match version {
        BannerGameVersion::Modern => return Vec::new(),
        BannerGameVersion::Classic => BANNER_CLASSIC_MAX_VERSION,
        BannerGameVersion::ItemNbt => BANNER_ITEM_NBT_MAX_VERSION,
    };
    let mut missing = Vec::new();
    for layer in &design.layers {
        let Some(since) = pattern_definition(layer.pattern).since else {
            continue;
        };
        if compare_game_versions(since, newest).is_gt() && !missing.contains(&layer.pattern) {
            missing.push(layer.pattern);
        }
    }
    missing
}

/// Compares dotted version strings, treating missing segments as zero.
pub(super) fn compare_game_versions(left: &str, right: &str) -> std::cmp::Ordering {
    let parts = |value: &str| {
        value
            .split('.')
            .map(|part| part.parse::<i32>().unwrap_or(0))
            .collect::<Vec<_>>()
    };
    let (left, right) = (parts(left), parts(right));
    for index in 0..left.len().max(right.len()) {
        let difference =
            left.get(index).copied().unwrap_or(0) - right.get(index).copied().unwrap_or(0);
        if difference != 0 {
            return difference.cmp(&0);
        }
    }
    std::cmp::Ordering::Equal
}

pub fn to_give_command(design: &BannerDesign, options: &BannerCommandOptions) -> String {
    let target = options
        .target
        .as_deref()
        .map(str::trim)
        .filter(|target| !target.is_empty())
        .unwrap_or("@p");
    let count = options.count.unwrap_or(1).max(1);
    let data = to_item_data(design, options.version);
    if options.version == BannerGameVersion::Classic {
        // 1.12 and older take the count, a damage value and the tag after the item.
        let suffix = if data.is_empty() {
            String::new()
        } else {
            format!(" {data}")
        };
        return format!("/give {target} {CLASSIC_BANNER_ITEM} {count} 0{suffix}");
    }
    let item = design.base_color.banner_item();
    // The component or NBT hangs off the item id with no space in between.
    format!("/give {target} {item}{data} {count}")
}

pub fn to_item_data(design: &BannerDesign, version: BannerGameVersion) -> String {
    if version == BannerGameVersion::Modern {
        return if design.layers.is_empty() {
            String::new()
        } else {
            format!(
                "[minecraft:banner_patterns={}]",
                to_patterns_component(design)
            )
        };
    }
    // Every pre-1.20.5 version stores the same block entity tag.
    let base = design.base_color.nbt_index();
    // Those versions also store a short code here. Patterns added after the
    // 1.13 registry rename fall back to the id.
    let patterns = join_comma(design.layers.iter().map(|layer| {
        let color = format!("{}b", layer.color.nbt_index());
        let definition = pattern_definition(layer.pattern);
        let code = definition.short_code.unwrap_or(definition.id);
        format!("{{Pattern:\"{code}\",Color:{color}}}")
    }));
    format!("{{BlockEntityTag:{{Base:{base}b,Patterns:[{patterns}]}}}}")
}

pub fn parse_banner_text(text: &str) -> Result<BannerDesign, BannerParseError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(BannerParseError::bare(BannerParseErrorCode::Empty));
    }
    if trimmed.len() > MAX_IMPORT_BYTES {
        return Err(BannerParseError::new(
            BannerParseErrorCode::TooLarge,
            trimmed.len().to_string(),
        ));
    }
    if is_give_command(trimmed) {
        return command::parse_give_command(trimmed);
    }
    if trimmed.starts_with('[') {
        return snbt::from_component_data(trimmed, Color::White);
    }
    if trimmed.starts_with('{') {
        if let Ok(serde_json::Value::Object(value)) = serde_json::from_str(trimmed)
            && is_design_file(&value)
        {
            return from_design_file(&value);
        }
        return snbt::from_snbt(trimmed, Color::White);
    }
    Err(BannerParseError::bare(BannerParseErrorCode::Unsupported))
}

/// `^\/?\s*give\b` in the original importer.
fn is_give_command(text: &str) -> bool {
    let rest = text.strip_prefix('/').unwrap_or(text).trim_start();
    let mut chars = rest.chars();
    let prefix: String = chars.by_ref().take(4).collect();
    if !prefix.eq_ignore_ascii_case("give") {
        return false;
    }
    chars
        .next()
        .is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_'))
}

fn is_design_file(value: &serde_json::Map<String, serde_json::Value>) -> bool {
    value.get("format").and_then(serde_json::Value::as_str) == Some(BANNER_DESIGN_FORMAT)
        || value.contains_key("baseColor")
        || value.contains_key("layers")
        || (value.contains_key("base") && !value.contains_key("BlockEntityTag"))
}

fn from_design_file(
    value: &serde_json::Map<String, serde_json::Value>,
) -> Result<BannerDesign, BannerParseError> {
    let raw_layers = value
        .get("layers")
        .or_else(|| value.get("patterns"))
        .and_then(serde_json::Value::as_array);
    let mut layers = Vec::new();
    for entry in raw_layers.into_iter().flatten() {
        // A banner cannot hold more layers than the survival limit.
        if layers.len() >= MAX_BANNER_LAYERS {
            break;
        }
        let Some(record) = entry.as_object() else {
            continue;
        };
        let pattern_value = record.get("pattern").or_else(|| record.get("Pattern"));
        let pattern = require_pattern(pattern_value.and_then(serde_json::Value::as_str))?;
        let color_value = record.get("color").or_else(|| record.get("Color"));
        let color = parse_color_value(color_value).ok_or_else(|| {
            BannerParseError::new(BannerParseErrorCode::InvalidColor, json_detail(color_value))
        })?;
        layers.push(BannerLayer { pattern, color });
    }
    let base_value = value.get("baseColor").or_else(|| value.get("base"));
    let base_color = match base_value {
        Some(value) => Some(parse_color_value(Some(value)).ok_or_else(|| {
            BannerParseError::new(BannerParseErrorCode::InvalidColor, json_detail(Some(value)))
        })?),
        None => None,
    };
    let mut design = BannerDesign {
        base_color: base_color.unwrap_or(Color::White),
        layers,
    };
    design.clamp_layers();
    Ok(design)
}

fn parse_color_value(value: Option<&serde_json::Value>) -> Option<DyeColor> {
    match value? {
        serde_json::Value::Number(number) => DyeColor::from_nbt_index(number.as_i64()?),
        serde_json::Value::String(text) => DyeColor::normalize(text),
        _ => None,
    }
}

fn json_detail(value: Option<&serde_json::Value>) -> String {
    match value {
        Some(serde_json::Value::String(text)) => text.clone(),
        Some(value) => value.to_string(),
        None => "undefined".into(),
    }
}

pub(super) fn require_pattern(value: Option<&str>) -> Result<BannerPattern, BannerParseError> {
    value.and_then(normalize_banner_pattern).ok_or_else(|| {
        BannerParseError::new(
            BannerParseErrorCode::InvalidPattern,
            value.unwrap_or("undefined"),
        )
    })
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/banner/src/serialization.rs"]
mod tests;

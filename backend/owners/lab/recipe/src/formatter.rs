// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_lab_minecraft::{JavaVersionId, is_version_at_least};
use serde_json::{Map, Value};

use crate::identifier::ItemRef;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    V112,
    V113,
    V114,
    V1205,
    V1212,
}

#[derive(Clone, Copy, Debug)]
pub struct JavaRecipeFormatter {
    shape: Shape,
}

impl JavaRecipeFormatter {
    // no-trace: pure versioned JSON value formatting.
    pub fn for_version(version: JavaVersionId) -> Self {
        let shape = if version == JavaVersionId::V1p12 {
            Shape::V112
        } else if version == JavaVersionId::V1p13 {
            Shape::V113
        } else if is_version_at_least(version, "1.21.2") {
            Shape::V1212
        } else if is_version_at_least(version, "1.21") {
            Shape::V1205
        } else {
            Shape::V114
        };
        Self { shape }
    }

    // no-trace: pure versioned JSON value formatting.
    pub fn type_name(&self, base: &str) -> String {
        if self.shape == Shape::V112 || self.shape == Shape::V113 {
            base.to_string()
        } else {
            format!("minecraft:{base}")
        }
    }

    // no-trace: pure versioned JSON value formatting.
    pub fn ingredient(&self, reference: &ItemRef, is_tag: bool) -> Value {
        let raw = reference.raw_id();
        match self.shape {
            Shape::V112 => Value::Object(item_map(reference, true)),
            Shape::V113 | Shape::V114 | Shape::V1205 => Value::Object(item_or_tag_map(is_tag, raw)),
            Shape::V1212 => Value::String(if is_tag { format!("#{raw}") } else { raw }),
        }
    }

    // no-trace: pure versioned JSON value formatting.
    pub fn result(&self, reference: &ItemRef, count: Option<u32>) -> Value {
        let mut map = match self.shape {
            Shape::V112 => item_map(reference, true),
            Shape::V113 | Shape::V114 => item_map(reference, false),
            Shape::V1205 | Shape::V1212 => id_map(reference),
        };
        add_count(&mut map, count);
        Value::Object(map)
    }

    // no-trace: pure versioned JSON value formatting.
    pub fn cooking_result(&self, reference: &ItemRef, count: Option<u32>) -> Value {
        match self.shape {
            Shape::V112 | Shape::V113 | Shape::V114 => Value::String(reference.raw_id()),
            Shape::V1205 | Shape::V1212 => self.result(reference, count),
        }
    }

    // no-trace: pure versioned JSON value formatting.
    pub fn stonecutter_result(
        &self,
        reference: &ItemRef,
        count: Option<u32>,
    ) -> Map<String, Value> {
        let mut map = Map::new();
        match self.shape {
            Shape::V112 | Shape::V113 | Shape::V114 => {
                map.insert("result".to_string(), Value::String(reference.raw_id()));
                map.insert("count".to_string(), Value::from(count.unwrap_or(1)));
            }
            Shape::V1205 | Shape::V1212 => {
                map.insert("result".to_string(), self.result(reference, count));
            }
        }
        map
    }
}

fn item_map(reference: &ItemRef, legacy: bool) -> Map<String, Value> {
    let mut map = Map::new();
    map.insert("item".to_string(), Value::String(reference.raw_id()));
    if legacy && let Some(data) = reference.data {
        map.insert("data".to_string(), Value::from(data));
    }
    map
}

fn id_map(reference: &ItemRef) -> Map<String, Value> {
    let mut map = Map::new();
    map.insert("id".to_string(), Value::String(reference.raw_id()));
    map
}

fn item_or_tag_map(is_tag: bool, raw: String) -> Map<String, Value> {
    let mut map = Map::new();
    map.insert(
        if is_tag { "tag" } else { "item" }.to_string(),
        Value::String(raw),
    );
    map
}

fn add_count(map: &mut Map<String, Value>, count: Option<u32>) {
    if let Some(count) = count.filter(|count| *count > 0) {
        map.insert("count".to_string(), Value::from(count));
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/recipe/src/formatter.rs"]
mod tests;

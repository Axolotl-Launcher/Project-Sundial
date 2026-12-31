// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecipeType {
    Brewing,
    Crafting,
    Smelting,
    Blasting,
    Smoking,
    CampfireCooking,
    Stonecutter,
    Smithing,
    SmithingTrim,
    SmithingTransform,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum RecipeSlot {
    #[serde(rename = "crafting.1")]
    Crafting1,
    #[serde(rename = "crafting.2")]
    Crafting2,
    #[serde(rename = "crafting.3")]
    Crafting3,
    #[serde(rename = "crafting.4")]
    Crafting4,
    #[serde(rename = "crafting.5")]
    Crafting5,
    #[serde(rename = "crafting.6")]
    Crafting6,
    #[serde(rename = "crafting.7")]
    Crafting7,
    #[serde(rename = "crafting.8")]
    Crafting8,
    #[serde(rename = "crafting.9")]
    Crafting9,
    #[serde(rename = "crafting.result")]
    CraftingResult,
    #[serde(rename = "cooking.ingredient")]
    CookingIngredient,
    #[serde(rename = "cooking.result")]
    CookingResult,
    #[serde(rename = "stonecutter.ingredient")]
    StonecutterIngredient,
    #[serde(rename = "stonecutter.result")]
    StonecutterResult,
    #[serde(rename = "smithing.template")]
    SmithingTemplate,
    #[serde(rename = "smithing.base")]
    SmithingBase,
    #[serde(rename = "smithing.addition")]
    SmithingAddition,
    #[serde(rename = "smithing.result")]
    SmithingResult,
    #[serde(rename = "brewing.input")]
    BrewingInput,
    #[serde(rename = "brewing.reagent")]
    BrewingReagent,
    #[serde(rename = "brewing.result")]
    BrewingResult,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SlotValue {
    Item {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        count: Option<u32>,
        #[serde(flatten)]
        extra: BTreeMap<String, serde_json::Value>,
    },
    CustomItem {
        uid: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        count: Option<u32>,
        #[serde(flatten)]
        extra: BTreeMap<String, serde_json::Value>,
    },
    VanillaTag {
        id: String,
        #[serde(flatten)]
        extra: BTreeMap<String, serde_json::Value>,
    },
    CustomTag {
        uid: String,
        #[serde(flatten)]
        extra: BTreeMap<String, serde_json::Value>,
    },
}

impl SlotValue {
    // no-trace: pure recipe model accessor.
    pub fn is_tag(&self) -> bool {
        matches!(self, Self::VanillaTag { .. } | Self::CustomTag { .. })
    }

    // no-trace: pure recipe model accessor.
    pub fn count(&self) -> Option<u32> {
        match self {
            Self::Item { count, .. } | Self::CustomItem { count, .. } => *count,
            Self::VanillaTag { .. } | Self::CustomTag { .. } => None,
        }
    }

    // no-trace: pure recipe model accessor.
    pub fn set_count(&mut self, value: u32) {
        match self {
            Self::Item { count, .. } | Self::CustomItem { count, .. } => *count = Some(value),
            Self::VanillaTag { .. } | Self::CustomTag { .. } => {}
        }
    }

    // no-trace: pure recipe model accessor.
    pub fn custom_uid(&self) -> Option<&str> {
        match self {
            Self::CustomItem { uid, .. } | Self::CustomTag { uid, .. } => Some(uid),
            Self::Item { .. } | Self::VanillaTag { .. } => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomItem {
    pub uid: String,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub texture: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TagEntryKind {
    Item,
    Tag,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagValue {
    #[serde(rename = "type")]
    pub kind: TagEntryKind,
    pub id: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomTag {
    pub uid: String,
    pub id: String,
    #[serde(default)]
    pub values: Vec<TagValue>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrewingState {
    #[serde(default)]
    pub input_potion: String,
    #[serde(default)]
    pub reagent_potion: String,
    #[serde(default)]
    pub output_potion: String,
    #[serde(default = "empty_object")]
    pub input_predicate: String,
    #[serde(default = "empty_object")]
    pub reagent_predicate: String,
    #[serde(default = "empty_object")]
    pub output_components: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl Default for BrewingState {
    fn default() -> Self {
        Self {
            input_potion: String::new(),
            reagent_potion: String::new(),
            output_potion: String::new(),
            input_predicate: empty_object(),
            reagent_predicate: empty_object(),
            output_components: empty_object(),
            extra: BTreeMap::new(),
        }
    }
}

fn empty_object() -> String {
    "{}".to_string()
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CraftingOptions {
    #[serde(default)]
    pub shapeless: bool,
    #[serde(default)]
    pub keep_whitespace: bool,
    #[serde(default)]
    pub two_by_two: bool,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CookingOptions {
    #[serde(default)]
    pub time: Option<u32>,
    #[serde(default)]
    pub experience: f64,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmithingOptions {
    #[serde(default)]
    pub trim_pattern: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NameMode {
    #[default]
    Auto,
    Manual,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeState {
    pub id: String,
    pub recipe_type: RecipeType,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub category: String,
    #[serde(default = "default_true")]
    pub show_notification: bool,
    #[serde(default)]
    pub name_mode: NameMode,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub slots: BTreeMap<RecipeSlot, SlotValue>,
    #[serde(default)]
    pub crafting: CraftingOptions,
    #[serde(default)]
    pub brewing: Option<BrewingState>,
    #[serde(default)]
    pub cooking: CookingOptions,
    #[serde(default)]
    pub smithing: SmithingOptions,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

fn default_true() -> bool {
    true
}

impl RecipeState {
    // no-trace: pure recipe model accessor.
    pub fn new(recipe_type: RecipeType) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            recipe_type,
            group: String::new(),
            category: String::new(),
            show_notification: true,
            name_mode: NameMode::Auto,
            name: String::new(),
            slots: BTreeMap::new(),
            crafting: CraftingOptions::default(),
            brewing: Some(BrewingState::default()),
            cooking: CookingOptions::default(),
            smithing: SmithingOptions::default(),
            extra: BTreeMap::new(),
        }
    }
}

pub const PROJECT_VERSION: u32 = 2;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeProject {
    pub version: u32,
    pub selected_version: String,
    pub recipes: Vec<RecipeState>,
    pub selected_recipe_id: String,
    #[serde(default)]
    pub custom_items: Vec<CustomItem>,
    #[serde(default)]
    pub custom_tags: Vec<CustomTag>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl Default for RecipeProject {
    fn default() -> Self {
        let recipe = RecipeState::new(RecipeType::Crafting);
        Self {
            version: PROJECT_VERSION,
            selected_version: axlauncher_lab_minecraft::LATEST_JAVA_VERSION
                .as_str()
                .to_string(),
            selected_recipe_id: recipe.id.clone(),
            recipes: vec![recipe],
            custom_items: Vec::new(),
            custom_tags: Vec::new(),
            extra: BTreeMap::new(),
        }
    }
}

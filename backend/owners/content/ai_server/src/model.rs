// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use serde::de::{self, Deserializer, Visitor};
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;

/// The model types published by models.dev v2.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ModelType {
    Chat,
    Image,
    Video,
    Embedding,
    Reranking,
    Decision,
    Transcription,
    Speech,
    Realtime,
    Extraction,
    Audio,
    Other(String),
}

impl ModelType {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Chat => "chat",
            Self::Image => "image",
            Self::Video => "video",
            Self::Embedding => "embedding",
            Self::Reranking => "reranking",
            Self::Decision => "decision",
            Self::Transcription => "transcription",
            Self::Speech => "speech",
            Self::Realtime => "realtime",
            Self::Extraction => "extraction",
            Self::Audio => "audio",
            Self::Other(value) => value,
        }
    }
}

impl fmt::Display for ModelType {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl From<&str> for ModelType {
    fn from(value: &str) -> Self {
        match value {
            "chat" => Self::Chat,
            "image" => Self::Image,
            "video" => Self::Video,
            "embedding" => Self::Embedding,
            "reranking" => Self::Reranking,
            "decision" => Self::Decision,
            "transcription" => Self::Transcription,
            "speech" => Self::Speech,
            "realtime" => Self::Realtime,
            "extraction" => Self::Extraction,
            "audio" => Self::Audio,
            other => Self::Other(other.to_owned()),
        }
    }
}

impl FromStr for ModelType {
    type Err = std::convert::Infallible;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Ok(Self::from(value))
    }
}

impl Serialize for ModelType {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

struct ModelTypeVisitor;

impl Visitor<'_> for ModelTypeVisitor {
    type Value = ModelType;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a models.dev model type")
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
        if value.is_empty() {
            return Err(E::custom("model type must not be empty"));
        }
        Ok(ModelType::from(value))
    }
}

impl<'de> Deserialize<'de> for ModelType {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_str(ModelTypeVisitor)
    }
}

/// The v2 catalog index document.
#[derive(Debug, Clone, Deserialize)]
pub struct Index {
    pub version: u32,
    pub providers: BTreeMap<String, ProviderSummary>,
}

/// One provider entry in the v2 index.
#[derive(Debug, Clone, Deserialize)]
pub struct ProviderSummary {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub doc: Option<String>,
    #[serde(default)]
    pub env: Vec<String>,
    #[serde(default)]
    pub hash: Option<String>,
    #[serde(default)]
    pub bytes: Option<u64>,
    #[serde(default)]
    pub model_count: Option<u64>,
    #[serde(default)]
    pub types: Vec<ModelType>,
    /// Whether this provider shard is present in the verified local cache.
    #[serde(skip)]
    pub cached: bool,
    /// Whether the cached shard no longer matches the latest cached index.
    #[serde(skip)]
    pub stale: bool,
}

/// One provider shard in the v2 API.
#[derive(Debug, Clone, Deserialize)]
pub struct ProviderDocument {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub doc: Option<String>,
    #[serde(default)]
    pub env: Vec<String>,
    pub models: BTreeMap<String, Model>,
}

/// A model entry from a provider shard. Unknown fields remain ignored so new
/// v2 metadata does not break an older launcher.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Model {
    pub id: String,
    #[serde(default)]
    pub canonical_id: Option<String>,
    #[serde(rename = "type")]
    pub model_type: ModelType,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub family: Option<String>,
    #[serde(default)]
    pub open_weights: Option<bool>,
    #[serde(default)]
    pub knowledge: Option<String>,
    #[serde(default)]
    pub release_date: Option<String>,
    #[serde(default)]
    pub last_updated: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    /// Provider-specific experimental modes; kept as raw JSON so new mode
    /// shapes remain readable across experimental v2 revisions.
    #[serde(default)]
    pub experimental: Option<Value>,
    #[serde(default)]
    pub modalities: Modalities,
    #[serde(default, deserialize_with = "deserialize_capabilities")]
    pub capabilities: Capabilities,
    #[serde(default)]
    pub limit: Limit,
    #[serde(default, deserialize_with = "deserialize_cost")]
    pub cost: Cost,
    #[serde(default)]
    pub api: BTreeMap<String, ApiEndpoint>,
    #[serde(default)]
    pub recommended_api: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Modalities {
    #[serde(default)]
    pub input: Vec<String>,
    #[serde(default)]
    pub output: Vec<String>,
}

/// Normalized capability flags from the nested v2 capability objects.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Capabilities {
    #[serde(default, deserialize_with = "deserialize_support")]
    pub tools: bool,
    #[serde(default, deserialize_with = "deserialize_reasoning")]
    pub reasoning: bool,
    #[serde(default)]
    pub reasoning_effort: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_cache")]
    pub cache: bool,
    #[serde(default)]
    pub structured_output: bool,
    #[serde(default)]
    pub temperature: bool,
    #[serde(default)]
    pub top_p: bool,
    #[serde(default)]
    pub top_k: bool,
    #[serde(default)]
    pub system_updates: bool,
    #[serde(default)]
    pub batch: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Limit {
    #[serde(default)]
    pub context: Option<u64>,
    #[serde(default)]
    pub input: Option<u64>,
    #[serde(default)]
    pub output: Option<u64>,
    #[serde(default)]
    pub request_bytes: Option<u64>,
}

/// Text pricing summary in USD per million tokens. Cache write pricing is the
/// lowest published lifetime when a provider charges different cache TTLs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cost {
    pub input: Option<f64>,
    pub output: Option<f64>,
    pub cache_read: Option<f64>,
    pub cache_write: Option<f64>,
}

/// One protocol endpoint advertised for a model.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ApiEndpoint {
    pub base_url: String,
    #[serde(default)]
    pub path: Option<String>,
}

#[derive(Deserialize, Default)]
struct SupportRaw {
    #[serde(default)]
    supported: bool,
}

#[derive(Deserialize, Default)]
struct ReasoningRaw {
    #[serde(default)]
    supported: bool,
    #[serde(default)]
    effort: Vec<String>,
}

#[derive(Deserialize, Default)]
struct CapabilitiesRaw {
    #[serde(default)]
    tools: Option<SupportRaw>,
    #[serde(default)]
    reasoning: Option<ReasoningRaw>,
    #[serde(default, deserialize_with = "deserialize_cache")]
    cache: bool,
    #[serde(default)]
    structured_output: Option<bool>,
    #[serde(default)]
    temperature: Option<bool>,
    #[serde(default)]
    top_p: Option<bool>,
    #[serde(default)]
    top_k: Option<bool>,
    #[serde(default)]
    system_updates: Option<bool>,
    #[serde(default)]
    batch: Option<bool>,
}

fn deserialize_capabilities<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Capabilities, D::Error> {
    let raw = CapabilitiesRaw::deserialize(deserializer)?;
    Ok(Capabilities {
        tools: raw.tools.is_some_and(|support| support.supported),
        reasoning: raw
            .reasoning
            .as_ref()
            .is_some_and(|support| support.supported),
        reasoning_effort: raw
            .reasoning
            .map(|support| support.effort)
            .unwrap_or_default(),
        cache: raw.cache,
        structured_output: raw.structured_output.unwrap_or(false),
        temperature: raw.temperature.unwrap_or(false),
        top_p: raw.top_p.unwrap_or(false),
        top_k: raw.top_k.unwrap_or(false),
        system_updates: raw.system_updates.unwrap_or(false),
        batch: raw.batch.unwrap_or(false),
    })
}

fn deserialize_support<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(SupportRaw::deserialize(deserializer)?.supported)
}

fn deserialize_reasoning<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(ReasoningRaw::deserialize(deserializer)?.supported)
}

fn deserialize_cache<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    let value = Value::deserialize(deserializer)?;
    match value {
        Value::Bool(supported) => Ok(supported),
        Value::Object(cache) => {
            Ok(cache.contains_key("explicit") || cache.contains_key("implicit"))
        }
        Value::Null => Ok(false),
        _ => Err(de::Error::custom(
            "cache capability must be a boolean or cache support object",
        )),
    }
}

fn deserialize_cost<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Cost, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(cost_from_value(&value))
}

fn cost_from_value(value: &Value) -> Cost {
    let text = value.get("text");
    let input = text.and_then(|value| value.get("input"));
    let output = text.and_then(|value| value.get("output"));
    Cost {
        input: input
            .and_then(|value| value.get("price"))
            .and_then(Value::as_f64),
        output: output
            .and_then(|value| value.get("price"))
            .and_then(Value::as_f64),
        cache_read: input
            .and_then(|value| value.get("cache"))
            .and_then(|value| value.get("read"))
            .and_then(Value::as_f64),
        cache_write: input
            .and_then(|value| value.get("cache"))
            .and_then(|value| value.get("write"))
            .and_then(cache_write_price),
    }
}

fn cache_write_price(value: &Value) -> Option<f64> {
    if let Some(price) = value.as_f64() {
        return Some(price);
    }
    value
        .as_object()?
        .values()
        .filter_map(Value::as_f64)
        .min_by(f64::total_cmp)
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/content/ai_server/src/model.rs"]
mod tests;

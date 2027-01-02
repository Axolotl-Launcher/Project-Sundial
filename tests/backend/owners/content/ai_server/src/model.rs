// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const PROVIDER: &[u8] = br#"{
  "id": "anthropic",
  "name": "Anthropic",
  "doc": "https://docs.anthropic.com",
  "env": ["ANTHROPIC_API_KEY"],
  "models": {
    "claude-test": {
      "id": "claude-test",
      "canonical_id": "anthropic/claude-test",
      "type": "chat",
      "name": "Claude Test",
      "description": "Test model",
      "family": "claude",
      "open_weights": false,
      "release_date": "2026-06-07",
      "modalities": { "input": ["text", "image/png"], "output": ["text"] },
      "capabilities": {
        "tools": { "supported": true },
        "reasoning": { "supported": true, "effort": ["low", "high"] },
        "cache": { "explicit": { "ttl": ["5m"] } },
        "structured_output": true,
        "temperature": false,
        "batch": true,
        "future_field": 1
      },
      "limit": { "context": 1000000, "output": 128000 },
      "cost": {
        "text": {
          "input": { "price": 3, "cache": { "read": 0.3, "write": { "5m": 3.75, "1h": 6 } } },
          "output": { "price": 15 }
        }
      },
      "api": {
        "messages": { "base_url": "https://api.anthropic.com/v1" },
        "chat-completions": { "base_url": "https://api.anthropic.com/v1", "path": "/messages" }
      },
      "recommended_api": "messages",
      "unknown_future_field": true
    },
    "claude-image": {
      "id": "claude-image",
      "type": "image",
      "name": "Claude Image",
      "capabilities": { "tools": { "supported": false }, "reasoning": { "supported": false } }
    }
  }
}"#;

#[test]
fn provider_fixture_parses_nested_capabilities_limits_costs_and_endpoints() {
    let document: ProviderDocument = serde_json::from_slice(PROVIDER).unwrap();
    assert_eq!(document.id, "anthropic");
    assert_eq!(document.env, ["ANTHROPIC_API_KEY"]);
    let model = document.models.get("claude-test").unwrap();
    assert_eq!(model.model_type, ModelType::Chat);
    assert_eq!(model.canonical_id.as_deref(), Some("anthropic/claude-test"));
    assert_eq!(model.modalities.input, ["text", "image/png"]);
    assert!(model.capabilities.tools);
    assert!(model.capabilities.reasoning);
    assert_eq!(model.capabilities.reasoning_effort, ["low", "high"]);
    assert!(model.capabilities.cache);
    assert!(model.capabilities.structured_output);
    assert!(!model.capabilities.temperature);
    assert!(model.capabilities.batch);
    assert_eq!(model.limit.context, Some(1_000_000));
    assert_eq!(model.limit.output, Some(128_000));
    assert_eq!(model.cost.input, Some(3.0));
    assert_eq!(model.cost.output, Some(15.0));
    assert_eq!(model.cost.cache_read, Some(0.3));
    assert_eq!(model.cost.cache_write, Some(3.75));
    assert_eq!(
        model
            .api
            .get("chat-completions")
            .and_then(|api| api.path.as_deref()),
        Some("/messages")
    );
    assert_eq!(model.recommended_api.as_deref(), Some("messages"));

    let image = document.models.get("claude-image").unwrap();
    assert_eq!(image.model_type, ModelType::Image);
    assert!(!image.capabilities.tools);
    assert!(image.modalities.input.is_empty());
}

#[test]
fn unknown_model_types_are_retained_and_round_trip_through_serde() {
    let kind = ModelType::from("future-kind");
    assert_eq!(kind, ModelType::Other("future-kind".into()));
    assert_eq!(kind.as_str(), "future-kind");
    assert_eq!("chat".parse::<ModelType>().unwrap(), ModelType::Chat);
    assert_eq!(serde_json::to_string(&kind).unwrap(), "\"future-kind\"");
    let parsed: ModelType = serde_json::from_str("\"embedding\"").unwrap();
    assert_eq!(parsed, ModelType::Embedding);
}

#[test]
fn cost_prices_accept_a_single_cache_write_number() {
    let model: Model = serde_json::from_str(
        r#"{
          "id": "m", "type": "chat", "name": "M",
          "cost": { "text": { "input": { "price": 1, "cache": { "read": 0.5, "write": 1.25 } }, "output": { "price": 2 } } }
        }"#,
    )
    .unwrap();
    assert_eq!(model.cost.cache_write, Some(1.25));
    assert!(!model.capabilities.tools);
    assert!(!model.capabilities.cache);
}

#[test]
fn malformed_present_prices_are_rejected_while_absent_cost_stays_optional() {
    let malformed = [
        "[]",
        "1",
        "null",
        r#"{"text": 1}"#,
        r#"{"text": {"input": {"price": "1"}}}"#,
        r#"{"text": {"input": {"price": -1}}}"#,
        r#"{"text": {"input": {"cache": {"read": "x"}}}}"#,
        r#"{"text": {"input": {"cache": {"write": []}}}}"#,
        r#"{"text": {"output": {"price": true}}}"#,
    ];
    for cost in malformed {
        let json = format!(r#"{{"id":"m","type":"chat","name":"M","cost":{cost}}}"#);
        assert!(serde_json::from_str::<Model>(&json).is_err(), "{cost}");
    }
    let absent: Model = serde_json::from_str(r#"{"id":"m","type":"chat","name":"M"}"#).unwrap();
    assert_eq!(absent.cost, crate::Cost::default());
}

#[test]
fn disabled_cache_and_experimental_mode_objects_are_accepted() {
    let model: Model = serde_json::from_str(
        r#"{
          "id": "m", "type": "chat", "name": "M",
          "capabilities": {
            "tools": { "supported": false },
            "reasoning": { "supported": false },
            "cache": false
          },
          "experimental": {
            "modes": { "priority": { "body": { "service_tier": "priority" } } }
          }
        }"#,
    )
    .unwrap();
    assert!(!model.capabilities.cache);
    assert!(model.experimental.is_some());
}

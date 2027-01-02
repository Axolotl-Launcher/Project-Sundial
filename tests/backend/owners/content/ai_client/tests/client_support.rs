// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ai_client::{ChatRequest, Message, ModelCatalog, ToolChoice, ToolDefinition};
use axlauncher_ai_server::{
    AiError, ApiKeyInput, AuthConfig, Model, ProviderAuthMode, ProviderSelection,
};
use serde_json::json;

use super::support::Canned;

pub fn success(body: impl Into<Vec<u8>>) -> Canned {
    Canned {
        status: 200,
        chunks: vec![Ok(body.into())],
    }
}

pub fn demo_request() -> ChatRequest {
    ChatRequest {
        messages: vec![
            Message::System("be brief".into()),
            Message::User("hi".into()),
        ],
        max_output_tokens: Some(42),
        temperature: Some(0.5),
        top_p: Some(0.9),
        tools: vec![ToolDefinition {
            name: "lookup".into(),
            description: Some("Find a value".into()),
            parameters: json!({"type": "object"}),
        }],
        tool_choice: Some(ToolChoice::Auto),
        ..ChatRequest::default()
    }
}

pub fn demo_model() -> Model {
    serde_json::from_value(json!({
        "id": "demo-model",
        "type": "chat",
        "name": "Demo Model",
        "capabilities": {
            "tools": {"supported": true},
            "temperature": true,
            "top_p": true,
            "top_k": true
        },
        "limit": {"output": 1000, "request_bytes": 2048},
        "api": {
            "chat-completions": {"base_url": "https://api.demo.test/v1"},
            "responses": {"base_url": "https://api.demo.test/v1"},
            "messages": {"base_url": "https://api.demo.test/v1", "path": "/v1/messages"}
        },
        "recommended_api": "messages"
    }))
    .unwrap()
}

pub fn selection(auth: ProviderAuthMode, base_url: Option<&str>) -> ProviderSelection {
    ProviderSelection {
        requested_provider: "demo".into(),
        provider_id: "demo".into(),
        provider_name: "Demo".into(),
        auth,
        fallback: false,
        base_url: base_url.map(str::to_owned),
        custom_models: Vec::new(),
    }
}

pub struct FakeCatalog {
    pub selection: ProviderSelection,
    pub model: Result<Model, AiError>,
}

impl ModelCatalog for FakeCatalog {
    fn select_provider(
        &self,
        _: &ApiKeyInput,
        _: &str,
        _: &AuthConfig,
    ) -> Result<ProviderSelection, AiError> {
        Ok(self.selection.clone())
    }

    fn model(&self, _: &str, _: &str) -> Result<Model, AiError> {
        self.model.clone()
    }
}

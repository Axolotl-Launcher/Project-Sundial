// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

mod client_support;
mod support;

use axlauncher_ai_client::{
    AiClient, AiClientError, ChatProtocol, ChatRequest, FinishReason, Message, ToolChoice,
    ToolDefinition, Usage, resolve_target,
};
use axlauncher_ai_server::{AiError, ApiKeyInput, AuthConfig, ProviderAuthMode};
use serde_json::{Value, json};

use client_support::*;
use support::*;

#[test]
fn catalog_resolution_uses_recommended_protocol_and_capabilities() {
    let catalog = FakeCatalog {
        selection: selection(ProviderAuthMode::Credential, None),
        model: Ok(demo_model()),
    };
    let resolved = resolve_target(
        &catalog,
        &custom_key(),
        "demo",
        "demo-model",
        None,
        &AuthConfig::default(),
    )
    .unwrap();
    assert_eq!(resolved.protocol, ChatProtocol::Messages);
    assert_eq!(resolved.url, "https://api.demo.test/v1/v1/messages");
    assert_eq!(resolved.output_limit, Some(1000));
    assert_eq!(resolved.request_limit, Some(2048));
    assert!(resolved.supports_tools);
    assert!(!resolved.allow_http);
}

#[test]
fn custom_base_url_allows_http_but_catalog_http_is_rejected() {
    let catalog = FakeCatalog {
        selection: selection(
            ProviderAuthMode::Anonymous,
            Some("http://127.0.0.1:8080/v1/"),
        ),
        model: Err(AiError::ProviderNotCached("demo".into())),
    };
    let resolved = resolve_target(
        &catalog,
        &ApiKeyInput::Missing,
        "demo",
        "demo-model",
        Some(ChatProtocol::ChatCompletions),
        &AuthConfig::default(),
    )
    .unwrap();
    assert_eq!(resolved.url, "http://127.0.0.1:8080/v1/chat/completions");
    assert!(resolved.allow_http);
    assert_eq!(resolved.auth, ProviderAuthMode::Anonymous);
}

#[test]
fn http_catalog_endpoint_is_rejected_without_a_custom_override() {
    let mut model = demo_model();
    model.api.get_mut("chat-completions").unwrap().base_url = "http://api.demo.test/v1".into();
    let catalog = FakeCatalog {
        selection: selection(ProviderAuthMode::Credential, None),
        model: Ok(model),
    };
    let error = resolve_target(
        &catalog,
        &custom_key(),
        "demo",
        "demo-model",
        Some(ChatProtocol::ChatCompletions),
        &AuthConfig::default(),
    )
    .unwrap_err();
    assert!(matches!(error, AiClientError::InvalidEndpoint(_)));
}

#[tokio::test]
async fn chat_completions_request_and_response_are_normalized() {
    let response = json!({
        "model": "demo-model-2026",
        "choices": [{
            "message": {
                "role": "assistant",
                "content": "hello",
                "tool_calls": [{
                    "id": "call_1",
                    "type": "function",
                    "function": {"name": "lookup", "arguments": "{\"q\":\"x\"}"}
                }]
            },
            "finish_reason": "tool_calls"
        }],
        "usage": {
            "prompt_tokens": 12,
            "completion_tokens": 4,
            "prompt_tokens_details": {"cached_tokens": 2}
        }
    });
    let transport = FakeTransport::new(vec![success(response.to_string())]);
    let client = AiClient::new(transport.clone());
    let target = resolved_target(
        ChatProtocol::ChatCompletions,
        ProviderAuthMode::Credential,
        "https://api.demo.test/v1/chat/completions",
        false,
    );
    let request = demo_request();
    let response = client.chat(&target, &custom_key(), &request).await.unwrap();
    assert_eq!(response.message.text, "hello");
    assert_eq!(response.message.tool_calls.len(), 1);
    assert_eq!(response.message.tool_calls[0].name, "lookup");
    assert_eq!(response.finish_reason, FinishReason::ToolCalls);
    assert_eq!(
        response.usage,
        Usage {
            input_tokens: 12,
            output_tokens: 4,
            cached_input_tokens: 2
        }
    );
    assert_eq!(response.model.as_deref(), Some("demo-model-2026"));
    assert_chat_capture(&transport.captured());
}

fn assert_chat_capture(captured: &[Captured]) {
    assert_eq!(captured.len(), 1);
    assert!(captured[0].post);
    assert_eq!(captured[0].url, "https://api.demo.test/v1/chat/completions");
    assert_eq!(captured[0].bearer.as_deref(), Some("sk-test-secret"));
    assert!(captured[0].api_key.is_none());
    assert!(!captured[0].http_allowed);
    assert!(
        captured[0]
            .headers
            .iter()
            .any(|(name, value)| name == "accept" && value == "application/json")
    );
    let body: Value = serde_json::from_str(&captured[0].body).unwrap();
    assert_eq!(body["model"], "demo-model");
    assert_eq!(body["max_tokens"], 42);
    assert_eq!(body["messages"][0]["role"], "system");
    assert_eq!(body["messages"][1]["content"], "hi");
    assert_eq!(body["tools"][0]["function"]["name"], "lookup");
    assert_eq!(body["tool_choice"], "auto");
    assert_eq!(body["stream"], false);
}

#[tokio::test]
async fn anonymous_target_never_forwards_a_key() {
    let body = json!({
        "choices": [{"message": {"content": "ok"}, "finish_reason": "stop"}]
    });
    let transport = FakeTransport::new(vec![success(body.to_string())]);
    let client = AiClient::new(transport.clone());
    let target = resolved_target(
        ChatProtocol::ChatCompletions,
        ProviderAuthMode::Anonymous,
        "http://127.0.0.1:8080/v1/chat/completions",
        true,
    );
    client
        .chat(&target, &custom_key(), &ChatRequest::user("hi"))
        .await
        .unwrap();
    let captured = transport.captured();
    assert_eq!(captured[0].bearer, None);
    assert_eq!(captured[0].api_key, None);
    assert!(captured[0].http_allowed);
}

#[tokio::test]
async fn missing_key_target_requires_a_key_before_sending() {
    let transport = FakeTransport::new(Vec::new());
    let client = AiClient::new(transport.clone());
    let target = resolved_target(
        ChatProtocol::ChatCompletions,
        ProviderAuthMode::Credential,
        "https://api.demo.test/v1/chat/completions",
        false,
    );
    let error = client
        .chat(&target, &ApiKeyInput::Missing, &ChatRequest::user("hi"))
        .await
        .unwrap_err();
    assert!(matches!(error, AiClientError::MissingCredential(_)));
    assert!(transport.captured().is_empty());
}

#[tokio::test]
async fn capability_validation_rejects_unsupported_parameters() {
    let transport = FakeTransport::new(Vec::new());
    let client = AiClient::new(transport);
    let mut target = resolved_target(
        ChatProtocol::ChatCompletions,
        ProviderAuthMode::Credential,
        "https://api.demo.test/v1/chat/completions",
        false,
    );
    target.supports_temperature = false;
    let error = client
        .chat(
            &target,
            &custom_key(),
            &ChatRequest {
                temperature: Some(0.2),
                ..ChatRequest::user("hi")
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(error, AiClientError::UnsupportedCapability { .. }));
    let mut target = resolved_target(
        ChatProtocol::ChatCompletions,
        ProviderAuthMode::Credential,
        "https://api.demo.test/v1/chat/completions",
        false,
    );
    target.output_limit = Some(10);
    let error = client
        .chat(
            &target,
            &custom_key(),
            &ChatRequest {
                max_output_tokens: Some(11),
                ..ChatRequest::user("hi")
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(error, AiClientError::InvalidRequest(_)));
}

#[tokio::test]
async fn top_k_is_rejected_for_chat_and_responses_protocols() {
    let transport = FakeTransport::new(Vec::new());
    let client = AiClient::new(transport.clone());
    for (protocol, url) in [
        (
            ChatProtocol::ChatCompletions,
            "https://api.demo.test/v1/chat/completions",
        ),
        (
            ChatProtocol::Responses,
            "https://api.demo.test/v1/responses",
        ),
    ] {
        let target = resolved_target(protocol, ProviderAuthMode::Credential, url, false);
        let error = client
            .chat(
                &target,
                &custom_key(),
                &ChatRequest {
                    top_k: Some(5),
                    ..ChatRequest::user("hi")
                },
            )
            .await
            .unwrap_err();
        assert!(matches!(error, AiClientError::InvalidRequest(_)));
    }
    assert!(transport.captured().is_empty());
}

#[tokio::test]
async fn provider_error_is_bounded_and_redacts_the_key() {
    let message = format!("bad key sk-test-secret\n{}", "x".repeat(5000));
    let error_body = json!({"error": {"message": message}}).to_string();
    let transport = FakeTransport::new(vec![Canned {
        status: 401,
        chunks: vec![Ok(error_body.into_bytes())],
    }]);
    let client = AiClient::new(transport);
    let target = resolved_target(
        ChatProtocol::Messages,
        ProviderAuthMode::Credential,
        "https://api.demo.test/v1/messages",
        false,
    );
    let error = client
        .chat(&target, &custom_key(), &ChatRequest::user("hi"))
        .await
        .unwrap_err();
    let AiClientError::Provider { status, message } = error else {
        panic!("expected provider error");
    };
    assert_eq!(status, 401);
    assert!(!message.contains("sk-test-secret"));
    assert!(message.contains("[redacted]"));
    assert!(!message.contains('\n'));
    assert!(message.len() <= 2052);
}

#[tokio::test]
async fn anthropic_response_maps_tool_use_and_system_messages() {
    let response = json!({
        "model": "claude-demo",
        "content": [
            {"type": "text", "text": "thinking"},
            {"type": "tool_use", "id": "tool_1", "name": "lookup", "input": {"q": "x"}}
        ],
        "stop_reason": "tool_use",
        "usage": {"input_tokens": 4, "output_tokens": 3}
    });
    let transport = FakeTransport::new(vec![success(response.to_string())]);
    let client = AiClient::new(transport.clone());
    let target = resolved_target(
        ChatProtocol::Messages,
        ProviderAuthMode::Credential,
        "https://api.demo.test/v1/messages",
        false,
    );
    let request = ChatRequest {
        messages: vec![
            Message::System("rules".into()),
            Message::User("hi".into()),
            Message::Assistant {
                text: Some("calling".into()),
                tool_calls: vec![axlauncher_ai_client::ToolCall {
                    id: "tool_0".into(),
                    name: "lookup".into(),
                    arguments: "{\"q\":\"y\"}".into(),
                }],
            },
            Message::Tool {
                call_id: "tool_0".into(),
                content: "result".into(),
            },
        ],
        tools: vec![ToolDefinition {
            name: "lookup".into(),
            description: Some("Find".into()),
            parameters: json!({"type": "object"}),
        }],
        tool_choice: Some(ToolChoice::Required),
        ..ChatRequest::default()
    };
    let response = client.chat(&target, &custom_key(), &request).await.unwrap();
    assert_eq!(response.message.text, "thinking");
    assert_eq!(response.message.tool_calls[0].arguments, "{\"q\":\"x\"}");
    assert_eq!(response.finish_reason, FinishReason::ToolCalls);
    let body: Value = serde_json::from_str(&transport.captured()[0].body).unwrap();
    assert_eq!(body["messages"][1]["content"][1]["input"]["q"], "y");
    assert_eq!(body["messages"][2]["content"][0]["type"], "tool_result");
    assert_eq!(body["tool_choice"]["type"], "any");
    assert_eq!(body["max_tokens"], 128_000);
}

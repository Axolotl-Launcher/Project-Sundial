// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

mod support;

use axlauncher_ai_client::{
    AiClient, AiClientError, ChatProtocol, ChatRequest, FinishReason, Message, StreamEvent,
    ToolDefinition, Usage,
};
use axlauncher_ai_server::ProviderAuthMode;
use futures::StreamExt;
use serde_json::{Value, json};

use support::*;

fn stream(chunks: Vec<&str>) -> Canned {
    Canned {
        status: 200,
        chunks: chunks
            .into_iter()
            .map(|chunk| Ok(chunk.as_bytes().to_vec()))
            .collect(),
    }
}

#[tokio::test]
async fn anthropic_messages_stream_handles_split_chunks_and_tool_input() {
    let events = [
        "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":7,\"cache_read_input_tokens\":3}}}\n\n",
        "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"tool_use\",\"id\":\"tool_1\",\"name\":\"lookup\"}}\n\n",
        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"q\\\":\"}}\n\n",
        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"\\\"x\\\"}\"}}\n\n",
        "data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"done\"}}\n\n",
        "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"tool_use\"},\"usage\":{\"output_tokens\":5}}\n\n",
        "event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n",
    ];
    let split = events.concat();
    let midpoint = split.len() / 2;
    let transport = FakeTransport::new(vec![stream(vec![&split[..midpoint], &split[midpoint..]])]);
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
            Message::User("question".into()),
        ],
        max_output_tokens: Some(64),
        ..ChatRequest::default()
    };
    let mut events = client
        .stream_chat(&target, &custom_key(), &request)
        .await
        .unwrap();
    let mut collected = Vec::new();
    while let Some(event) = events.next().await {
        collected.push(event.unwrap());
    }
    assert!(collected.iter().any(|event| matches!(event, StreamEvent::ToolCallStart { id, name } if id == "tool_1" && name == "lookup")));
    assert!(collected.iter().any(|event| matches!(event, StreamEvent::ToolCallDelta { id, arguments } if id == "tool_1" && arguments.contains("q"))));
    assert!(collected.contains(&StreamEvent::TextDelta("done".into())));
    assert!(collected.contains(&StreamEvent::Usage(Usage {
        input_tokens: 7,
        output_tokens: 5,
        cached_input_tokens: 3
    })));
    assert!(collected.contains(&StreamEvent::Finish(FinishReason::ToolCalls)));
    assert_eq!(collected.last(), Some(&StreamEvent::Done));
    assert_anthropic_capture(&transport.captured());
}

fn assert_anthropic_capture(captured: &[Captured]) {
    assert!(captured[0].post);
    assert_eq!(captured[0].url, "https://api.demo.test/v1/messages");
    assert!(!captured[0].http_allowed);
    assert_eq!(captured[0].api_key.as_deref(), Some("sk-test-secret"));
    assert!(captured[0].bearer.is_none());
    assert!(
        captured[0]
            .headers
            .iter()
            .any(|(name, value)| name == "anthropic-version" && value == "2023-06-01")
    );
    let body: Value = serde_json::from_str(&captured[0].body).unwrap();
    assert_eq!(body["system"], "rules");
    assert_eq!(body["max_tokens"], 64);
    assert_eq!(body["stream"], true);
}

#[tokio::test]
async fn responses_stream_normalizes_text_tool_calls_and_usage() {
    let chunks = vec![
        "data: {\"type\":\"response.output_text.delta\",\"delta\":\"he\"}\n\n",
        "data: {\"type\":\"response.output_item.added\",\"item\":{\"id\":\"fc_1\",\"type\":\"function_call\",\"call_id\":\"call_1\",\"name\":\"lookup\"}}\n\n",
        "data: {\"type\":\"response.function_call_arguments.delta\",\"item_id\":\"fc_1\",\"delta\":\"{\\\"q\\\":\"}\n\n",
        "data: {\"type\":\"response.function_call_arguments.delta\",\"item_id\":\"fc_1\",\"delta\":\"1}\"}\n\n",
        "data: {\"type\":\"response.completed\",\"response\":{\"status\":\"completed\",\"usage\":{\"input_tokens\":9,\"output_tokens\":2}}}\n\n",
    ];
    let transport = FakeTransport::new(vec![stream(chunks)]);
    let client = AiClient::new(transport.clone());
    let target = resolved_target(
        ChatProtocol::Responses,
        ProviderAuthMode::Credential,
        "https://api.demo.test/v1/responses",
        false,
    );
    let request = ChatRequest {
        messages: vec![Message::System("rules".into()), Message::User("hi".into())],
        tools: vec![ToolDefinition {
            name: "lookup".into(),
            description: None,
            parameters: json!({"type": "object"}),
        }],
        ..ChatRequest::default()
    };
    let mut events = client
        .stream_chat(&target, &custom_key(), &request)
        .await
        .unwrap();
    let mut collected = Vec::new();
    while let Some(event) = events.next().await {
        collected.push(event.unwrap());
    }
    assert!(collected.contains(&StreamEvent::TextDelta("he".into())));
    assert!(collected.iter().any(
        |event| matches!(event, StreamEvent::ToolCallDelta { arguments, .. } if arguments == "1}")
    ));
    assert!(collected.contains(&StreamEvent::Finish(FinishReason::ToolCalls)));
    assert_eq!(collected.last(), Some(&StreamEvent::Done));
    let body: Value = serde_json::from_str(&transport.captured()[0].body).unwrap();
    assert_eq!(body["instructions"], "rules");
    assert_eq!(body["input"][0]["content"], "hi");
    assert_eq!(body["tools"][0]["name"], "lookup");
}

#[tokio::test]
async fn chat_stream_accepts_cr_only_and_split_crlf_line_endings() {
    let first = format!(
        "data: {}\r\r",
        json!({"choices": [{"delta": {"content": "A"}}]})
    );
    let second = format!(
        "data: {}\r\n\r\n",
        json!({"choices": [{"delta": {"content": "B"}, "finish_reason": "stop"}]})
    );
    let done = "data: [DONE]\r\r";
    let text = format!("{first}{second}{done}");
    let crlf = text.find("\r\n").unwrap();
    let transport = FakeTransport::new(vec![stream(vec![&text[..crlf + 1], &text[crlf + 1..]])]);
    let client = AiClient::new(transport);
    let target = resolved_target(
        ChatProtocol::ChatCompletions,
        ProviderAuthMode::Credential,
        "https://api.demo.test/v1/chat/completions",
        false,
    );
    let mut events = client
        .stream_chat(&target, &custom_key(), &ChatRequest::user("hi"))
        .await
        .unwrap();
    let mut collected = Vec::new();
    while let Some(event) = events.next().await {
        collected.push(event.unwrap());
    }
    assert_eq!(
        collected,
        vec![
            StreamEvent::TextDelta("A".into()),
            StreamEvent::TextDelta("B".into()),
            StreamEvent::Finish(FinishReason::Stop),
            StreamEvent::Done,
        ]
    );
}

#[tokio::test]
async fn truncated_stream_and_unknown_events_fail_closed() {
    let transport = FakeTransport::new(vec![stream(vec![
        "data: {\"choices\":[{\"delta\":{\"content\":\"partial\"}}]}\n\n",
    ])]);
    let client = AiClient::new(transport);
    let target = resolved_target(
        ChatProtocol::ChatCompletions,
        ProviderAuthMode::Credential,
        "https://api.demo.test/v1/chat/completions",
        false,
    );
    let mut events = client
        .stream_chat(&target, &custom_key(), &ChatRequest::user("hi"))
        .await
        .unwrap();
    let first = events.next().await.unwrap().unwrap();
    assert_eq!(first, StreamEvent::TextDelta("partial".into()));
    let error = events.next().await.unwrap().unwrap_err();
    assert!(matches!(error, AiClientError::Decode(_)));
}

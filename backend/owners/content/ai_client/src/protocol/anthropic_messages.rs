// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use serde_json::{Map, Value, json};

use super::{DEFAULT_MAX_OUTPUT_TOKENS, MAX_TOOL_ARGUMENT_BYTES, common};
use crate::{
    AiClientError, AssistantMessage, ChatRequest, ChatResponse, FinishReason, Message,
    ResolvedTarget, ToolCall, ToolChoice,
};

// no-trace: pure in-memory AI encoding, decoding, parsing or dispatch; no I/O or span context.
pub(crate) fn build_body(
    target: &ResolvedTarget,
    request: &ChatRequest,
    stream: bool,
) -> Result<String, AiClientError> {
    let mut system = Vec::new();
    let mut messages = Vec::new();
    for message in &request.messages {
        match message {
            Message::System(text) => system.push(text.as_str()),
            other => messages.push(message_json(other)?),
        }
    }
    let max_tokens = request
        .max_output_tokens
        .or(target.output_limit)
        .unwrap_or(DEFAULT_MAX_OUTPUT_TOKENS);
    let mut body = json!({
        "model": target.model_id,
        "max_tokens": max_tokens,
        "messages": messages,
        "stream": stream,
    });
    if !system.is_empty() {
        body["system"] = json!(system.join("\n\n"));
    }
    if let Some(temperature) = request.temperature {
        body["temperature"] = json!(temperature);
    }
    if let Some(top_p) = request.top_p {
        body["top_p"] = json!(top_p);
    }
    if let Some(top_k) = request.top_k {
        body["top_k"] = json!(top_k);
    }
    if !request.tools.is_empty() {
        body["tools"] = json!(request.tools.iter().map(tool_json).collect::<Vec<_>>());
    }
    if let Some(choice) = &request.tool_choice {
        body["tool_choice"] = tool_choice_json(choice);
    }
    serde_json::to_string(&body).map_err(|error| AiClientError::Decode(error.to_string()))
}

fn tool_json(tool: &crate::ToolDefinition) -> Value {
    let mut object = Map::new();
    object.insert("name".to_owned(), json!(tool.name));
    if let Some(description) = &tool.description {
        object.insert("description".to_owned(), json!(description));
    }
    object.insert("input_schema".to_owned(), tool.parameters.clone());
    Value::Object(object)
}

fn tool_choice_json(choice: &ToolChoice) -> Value {
    match choice {
        ToolChoice::Auto => json!({"type": "auto"}),
        ToolChoice::None => json!({"type": "none"}),
        ToolChoice::Required => json!({"type": "any"}),
        ToolChoice::Tool(name) => json!({"type": "tool", "name": name}),
    }
}

fn message_json(message: &Message) -> Result<Value, AiClientError> {
    match message {
        Message::System(_) => Err(AiClientError::InvalidRequest(
            "system messages are hoisted by the adapter".to_owned(),
        )),
        Message::User(text) => Ok(json!({"role": "user", "content": text})),
        Message::Assistant { text, tool_calls } => {
            let content = assistant_blocks(text.as_deref(), tool_calls)?;
            Ok(json!({"role": "assistant", "content": content}))
        }
        Message::Tool { call_id, content } => Ok(json!({
            "role": "user",
            "content": [{
                "type": "tool_result",
                "tool_use_id": call_id,
                "content": content,
            }]
        })),
    }
}

fn assistant_blocks(
    text: Option<&str>,
    tool_calls: &[ToolCall],
) -> Result<Vec<Value>, AiClientError> {
    let mut content = Vec::new();
    if let Some(text) = text.filter(|text| !text.is_empty()) {
        content.push(json!({"type": "text", "text": text}));
    }
    for call in tool_calls {
        content.push(tool_use_block(call)?);
    }
    if content.is_empty() {
        return Err(AiClientError::InvalidRequest(
            "assistant message has no content or tool calls".to_owned(),
        ));
    }
    Ok(content)
}

fn tool_use_block(call: &ToolCall) -> Result<Value, AiClientError> {
    let input: Value = serde_json::from_str(&call.arguments).map_err(|_| {
        AiClientError::InvalidRequest("Anthropic tool call arguments must be valid JSON".to_owned())
    })?;
    if !input.is_object() {
        return Err(AiClientError::InvalidRequest(
            "Anthropic tool call arguments must be a JSON object".to_owned(),
        ));
    }
    Ok(json!({
        "type": "tool_use",
        "id": call.id,
        "name": call.name,
        "input": input,
    }))
}

// no-trace: pure in-memory AI encoding, decoding, parsing or dispatch; no I/O or span context.
pub(crate) fn parse_response(body: &[u8]) -> Result<ChatResponse, AiClientError> {
    let value = common::parse_json(body)?;
    let content = value
        .get("content")
        .and_then(Value::as_array)
        .ok_or_else(|| AiClientError::Decode("Anthropic response has no content".to_owned()))?;
    let mut text = String::new();
    let mut tool_calls = Vec::new();
    for block in content {
        append_block(block, &mut text, &mut tool_calls)?;
    }
    let fallback = if tool_calls.is_empty() {
        FinishReason::Stop
    } else {
        FinishReason::ToolCalls
    };
    Ok(ChatResponse {
        message: AssistantMessage { text, tool_calls },
        finish_reason: common::finish_reason(value.get("stop_reason"), fallback),
        usage: common::parse_usage(value.get("usage")),
        model: value
            .get("model")
            .and_then(Value::as_str)
            .map(str::to_owned),
    })
}

fn append_block(
    block: &Value,
    text: &mut String,
    tool_calls: &mut Vec<ToolCall>,
) -> Result<(), AiClientError> {
    match block.get("type").and_then(Value::as_str) {
        Some("text") => {
            if let Some(value) = block.get("text").and_then(Value::as_str) {
                text.push_str(value);
            }
            Ok(())
        }
        Some("tool_use") => {
            tool_calls.push(parse_tool_use(block)?);
            Ok(())
        }
        _ => Ok(()),
    }
}

fn parse_tool_use(block: &Value) -> Result<ToolCall, AiClientError> {
    let id = block
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| AiClientError::Decode("tool use is missing an id".to_owned()))?;
    let name = block
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| AiClientError::Decode("tool use is missing a name".to_owned()))?;
    let input = block.get("input").cloned().unwrap_or_else(|| json!({}));
    let arguments =
        serde_json::to_string(&input).map_err(|error| AiClientError::Decode(error.to_string()))?;
    if arguments.len() > MAX_TOOL_ARGUMENT_BYTES {
        return Err(AiClientError::Decode(
            "tool call arguments exceed the size limit".to_owned(),
        ));
    }
    Ok(ToolCall {
        id: id.to_owned(),
        name: name.to_owned(),
        arguments,
    })
}

// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use serde_json::Value;

use crate::{AiClientError, FinishReason, Usage};

// no-trace: pure in-memory AI encoding, decoding, parsing or dispatch; no I/O or span context.
pub(crate) fn parse_json(body: &[u8]) -> Result<Value, AiClientError> {
    serde_json::from_slice(body).map_err(|error| AiClientError::Decode(error.to_string()))
}

// no-trace: pure in-memory AI encoding, decoding, parsing or dispatch; no I/O or span context.
pub(crate) fn extract_text(value: Option<&Value>) -> String {
    let Some(value) = value else {
        return String::new();
    };
    if let Some(text) = value.as_str() {
        return text.to_owned();
    }
    let Some(parts) = value.as_array() else {
        return String::new();
    };
    let mut text = String::new();
    for part in parts {
        let Some(kind) = part.get("type").and_then(Value::as_str) else {
            continue;
        };
        if !matches!(kind, "text" | "output_text" | "input_text") {
            continue;
        }
        if let Some(value) = part.get("text").and_then(Value::as_str) {
            text.push_str(value);
        }
    }
    text
}

// no-trace: pure in-memory AI encoding, decoding, parsing or dispatch; no I/O or span context.
pub(crate) fn parse_usage(value: Option<&Value>) -> Usage {
    let Some(value) = value.and_then(Value::as_object) else {
        return Usage::default();
    };
    let input = value
        .get("prompt_tokens")
        .or_else(|| value.get("input_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let output = value
        .get("completion_tokens")
        .or_else(|| value.get("output_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let cached = value
        .get("prompt_tokens_details")
        .and_then(|details| details.get("cached_tokens"))
        .or_else(|| {
            value
                .get("input_tokens_details")
                .and_then(|details| details.get("cached_tokens"))
        })
        .or_else(|| value.get("cache_read_input_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    Usage {
        input_tokens: input,
        output_tokens: output,
        cached_input_tokens: cached,
    }
}

// no-trace: pure in-memory AI encoding, decoding, parsing or dispatch; no I/O or span context.
pub(crate) fn finish_reason(value: Option<&Value>, fallback: FinishReason) -> FinishReason {
    match value {
        None | Some(Value::Null) => fallback,
        Some(Value::String(reason)) => match reason.as_str() {
            "stop" | "end_turn" | "stop_sequence" => FinishReason::Stop,
            "length" | "max_tokens" | "max_output_tokens" => FinishReason::Length,
            "tool_calls" | "function_call" | "tool_use" => FinishReason::ToolCalls,
            "content_filter" | "refusal" => FinishReason::ContentFilter,
            other => FinishReason::Other(other.to_owned()),
        },
        Some(other) => FinishReason::Other(other.to_string()),
    }
}

// no-trace: pure in-memory AI encoding, decoding, parsing or dispatch; no I/O or span context.
pub(crate) fn tool_arguments(value: Option<&Value>) -> Result<String, AiClientError> {
    let arguments = match value {
        Some(Value::String(value)) => value.clone(),
        Some(Value::Null) | None => String::new(),
        Some(value) => value.to_string(),
    };
    if arguments.len() > super::MAX_TOOL_ARGUMENT_BYTES {
        return Err(AiClientError::Decode(
            "tool call arguments exceed the size limit".to_owned(),
        ));
    }
    Ok(arguments)
}

// no-trace: pure in-memory AI encoding, decoding, parsing or dispatch; no I/O or span context.
pub(crate) fn parse_tool_calls(
    value: Option<&Value>,
) -> Result<Vec<crate::ToolCall>, AiClientError> {
    let Some(items) = value.and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    items.iter().map(parse_tool_call).collect()
}

fn parse_tool_call(item: &Value) -> Result<crate::ToolCall, AiClientError> {
    if item.get("type").and_then(Value::as_str) == Some("function_call") {
        return parse_function_call_item(item);
    }
    let id = item
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| AiClientError::Decode("tool call is missing an id".to_owned()))?;
    let function = item
        .get("function")
        .and_then(Value::as_object)
        .ok_or_else(|| AiClientError::Decode("tool call is missing a function".to_owned()))?;
    let name = function
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| AiClientError::Decode("tool call is missing a name".to_owned()))?;
    Ok(crate::ToolCall {
        id: id.to_owned(),
        name: name.to_owned(),
        arguments: tool_arguments(function.get("arguments"))?,
    })
}

// no-trace: pure in-memory provider item parsing; no I/O or span context.
pub(crate) fn parse_function_call_item(item: &Value) -> Result<crate::ToolCall, AiClientError> {
    let id = item
        .get("call_id")
        .or_else(|| item.get("id"))
        .and_then(Value::as_str)
        .ok_or_else(|| AiClientError::Decode("tool call is missing an id".to_owned()))?;
    let name = item
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| AiClientError::Decode("tool call is missing a name".to_owned()))?;
    Ok(crate::ToolCall {
        id: id.to_owned(),
        name: name.to_owned(),
        arguments: tool_arguments(item.get("arguments"))?,
    })
}

// no-trace: pure in-memory AI encoding, decoding, parsing or dispatch; no I/O or span context.
pub(crate) fn provider_error_message(value: &Value) -> Option<String> {
    let message = value
        .pointer("/error/message")
        .and_then(Value::as_str)
        .or_else(|| value.get("message").and_then(Value::as_str))
        .or_else(|| value.get("error").and_then(Value::as_str))
        .or_else(|| value.get("detail").and_then(Value::as_str));
    message.map(str::to_owned)
}

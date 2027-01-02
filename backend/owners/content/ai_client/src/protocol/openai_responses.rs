// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use super::{MAX_TOOL_ARGUMENT_BYTES, StreamParser, common};
use crate::sse::SseEvent;
use crate::{
    AiClientError, AssistantMessage, ChatRequest, ChatResponse, FinishReason, Message,
    ResolvedTarget, StreamEvent, ToolCall, ToolChoice,
};

// no-trace: pure in-memory AI encoding, decoding, parsing or dispatch; no I/O or span context.
pub(crate) fn build_body(
    target: &ResolvedTarget,
    request: &ChatRequest,
    stream: bool,
) -> Result<String, AiClientError> {
    let mut instructions = Vec::new();
    let mut input = Vec::new();
    for message in &request.messages {
        match message {
            Message::System(text) => instructions.push(text.as_str()),
            other => append_input_items(other, &mut input)?,
        }
    }
    let mut body = json!({
        "model": target.model_id,
        "input": input,
        "stream": stream,
    });
    if !instructions.is_empty() {
        body["instructions"] = json!(instructions.join("\n\n"));
    }
    if let Some(max_tokens) = request.max_output_tokens {
        body["max_output_tokens"] = json!(max_tokens);
    }
    if let Some(temperature) = request.temperature {
        body["temperature"] = json!(temperature);
    }
    if let Some(top_p) = request.top_p {
        body["top_p"] = json!(top_p);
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
    object.insert("type".to_owned(), json!("function"));
    object.insert("name".to_owned(), json!(tool.name));
    if let Some(description) = &tool.description {
        object.insert("description".to_owned(), json!(description));
    }
    object.insert("parameters".to_owned(), tool.parameters.clone());
    Value::Object(object)
}

fn tool_choice_json(choice: &ToolChoice) -> Value {
    match choice {
        ToolChoice::Auto => json!("auto"),
        ToolChoice::None => json!("none"),
        ToolChoice::Required => json!("required"),
        ToolChoice::Tool(name) => json!({"type": "function", "name": name}),
    }
}

fn append_input_items(message: &Message, items: &mut Vec<Value>) -> Result<(), AiClientError> {
    match message {
        Message::System(_) => Err(AiClientError::InvalidRequest(
            "system messages are hoisted by the adapter".to_owned(),
        )),
        Message::User(text) => {
            items.push(json!({"role": "user", "content": text}));
            Ok(())
        }
        Message::Assistant { text, tool_calls } => {
            if text.is_none() && tool_calls.is_empty() {
                return Err(AiClientError::InvalidRequest(
                    "assistant message has no content or tool calls".to_owned(),
                ));
            }
            if let Some(text) = text {
                items.push(json!({"role": "assistant", "content": text}));
            }
            items.extend(tool_calls.iter().map(function_call_input));
            Ok(())
        }
        Message::Tool { call_id, content } => {
            items.push(json!({
                "type": "function_call_output",
                "call_id": call_id,
                "output": content,
            }));
            Ok(())
        }
    }
}

fn function_call_input(call: &ToolCall) -> Value {
    json!({
        "type": "function_call",
        "call_id": call.id,
        "name": call.name,
        "arguments": call.arguments,
    })
}

// no-trace: pure in-memory AI encoding, decoding, parsing or dispatch; no I/O or span context.
pub(crate) fn parse_response(body: &[u8]) -> Result<ChatResponse, AiClientError> {
    let value = common::parse_json(body)?;
    if value.get("status").and_then(Value::as_str) == Some("failed") {
        return Err(AiClientError::Decode(format_diagnostic(
            &value,
            "response failed",
        )));
    }
    let output = value
        .get("output")
        .and_then(Value::as_array)
        .ok_or_else(|| AiClientError::Decode("response has no output".to_owned()))?;
    let mut text = String::new();
    let mut tool_calls = Vec::new();
    for item in output {
        append_output_item(item, &mut text, &mut tool_calls)?;
    }
    let finish_reason = response_finish_reason(&value, !tool_calls.is_empty());
    Ok(ChatResponse {
        message: AssistantMessage { text, tool_calls },
        finish_reason,
        usage: common::parse_usage(value.get("usage")),
        model: value
            .get("model")
            .and_then(Value::as_str)
            .map(str::to_owned),
    })
}

fn append_output_item(
    item: &Value,
    text: &mut String,
    tool_calls: &mut Vec<ToolCall>,
) -> Result<(), AiClientError> {
    match item.get("type").and_then(Value::as_str) {
        Some("message") => text.push_str(&common::extract_text(item.get("content"))),
        Some("function_call") => {
            tool_calls.push(common::parse_function_call_item(item)?);
        }
        _ => {}
    }
    Ok(())
}

fn format_diagnostic(value: &Value, fallback: &str) -> String {
    common::provider_error_message(value).unwrap_or_else(|| fallback.to_owned())
}

fn response_finish_reason(value: &Value, has_tool_calls: bool) -> FinishReason {
    if value.get("status").and_then(Value::as_str) == Some("incomplete") {
        let reason = value
            .pointer("/incomplete_details/reason")
            .and_then(Value::as_str);
        return match reason {
            Some("max_output_tokens") => FinishReason::Length,
            Some("content_filter") => FinishReason::ContentFilter,
            Some(other) => FinishReason::Other(other.to_owned()),
            None => FinishReason::Other("incomplete".to_owned()),
        };
    }
    if has_tool_calls {
        FinishReason::ToolCalls
    } else {
        FinishReason::Stop
    }
}

struct ToolState {
    call_id: String,
    total_argument_bytes: usize,
}

impl ToolState {
    fn apply_argument(&mut self, delta: &str) -> Result<(), AiClientError> {
        self.total_argument_bytes = self
            .total_argument_bytes
            .checked_add(delta.len())
            .ok_or_else(|| AiClientError::Decode("tool argument size overflow".to_owned()))?;
        if self.total_argument_bytes > MAX_TOOL_ARGUMENT_BYTES {
            return Err(AiClientError::Decode(
                "tool call arguments exceed the size limit".to_owned(),
            ));
        }
        Ok(())
    }
}

pub(crate) struct ResponsesStreamParser {
    tools: BTreeMap<String, ToolState>,
    finish_seen: bool,
    done: bool,
}

impl ResponsesStreamParser {
    // no-trace: pure in-memory AI encoding, decoding, parsing or dispatch; no I/O or span context.
    pub(crate) fn new() -> Self {
        Self {
            tools: BTreeMap::new(),
            finish_seen: false,
            done: false,
        }
    }

    fn handle_event(&mut self, event: SseEvent) -> Result<Vec<StreamEvent>, AiClientError> {
        let value = common::parse_json(event.data.as_bytes())?;
        let kind = value
            .get("type")
            .and_then(Value::as_str)
            .or(event.event.as_deref())
            .unwrap_or_default();
        let mut events = Vec::new();
        match kind {
            "response.output_item.added" => self.handle_output_item(&value, &mut events)?,
            "response.output_text.delta" => self.handle_text_delta(&value, &mut events),
            "response.function_call_arguments.delta" => {
                self.handle_arguments_delta(&value, &mut events)?
            }
            "response.completed" | "response.incomplete" => {
                self.handle_completed(&value, &mut events);
            }
            "response.failed" | "error" => return Err(failed_error(&value)),
            _ => {}
        }
        Ok(events)
    }

    fn handle_output_item(
        &mut self,
        value: &Value,
        events: &mut Vec<StreamEvent>,
    ) -> Result<(), AiClientError> {
        let Some(item) = value.get("item").and_then(Value::as_object) else {
            return Ok(());
        };
        if item.get("type").and_then(Value::as_str) != Some("function_call") {
            return Ok(());
        }
        let item_id = item
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| AiClientError::Decode("function call is missing an id".to_owned()))?;
        let call_id = item
            .get("call_id")
            .or_else(|| item.get("id"))
            .and_then(Value::as_str)
            .ok_or_else(|| {
                AiClientError::Decode("function call is missing a call id".to_owned())
            })?;
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| AiClientError::Decode("function call is missing a name".to_owned()))?;
        self.tools.insert(
            item_id.to_owned(),
            ToolState {
                call_id: call_id.to_owned(),
                total_argument_bytes: 0,
            },
        );
        events.push(StreamEvent::ToolCallStart {
            id: call_id.to_owned(),
            name: name.to_owned(),
        });
        Ok(())
    }

    fn handle_text_delta(&self, value: &Value, events: &mut Vec<StreamEvent>) {
        if let Some(delta) = value
            .get("delta")
            .and_then(Value::as_str)
            .filter(|delta| !delta.is_empty())
        {
            events.push(StreamEvent::TextDelta(delta.to_owned()));
        }
    }

    fn handle_arguments_delta(
        &mut self,
        value: &Value,
        events: &mut Vec<StreamEvent>,
    ) -> Result<(), AiClientError> {
        let item_id = value
            .get("item_id")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                AiClientError::Decode("function argument delta has no item id".to_owned())
            })?;
        let delta = value
            .get("delta")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if delta.is_empty() {
            return Ok(());
        }
        let tool = self.tools.get_mut(item_id).ok_or_else(|| {
            AiClientError::Decode("function argument delta has no tool".to_owned())
        })?;
        tool.apply_argument(delta)?;
        events.push(StreamEvent::ToolCallDelta {
            id: tool.call_id.clone(),
            arguments: delta.to_owned(),
        });
        Ok(())
    }

    fn handle_completed(&mut self, value: &Value, events: &mut Vec<StreamEvent>) {
        let response = value.get("response").unwrap_or(value);
        if let Some(usage) = response.get("usage") {
            events.push(StreamEvent::Usage(common::parse_usage(Some(usage))));
        }
        if !self.finish_seen {
            self.finish_seen = true;
            events.push(StreamEvent::Finish(response_finish_reason(
                response,
                !self.tools.is_empty(),
            )));
        }
        self.done = true;
        events.push(StreamEvent::Done);
    }
}

fn failed_error(value: &Value) -> AiClientError {
    let message = common::provider_error_message(value)
        .or_else(|| {
            value
                .pointer("/response/error/message")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "provider stream error".to_owned());
    AiClientError::Decode(message)
}

impl StreamParser for ResponsesStreamParser {
    fn event(&mut self, event: SseEvent) -> Result<Vec<StreamEvent>, AiClientError> {
        self.handle_event(event)
    }

    fn finish(&mut self) -> Result<Vec<StreamEvent>, AiClientError> {
        if self.done {
            return Ok(Vec::new());
        }
        if !self.finish_seen {
            return Err(AiClientError::Decode(
                "responses stream ended before completion".to_owned(),
            ));
        }
        self.done = true;
        Ok(vec![StreamEvent::Done])
    }
}

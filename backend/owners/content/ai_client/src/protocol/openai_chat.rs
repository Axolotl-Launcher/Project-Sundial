// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use super::{MAX_TOOL_ARGUMENT_BYTES, StreamParser, common};
use crate::sse::SseEvent;
use crate::{
    AiClientError, AssistantMessage, ChatRequest, ChatResponse, FinishReason, Message,
    ResolvedTarget, StreamEvent, ToolChoice,
};

// no-trace: pure in-memory AI encoding, decoding, parsing or dispatch; no I/O or span context.
pub(crate) fn build_body(
    target: &ResolvedTarget,
    request: &ChatRequest,
    stream: bool,
) -> Result<String, AiClientError> {
    let messages = request
        .messages
        .iter()
        .map(message_json)
        .collect::<Result<Vec<_>, _>>()?;
    let mut body = json!({
        "model": target.model_id,
        "messages": messages,
        "stream": stream,
    });
    if let Some(max_tokens) = request.max_output_tokens {
        body["max_tokens"] = json!(max_tokens);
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
    let mut function = Map::new();
    function.insert("name".to_owned(), json!(tool.name));
    if let Some(description) = &tool.description {
        function.insert("description".to_owned(), json!(description));
    }
    function.insert("parameters".to_owned(), tool.parameters.clone());
    json!({"type": "function", "function": function})
}

fn tool_choice_json(choice: &ToolChoice) -> Value {
    match choice {
        ToolChoice::Auto => json!("auto"),
        ToolChoice::None => json!("none"),
        ToolChoice::Required => json!("required"),
        ToolChoice::Tool(name) => json!({"type": "function", "function": {"name": name}}),
    }
}

fn message_json(message: &Message) -> Result<Value, AiClientError> {
    match message {
        Message::System(text) => Ok(json!({"role": "system", "content": text})),
        Message::User(text) => Ok(json!({"role": "user", "content": text})),
        Message::Assistant { text, tool_calls } => {
            if text.is_none() && tool_calls.is_empty() {
                return Err(AiClientError::InvalidRequest(
                    "assistant message has no content or tool calls".to_owned(),
                ));
            }
            let mut object = Map::new();
            object.insert("role".to_owned(), json!("assistant"));
            object.insert("content".to_owned(), json!(text));
            if !tool_calls.is_empty() {
                let calls = tool_calls
                    .iter()
                    .map(assistant_tool_call)
                    .collect::<Vec<_>>();
                object.insert("tool_calls".to_owned(), json!(calls));
            }
            Ok(Value::Object(object))
        }
        Message::Tool { call_id, content } => {
            Ok(json!({"role": "tool", "tool_call_id": call_id, "content": content}))
        }
    }
}

fn assistant_tool_call(call: &crate::ToolCall) -> Value {
    json!({
        "id": call.id,
        "type": "function",
        "function": {
            "name": call.name,
            "arguments": call.arguments,
        }
    })
}

// no-trace: pure in-memory AI encoding, decoding, parsing or dispatch; no I/O or span context.
pub(crate) fn parse_response(body: &[u8]) -> Result<ChatResponse, AiClientError> {
    let value = common::parse_json(body)?;
    let choice = value
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
        .ok_or_else(|| AiClientError::Decode("chat response has no choices".to_owned()))?;
    let message = choice
        .get("message")
        .and_then(Value::as_object)
        .ok_or_else(|| AiClientError::Decode("chat response has no message".to_owned()))?;
    let text = common::extract_text(message.get("content"));
    let tool_calls = common::parse_tool_calls(message.get("tool_calls"))?;
    let fallback = if tool_calls.is_empty() {
        FinishReason::Stop
    } else {
        FinishReason::ToolCalls
    };
    Ok(ChatResponse {
        message: AssistantMessage { text, tool_calls },
        finish_reason: common::finish_reason(choice.get("finish_reason"), fallback),
        usage: common::parse_usage(value.get("usage")),
        model: value
            .get("model")
            .and_then(Value::as_str)
            .map(str::to_owned),
    })
}

pub(crate) struct ChatStreamParser {
    tools: BTreeMap<u64, PendingTool>,
    finish_seen: bool,
    done: bool,
}

#[derive(Default)]
struct PendingTool {
    id: Option<String>,
    name: String,
    started: bool,
    pending_arguments: String,
    total_argument_bytes: usize,
}

impl PendingTool {
    fn set_id(&mut self, entry: &Value) {
        if let Some(id) = entry
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
        {
            self.id = Some(id.to_owned());
        }
    }

    fn apply_function(
        &mut self,
        entry: &Value,
        events: &mut Vec<StreamEvent>,
    ) -> Result<(), AiClientError> {
        let Some(function) = entry.get("function").and_then(Value::as_object) else {
            return Ok(());
        };
        if let Some(name) = function
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
        {
            self.name.push_str(name);
        }
        if let Some(arguments) = function
            .get("arguments")
            .and_then(Value::as_str)
            .filter(|arguments| !arguments.is_empty())
        {
            self.apply_arguments(arguments, events)?;
        }
        Ok(())
    }

    fn apply_arguments(
        &mut self,
        arguments: &str,
        events: &mut Vec<StreamEvent>,
    ) -> Result<(), AiClientError> {
        self.total_argument_bytes = self
            .total_argument_bytes
            .checked_add(arguments.len())
            .ok_or_else(|| AiClientError::Decode("tool argument size overflow".to_owned()))?;
        if self.total_argument_bytes > MAX_TOOL_ARGUMENT_BYTES {
            return Err(AiClientError::Decode(
                "tool call arguments exceed the size limit".to_owned(),
            ));
        }
        if !self.started {
            self.pending_arguments.push_str(arguments);
            return Ok(());
        }
        let id = self
            .id
            .clone()
            .ok_or_else(|| AiClientError::Decode("tool call is missing an id".to_owned()))?;
        events.push(StreamEvent::ToolCallDelta {
            id,
            arguments: arguments.to_owned(),
        });
        Ok(())
    }

    fn emit_start(&mut self, events: &mut Vec<StreamEvent>) -> Result<(), AiClientError> {
        if self.started {
            return Ok(());
        }
        let id = self
            .id
            .clone()
            .ok_or_else(|| AiClientError::Decode("tool call is missing an id".to_owned()))?;
        if self.name.is_empty() {
            return Err(AiClientError::Decode(
                "tool call is missing a name".to_owned(),
            ));
        }
        self.started = true;
        let pending = std::mem::take(&mut self.pending_arguments);
        events.push(StreamEvent::ToolCallStart {
            id: id.clone(),
            name: self.name.clone(),
        });
        if !pending.is_empty() {
            events.push(StreamEvent::ToolCallDelta {
                id,
                arguments: pending,
            });
        }
        Ok(())
    }

    fn ready(&self) -> bool {
        !self.started && self.id.is_some() && !self.name.is_empty()
    }

    fn finalize(&mut self, events: &mut Vec<StreamEvent>) -> Result<(), AiClientError> {
        if !self.started && self.id.is_some() && !self.name.is_empty() {
            self.emit_start(events)?;
        }
        Ok(())
    }
}

impl ChatStreamParser {
    // no-trace: pure in-memory AI encoding, decoding, parsing or dispatch; no I/O or span context.
    pub(crate) fn new() -> Self {
        Self {
            tools: BTreeMap::new(),
            finish_seen: false,
            done: false,
        }
    }

    fn handle_event(&mut self, event: SseEvent) -> Result<Vec<StreamEvent>, AiClientError> {
        let data = event.data.trim();
        if data == "[DONE]" {
            return self.done_event();
        }
        let value = common::parse_json(data.as_bytes())?;
        if value.get("error").is_some()
            && let Some(message) = common::provider_error_message(&value)
        {
            return Err(AiClientError::Decode(message));
        }
        let mut events = Vec::new();
        if let Some(usage) = value.get("usage").filter(|usage| usage.is_object()) {
            events.push(StreamEvent::Usage(common::parse_usage(Some(usage))));
        }
        if let Some(choices) = value.get("choices").and_then(Value::as_array) {
            self.apply_choices(choices, &mut events)?;
        }
        Ok(events)
    }

    fn apply_choices(
        &mut self,
        choices: &[Value],
        events: &mut Vec<StreamEvent>,
    ) -> Result<(), AiClientError> {
        for choice in choices {
            self.apply_choice(choice, events)?;
        }
        Ok(())
    }

    fn done_event(&mut self) -> Result<Vec<StreamEvent>, AiClientError> {
        let mut events = self.finalize_tools()?;
        self.done = true;
        events.push(StreamEvent::Done);
        Ok(events)
    }

    fn apply_choice(
        &mut self,
        choice: &Value,
        events: &mut Vec<StreamEvent>,
    ) -> Result<(), AiClientError> {
        if let Some(delta) = choice.get("delta").and_then(Value::as_object) {
            self.apply_delta(delta, events)?;
        }
        if !self.finish_seen
            && let Some(reason) = choice.get("finish_reason").filter(|value| !value.is_null())
        {
            self.finish_seen = true;
            events.push(StreamEvent::Finish(common::finish_reason(
                Some(reason),
                FinishReason::Stop,
            )));
        }
        Ok(())
    }

    fn apply_delta(
        &mut self,
        delta: &Map<String, Value>,
        events: &mut Vec<StreamEvent>,
    ) -> Result<(), AiClientError> {
        if let Some(text) = delta
            .get("content")
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
        {
            events.push(StreamEvent::TextDelta(text.to_owned()));
        }
        let Some(tool_calls) = delta.get("tool_calls").and_then(Value::as_array) else {
            return Ok(());
        };
        for (position, entry) in tool_calls.iter().enumerate() {
            self.apply_tool_delta(position as u64, entry, events)?;
        }
        Ok(())
    }

    fn apply_tool_delta(
        &mut self,
        position: u64,
        entry: &Value,
        events: &mut Vec<StreamEvent>,
    ) -> Result<(), AiClientError> {
        let index = entry
            .get("index")
            .and_then(Value::as_u64)
            .unwrap_or(position);
        let state = self.tools.entry(index).or_default();
        state.set_id(entry);
        state.apply_function(entry, events)?;
        if state.ready() {
            state.emit_start(events)?;
        }
        Ok(())
    }

    fn finalize_tools(&mut self) -> Result<Vec<StreamEvent>, AiClientError> {
        let mut events = Vec::new();
        for state in self.tools.values_mut() {
            state.finalize(&mut events)?;
        }
        Ok(events)
    }
}

impl StreamParser for ChatStreamParser {
    fn event(&mut self, event: SseEvent) -> Result<Vec<StreamEvent>, AiClientError> {
        self.handle_event(event)
    }

    fn finish(&mut self) -> Result<Vec<StreamEvent>, AiClientError> {
        let mut events = self.finalize_tools()?;
        if self.done {
            return Ok(events);
        }
        if !self.finish_seen {
            return Err(AiClientError::Decode(
                "chat stream ended before completion".to_owned(),
            ));
        }
        self.done = true;
        events.push(StreamEvent::Done);
        Ok(events)
    }
}

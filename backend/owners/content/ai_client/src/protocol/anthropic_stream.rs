// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use super::{MAX_TOOL_ARGUMENT_BYTES, StreamParser, common};
use crate::sse::SseEvent;
use crate::{AiClientError, FinishReason, StreamEvent, Usage};

struct ToolState {
    id: String,
    total_argument_bytes: usize,
}

fn append_text_delta(delta: &Map<String, Value>, events: &mut Vec<StreamEvent>) {
    let Some(text) = delta
        .get("text")
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
    else {
        return;
    };
    events.push(StreamEvent::TextDelta(text.to_owned()));
}

pub(crate) struct AnthropicStreamParser {
    tools: BTreeMap<u64, ToolState>,
    usage: Usage,
    usage_emitted: bool,
    finish_emitted: bool,
    done: bool,
}

impl AnthropicStreamParser {
    // no-trace: pure in-memory AI encoding, decoding, parsing or dispatch; no I/O or span context.
    pub(crate) fn new() -> Self {
        Self {
            tools: BTreeMap::new(),
            usage: Usage::default(),
            usage_emitted: false,
            finish_emitted: false,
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
            "message_start" => self.handle_message_start(&value),
            "content_block_start" => self.handle_block_start(&value, &mut events)?,
            "content_block_delta" => self.handle_block_delta(&value, &mut events)?,
            "message_delta" => self.handle_message_delta(&value, &mut events),
            "message_stop" => self.handle_message_stop(&mut events),
            "error" => {
                let message = common::provider_error_message(&value)
                    .unwrap_or_else(|| "provider stream error".to_owned());
                return Err(AiClientError::Decode(message));
            }
            _ => {}
        }
        Ok(events)
    }

    fn handle_message_start(&mut self, value: &Value) {
        if let Some(usage) = value.pointer("/message/usage") {
            self.merge_usage(usage);
        }
    }

    fn handle_block_start(
        &mut self,
        value: &Value,
        events: &mut Vec<StreamEvent>,
    ) -> Result<(), AiClientError> {
        let Some(block) = value.get("content_block").and_then(Value::as_object) else {
            return Ok(());
        };
        if block.get("type").and_then(Value::as_str) != Some("tool_use") {
            return Ok(());
        }
        let index = value.get("index").and_then(Value::as_u64).unwrap_or(0);
        let id = block
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| AiClientError::Decode("tool use is missing an id".to_owned()))?;
        let name = block
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| AiClientError::Decode("tool use is missing a name".to_owned()))?;
        self.tools.insert(
            index,
            ToolState {
                id: id.to_owned(),
                total_argument_bytes: 0,
            },
        );
        events.push(StreamEvent::ToolCallStart {
            id: id.to_owned(),
            name: name.to_owned(),
        });
        Ok(())
    }

    fn handle_block_delta(
        &mut self,
        value: &Value,
        events: &mut Vec<StreamEvent>,
    ) -> Result<(), AiClientError> {
        let Some(delta) = value.get("delta").and_then(Value::as_object) else {
            return Ok(());
        };
        let index = value.get("index").and_then(Value::as_u64).unwrap_or(0);
        match delta.get("type").and_then(Value::as_str) {
            Some("text_delta") => append_text_delta(delta, events),
            Some("input_json_delta") => self.handle_input_delta(index, delta, events)?,
            _ => {}
        }
        Ok(())
    }

    fn handle_input_delta(
        &mut self,
        index: u64,
        delta: &Map<String, Value>,
        events: &mut Vec<StreamEvent>,
    ) -> Result<(), AiClientError> {
        let partial = delta
            .get("partial_json")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if partial.is_empty() {
            return Ok(());
        }
        let tool = self.tools.get_mut(&index).ok_or_else(|| {
            AiClientError::Decode("tool input arrived before its start block".to_owned())
        })?;
        tool.total_argument_bytes = tool
            .total_argument_bytes
            .checked_add(partial.len())
            .ok_or_else(|| AiClientError::Decode("tool argument size overflow".to_owned()))?;
        if tool.total_argument_bytes > MAX_TOOL_ARGUMENT_BYTES {
            return Err(AiClientError::Decode(
                "tool call arguments exceed the size limit".to_owned(),
            ));
        }
        events.push(StreamEvent::ToolCallDelta {
            id: tool.id.clone(),
            arguments: partial.to_owned(),
        });
        Ok(())
    }

    fn handle_message_delta(&mut self, value: &Value, events: &mut Vec<StreamEvent>) {
        if let Some(usage) = value.get("usage") {
            self.merge_usage(usage);
        }
        if !self.usage_emitted {
            self.usage_emitted = true;
            events.push(StreamEvent::Usage(self.usage.clone()));
        }
        if self.finish_emitted {
            return;
        }
        let Some(reason) = value
            .pointer("/delta/stop_reason")
            .filter(|value| !value.is_null())
        else {
            return;
        };
        self.finish_emitted = true;
        events.push(StreamEvent::Finish(common::finish_reason(
            Some(reason),
            FinishReason::Stop,
        )));
    }

    fn handle_message_stop(&mut self, events: &mut Vec<StreamEvent>) {
        if !self.finish_emitted {
            self.finish_emitted = true;
            events.push(StreamEvent::Finish(FinishReason::Stop));
        }
        self.done = true;
        events.push(StreamEvent::Done);
    }

    fn merge_usage(&mut self, value: &Value) {
        let parsed = common::parse_usage(Some(value));
        if parsed.input_tokens > 0 {
            self.usage.input_tokens = parsed.input_tokens;
        }
        if parsed.output_tokens > 0 {
            self.usage.output_tokens = parsed.output_tokens;
        }
        if parsed.cached_input_tokens > 0 {
            self.usage.cached_input_tokens = parsed.cached_input_tokens;
        }
    }
}

impl StreamParser for AnthropicStreamParser {
    fn event(&mut self, event: SseEvent) -> Result<Vec<StreamEvent>, AiClientError> {
        self.handle_event(event)
    }

    fn finish(&mut self) -> Result<Vec<StreamEvent>, AiClientError> {
        if self.done {
            return Ok(Vec::new());
        }
        if !self.finish_emitted {
            return Err(AiClientError::Decode(
                "Anthropic stream ended before completion".to_owned(),
            ));
        }
        self.done = true;
        Ok(vec![StreamEvent::Done])
    }
}

// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

#[path = "protocol/anthropic_messages.rs"]
mod anthropic_messages;
#[path = "protocol/anthropic_stream.rs"]
mod anthropic_stream;
#[path = "protocol/common.rs"]
mod common;
#[path = "protocol/openai_chat.rs"]
mod openai_chat;
#[path = "protocol/openai_responses.rs"]
mod openai_responses;

use crate::{AiClientError, ChatProtocol, ChatRequest, ChatResponse, ResolvedTarget, StreamEvent};

use self::anthropic_stream::AnthropicStreamParser;
use self::openai_chat::ChatStreamParser;
use self::openai_responses::ResponsesStreamParser;
use crate::sse::SseEvent;

pub(crate) use self::common::provider_error_message;

pub const DEFAULT_MAX_OUTPUT_TOKENS: u64 = 4096;

pub(crate) const MAX_TOOL_ARGUMENT_BYTES: usize = 1024 * 1024;

pub(crate) const ANTHROPIC_VERSION: &str = "2023-06-01";

pub(crate) trait StreamParser: Send {
    fn event(&mut self, event: SseEvent) -> Result<Vec<StreamEvent>, AiClientError>;
    fn finish(&mut self) -> Result<Vec<StreamEvent>, AiClientError>;
}

// no-trace: pure in-memory AI encoding, decoding, parsing or dispatch; no I/O or span context.
pub(crate) fn build_body(
    protocol: ChatProtocol,
    target: &ResolvedTarget,
    request: &ChatRequest,
    stream: bool,
) -> Result<String, AiClientError> {
    match protocol {
        ChatProtocol::ChatCompletions => openai_chat::build_body(target, request, stream),
        ChatProtocol::Responses => openai_responses::build_body(target, request, stream),
        ChatProtocol::Messages => anthropic_messages::build_body(target, request, stream),
    }
}

// no-trace: pure in-memory AI encoding, decoding, parsing or dispatch; no I/O or span context.
pub(crate) fn parse_response(
    protocol: ChatProtocol,
    body: &[u8],
) -> Result<ChatResponse, AiClientError> {
    match protocol {
        ChatProtocol::ChatCompletions => openai_chat::parse_response(body),
        ChatProtocol::Responses => openai_responses::parse_response(body),
        ChatProtocol::Messages => anthropic_messages::parse_response(body),
    }
}

// no-trace: pure in-memory AI encoding, decoding, parsing or dispatch; no I/O or span context.
pub(crate) fn stream_parser(protocol: ChatProtocol) -> Box<dyn StreamParser + Send> {
    match protocol {
        ChatProtocol::ChatCompletions => Box::new(ChatStreamParser::new()),
        ChatProtocol::Responses => Box::new(ResponsesStreamParser::new()),
        ChatProtocol::Messages => Box::new(AnthropicStreamParser::new()),
    }
}

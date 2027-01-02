// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

#![forbid(unsafe_code)]

mod error;
mod protocol;
mod resolve;
mod sse;
mod stream;
mod transport;
mod types;
mod validate;

pub use error::AiClientError;
pub use protocol::DEFAULT_MAX_OUTPUT_TOKENS;
pub use resolve::{ModelCatalog, ResolvedTarget, resolve_target};
pub use stream::ChatStream;
pub use transport::AiClient;
pub use types::{
    AssistantMessage, ChatProtocol, ChatRequest, ChatResponse, FinishReason, Message, StreamEvent,
    ToolCall, ToolChoice, ToolDefinition, Usage,
};

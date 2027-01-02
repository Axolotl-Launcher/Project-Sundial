// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::{AiClientError, ChatProtocol, ChatRequest, ResolvedTarget, ToolChoice};

// no-trace: pure request validation; no I/O or span context.
pub(crate) fn validate_request(
    target: &ResolvedTarget,
    request: &ChatRequest,
) -> Result<(), AiClientError> {
    validate_messages(&request.messages)?;
    validate_sampling(target, request)?;
    validate_tools(target, request)
}

fn validate_messages(messages: &[crate::Message]) -> Result<(), AiClientError> {
    if messages.is_empty() {
        return Err(AiClientError::InvalidRequest(
            "messages must not be empty".to_owned(),
        ));
    }
    if messages
        .iter()
        .all(|message| matches!(message, crate::Message::System(_)))
    {
        return Err(AiClientError::InvalidRequest(
            "messages must include a non-system message".to_owned(),
        ));
    }
    for message in messages {
        validate_message(message)?;
    }
    Ok(())
}

fn validate_message(message: &crate::Message) -> Result<(), AiClientError> {
    match message {
        crate::Message::User(text) if text.is_empty() => Err(AiClientError::InvalidRequest(
            "user message must not be empty".to_owned(),
        )),
        crate::Message::Assistant { text, tool_calls } => {
            validate_assistant(text.as_deref(), tool_calls)
        }
        crate::Message::Tool { call_id, .. } if call_id.is_empty() => Err(
            AiClientError::InvalidRequest("tool messages require a call id".to_owned()),
        ),
        _ => Ok(()),
    }
}

fn validate_assistant(
    text: Option<&str>,
    tool_calls: &[crate::ToolCall],
) -> Result<(), AiClientError> {
    if text.is_none_or(str::is_empty) && tool_calls.is_empty() {
        return Err(AiClientError::InvalidRequest(
            "assistant message has no content or tool calls".to_owned(),
        ));
    }
    for call in tool_calls {
        if call.id.is_empty() || call.name.is_empty() {
            return Err(AiClientError::InvalidRequest(
                "tool calls require an id and a name".to_owned(),
            ));
        }
    }
    Ok(())
}

fn validate_sampling(target: &ResolvedTarget, request: &ChatRequest) -> Result<(), AiClientError> {
    if let Some(temperature) = request.temperature {
        if !target.supports_temperature {
            return Err(unsupported_capability(target, "temperature"));
        }
        if !temperature.is_finite() || temperature < 0.0 {
            return Err(AiClientError::InvalidRequest(
                "temperature must be a finite non-negative number".to_owned(),
            ));
        }
    }
    if let Some(top_p) = request.top_p {
        if !target.supports_top_p {
            return Err(unsupported_capability(target, "top_p"));
        }
        if !top_p.is_finite() || !(0.0..=1.0).contains(&top_p) {
            return Err(AiClientError::InvalidRequest(
                "top_p must be between 0 and 1".to_owned(),
            ));
        }
    }
    if let Some(top_k) = request.top_k {
        if !target.supports_top_k {
            return Err(unsupported_capability(target, "top_k"));
        }
        if top_k == 0 {
            return Err(AiClientError::InvalidRequest(
                "top_k must be greater than zero".to_owned(),
            ));
        }
        if target.protocol != ChatProtocol::Messages {
            return Err(AiClientError::InvalidRequest(
                "top_k is only supported by the messages protocol".to_owned(),
            ));
        }
    }
    if let Some(max_output_tokens) = request.max_output_tokens {
        if max_output_tokens == 0 {
            return Err(AiClientError::InvalidRequest(
                "max_output_tokens must be greater than zero".to_owned(),
            ));
        }
        if let Some(limit) = target.output_limit
            && max_output_tokens > limit
        {
            return Err(AiClientError::InvalidRequest(format!(
                "max_output_tokens exceeds the model output limit of {limit}"
            )));
        }
    }
    Ok(())
}

fn validate_tools(target: &ResolvedTarget, request: &ChatRequest) -> Result<(), AiClientError> {
    let uses_tools = !request.tools.is_empty() || request.tool_choice.is_some();
    if uses_tools && !target.supports_tools {
        return Err(unsupported_capability(target, "tools"));
    }
    if request.tool_choice.is_some() && request.tools.is_empty() {
        return Err(AiClientError::InvalidRequest(
            "tool_choice requires at least one tool".to_owned(),
        ));
    }
    for tool in &request.tools {
        if tool.name.trim().is_empty() {
            return Err(AiClientError::InvalidRequest(
                "tool names must not be empty".to_owned(),
            ));
        }
        if !tool.parameters.is_object() {
            return Err(AiClientError::InvalidRequest(
                "tool parameters must be a JSON object".to_owned(),
            ));
        }
    }
    if let Some(ToolChoice::Tool(name)) = &request.tool_choice
        && name.trim().is_empty()
    {
        return Err(AiClientError::InvalidRequest(
            "tool choice requires a tool name".to_owned(),
        ));
    }
    Ok(())
}

fn unsupported_capability(target: &ResolvedTarget, feature: &'static str) -> AiClientError {
    AiClientError::UnsupportedCapability {
        provider: target.provider_id.clone(),
        model: target.model_id.clone(),
        feature,
    }
}

// no-trace: pure request size validation; no I/O or span context.
pub(crate) fn check_request_size(
    target: &ResolvedTarget,
    body: &str,
    max_request_bytes: usize,
) -> Result<(), AiClientError> {
    let limit = target
        .request_limit
        .map(|limit| usize::try_from(limit).unwrap_or(usize::MAX))
        .map_or(max_request_bytes, |limit| limit.min(max_request_bytes));
    if body.len() > limit {
        return Err(AiClientError::InvalidRequest(format!(
            "request body exceeds {limit} bytes"
        )));
    }
    Ok(())
}

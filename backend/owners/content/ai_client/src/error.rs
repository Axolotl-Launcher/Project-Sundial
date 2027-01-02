// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ai_server::AiError;
use axlauncher_network_spi::auth::TransportError;
use thiserror::Error;

pub(crate) const MAX_ERROR_MESSAGE_BYTES: usize = 2048;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum AiClientError {
    #[error(transparent)]
    Catalog(#[from] AiError),
    #[error("provider '{provider}' model '{model}' does not support protocol '{protocol}'")]
    UnsupportedProtocol {
        provider: String,
        model: String,
        protocol: String,
    },
    #[error("provider '{provider}' model '{model}' is not a chat model")]
    NotChatModel { provider: String, model: String },
    #[error("provider '{provider}' model '{model}' does not support {feature}")]
    UnsupportedCapability {
        provider: String,
        model: String,
        feature: &'static str,
    },
    #[error("invalid chat request: {0}")]
    InvalidRequest(String),
    #[error("invalid provider endpoint: {0}")]
    InvalidEndpoint(&'static str),
    #[error("provider '{0}' requires an API key")]
    MissingCredential(String),
    #[error("transport error: {0:?}")]
    Transport(TransportError),
    #[error("provider returned HTTP {status}: {message}")]
    Provider { status: u16, message: String },
    #[error("invalid provider response: {0}")]
    Decode(String),
    #[error("provider response exceeded {limit} bytes")]
    ResponseTooLarge { limit: usize },
    #[error("stream event exceeded {limit} bytes")]
    StreamEventTooLarge { limit: usize },
}

impl From<TransportError> for AiClientError {
    fn from(error: TransportError) -> Self {
        Self::Transport(error)
    }
}

// no-trace: pure error sanitization; no I/O or span context.
pub(crate) fn sanitize_message(message: &str, redaction: Option<&str>) -> String {
    let mut text = message.to_owned();
    if let Some(secret) = redaction
        && !secret.is_empty()
    {
        text = text.replace(secret, "[redacted]");
    }
    let collapsed = collapse_whitespace(&text);
    truncate_text(&collapsed, MAX_ERROR_MESSAGE_BYTES)
}

fn collapse_whitespace(text: &str) -> String {
    let mut collapsed = String::new();
    for word in text.split_whitespace() {
        if !collapsed.is_empty() {
            collapsed.push(' ');
        }
        collapsed.push_str(word);
    }
    collapsed
}

fn truncate_text(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_owned();
    }
    let mut end = limit;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}...", &text[..end])
}

// no-trace: pure error sanitization; no I/O or span context.
pub(crate) fn redact_error(error: AiClientError, redaction: Option<&str>) -> AiClientError {
    match error {
        AiClientError::Decode(message) => {
            AiClientError::Decode(sanitize_message(&message, redaction))
        }
        AiClientError::Provider { status, message } => AiClientError::Provider {
            status,
            message: sanitize_message(&message, redaction),
        },
        other => other,
    }
}

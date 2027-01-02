// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::time::Duration;

use axlauncher_ai_server::{ApiKeyClass, ApiKeyInput, ProviderAuthMode};
use axlauncher_network_spi::auth::{
    ApiKey, AuthNetwork, Body, ByteStream, Request, RequestOptions, StreamResponse, TransportError,
};
use futures::stream::StreamExt;
use serde_json::Value;
use tracing::Instrument;

use crate::error::{redact_error, sanitize_message};
use crate::protocol;
use crate::stream::{ChatStream, chat_stream};
use crate::validate;
use crate::{AiClientError, ChatProtocol, ChatRequest, ChatResponse, ResolvedTarget};

const USER_AGENT: &str = concat!(
    "Axolotl-2.0/",
    env!("CARGO_PKG_VERSION"),
    " (",
    env!("CARGO_PKG_REPOSITORY"),
    ")"
);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);
const ERROR_BODY_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_RESPONSE_BYTES: usize = 16 * 1024 * 1024;
const MAX_REQUEST_BYTES: usize = 16 * 1024 * 1024;
const MAX_ERROR_BODY_BYTES: usize = 64 * 1024;

pub struct AiClient<A> {
    transport: A,
}

impl<A> AiClient<A> {
    // no-trace: constructs the client wrapper; no I/O or span context.
    pub fn new(transport: A) -> Self {
        Self { transport }
    }
}

impl<A: AuthNetwork> AiClient<A> {
    // no-trace: request tracing is attached to the inner future; no additional span.
    pub async fn chat(
        &self,
        target: &ResolvedTarget,
        key: &ApiKeyInput,
        request: &ChatRequest,
    ) -> Result<ChatResponse, AiClientError> {
        let span = tracing::info_span!(
            "ai_client.chat",
            provider = %target.provider_id,
            model = %target.model_id,
            protocol = %target.protocol
        );
        self.chat_inner(target, key, request).instrument(span).await
    }

    async fn chat_inner(
        &self,
        target: &ResolvedTarget,
        key: &ApiKeyInput,
        request: &ChatRequest,
    ) -> Result<ChatResponse, AiClientError> {
        validate::validate_request(target, request)?;
        let body = protocol::build_body(target.protocol, target, request, false)?;
        validate::check_request_size(target, &body, MAX_REQUEST_BYTES)?;
        let (response, redaction) = self.send(target, key, body, false).await?;
        let (status, _, body) = response;
        if !is_success(status) {
            return Err(provider_error(status, body, redaction.as_deref()).await);
        }
        let body =
            collect_prefix(body, MAX_RESPONSE_BYTES.saturating_add(1), REQUEST_TIMEOUT).await?;
        if body.len() > MAX_RESPONSE_BYTES {
            return Err(AiClientError::ResponseTooLarge {
                limit: MAX_RESPONSE_BYTES,
            });
        }
        protocol::parse_response(target.protocol, &body)
            .map_err(|error| redact_error(error, redaction.as_deref()))
    }

    // no-trace: request tracing is attached to the inner future; no additional span.
    pub async fn stream_chat(
        &self,
        target: &ResolvedTarget,
        key: &ApiKeyInput,
        request: &ChatRequest,
    ) -> Result<ChatStream, AiClientError> {
        let span = tracing::info_span!(
            "ai_client.stream",
            provider = %target.provider_id,
            model = %target.model_id,
            protocol = %target.protocol
        );
        self.stream_chat_inner(target, key, request)
            .instrument(span)
            .await
    }

    async fn stream_chat_inner(
        &self,
        target: &ResolvedTarget,
        key: &ApiKeyInput,
        request: &ChatRequest,
    ) -> Result<ChatStream, AiClientError> {
        validate::validate_request(target, request)?;
        let body = protocol::build_body(target.protocol, target, request, true)?;
        validate::check_request_size(target, &body, MAX_REQUEST_BYTES)?;
        let (response, redaction) = self.send(target, key, body, true).await?;
        let (status, _, body) = response;
        if !is_success(status) {
            return Err(provider_error(status, body, redaction.as_deref()).await);
        }
        let parser = protocol::stream_parser(target.protocol);
        Ok(chat_stream(body, parser, redaction))
    }

    async fn send(
        &self,
        target: &ResolvedTarget,
        key: &ApiKeyInput,
        body: String,
        stream: bool,
    ) -> Result<(StreamResponse, Option<String>), AiClientError> {
        let secret = send_secret(target, key)?;
        let redaction = key_secret(key).map(str::to_owned);
        let response = {
            let request = build_request(target, secret.as_ref(), body, stream);
            self.transport.send_stream(request).await?
        };
        Ok((response, redaction))
    }
}

fn key_secret(key: &ApiKeyInput) -> Option<&str> {
    match key {
        ApiKeyInput::Text(value) if key.classify() == ApiKeyClass::Custom => Some(value.trim()),
        _ => None,
    }
}

fn send_secret(
    target: &ResolvedTarget,
    key: &ApiKeyInput,
) -> Result<Option<ApiKey>, AiClientError> {
    match target.auth {
        ProviderAuthMode::Anonymous => Ok(None),
        ProviderAuthMode::Credential => key_secret(key)
            .and_then(ApiKey::new)
            .map(Some)
            .ok_or_else(|| AiClientError::MissingCredential(target.provider_id.clone())),
    }
}

const JSON_HEADERS: [(&str, &str); 1] = [("accept", "application/json")];
const SSE_HEADERS: [(&str, &str); 1] = [("accept", "text/event-stream")];
const MESSAGES_JSON_HEADERS: [(&str, &str); 2] = [
    ("anthropic-version", protocol::ANTHROPIC_VERSION),
    ("accept", "application/json"),
];
const MESSAGES_SSE_HEADERS: [(&str, &str); 2] = [
    ("anthropic-version", protocol::ANTHROPIC_VERSION),
    ("accept", "text/event-stream"),
];

fn request_headers(
    protocol: ChatProtocol,
    stream: bool,
) -> &'static [(&'static str, &'static str)] {
    match (protocol, stream) {
        (ChatProtocol::Messages, true) => &MESSAGES_SSE_HEADERS,
        (ChatProtocol::Messages, false) => &MESSAGES_JSON_HEADERS,
        (_, true) => &SSE_HEADERS,
        (_, false) => &JSON_HEADERS,
    }
}

fn build_request<'a>(
    target: &'a ResolvedTarget,
    secret: Option<&'a ApiKey>,
    body: String,
    stream: bool,
) -> Request<'a> {
    let mut request = match (target.protocol, secret) {
        (ChatProtocol::Messages, Some(secret)) => Request::keyed(&target.url, USER_AGENT, secret),
        _ => Request::new(&target.url, USER_AGENT),
    };
    if target.protocol != ChatProtocol::Messages
        && let Some(secret) = secret
    {
        request = request.with_bearer(secret.expose_secret());
    }
    let options = RequestOptions {
        headers: request_headers(target.protocol, stream),
        http_allowed: target.allow_http,
    };
    request
        .with_options(options)
        .with_timeout(REQUEST_TIMEOUT)
        .with_body(Body::Json(body))
}

fn is_success(status: u16) -> bool {
    (200..300).contains(&status)
}

async fn provider_error(status: u16, body: ByteStream, redaction: Option<&str>) -> AiClientError {
    let body = collect_prefix(body, MAX_ERROR_BODY_BYTES, ERROR_BODY_TIMEOUT)
        .await
        .unwrap_or_default();
    let raw = extract_error_message(&body);
    AiClientError::Provider {
        status,
        message: sanitize_message(&raw, redaction),
    }
}

fn extract_error_message(body: &[u8]) -> String {
    if let Ok(value) = serde_json::from_slice::<Value>(body)
        && let Some(message) = protocol::provider_error_message(&value)
    {
        return message;
    }
    let text = String::from_utf8_lossy(body);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        "no error details".to_owned()
    } else {
        trimmed.to_owned()
    }
}

async fn read_prefix(mut stream: ByteStream, limit: usize) -> Result<Vec<u8>, AiClientError> {
    let mut bytes = Vec::new();
    while bytes.len() < limit {
        let Some(chunk) = stream.next().await else {
            break;
        };
        let chunk = chunk?;
        if append_prefix(&mut bytes, &chunk, limit) {
            break;
        }
    }
    Ok(bytes)
}

fn append_prefix(bytes: &mut Vec<u8>, chunk: &[u8], limit: usize) -> bool {
    let remaining = limit - bytes.len();
    let take = remaining.min(chunk.len());
    bytes.extend_from_slice(&chunk[..take]);
    take < chunk.len()
}

async fn collect_prefix(
    stream: ByteStream,
    limit: usize,
    timeout: Duration,
) -> Result<Vec<u8>, AiClientError> {
    tokio::time::timeout(timeout, read_prefix(stream, limit))
        .await
        .map_err(|_| AiClientError::Transport(TransportError::Timeout))?
}

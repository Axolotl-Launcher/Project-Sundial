// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::time::Duration;

use axlauncher_core::desktop::ai_client::{
    AiClientError, ChatProtocol, ChatRequest, ChatStream, DesktopAiClient, FinishReason,
    ResolvedTarget, StreamEvent, ToolCall, Usage,
};
use axlauncher_core::desktop::ai_server::{
    AuthConfig, CustomModel, CustomProvider, ProviderKeyInput,
};
use axlauncher_ui::{
    AppContext, AsyncApp, Context, Entity, InputEvent, InputState, WeakEntity, Window,
};
use futures::StreamExt;

use super::AiServerDebug;
use super::feedback;
use crate::i18n::tr;

const PROTOCOL_AUTO: &str = "auto";
pub(super) const MAX_STREAM_RESULT_BYTES: usize = 4 * 1024 * 1024;
const DEBUG_STREAM_DEADLINE: Duration = Duration::from_secs(300);

pub(super) struct ClientResult {
    pub(super) target: ResolvedTarget,
    pub(super) text: String,
    pub(super) tool_calls: Vec<ToolCall>,
    pub(super) finish_reason: FinishReason,
    pub(super) usage: Usage,
    pub(super) streamed: bool,
}

struct ClientInputs {
    provider: String,
    model: String,
    message: String,
    protocol: Option<ChatProtocol>,
    key: ProviderKeyInput,
    config: AuthConfig,
}

impl AiServerDebug {
    pub(super) fn client_enter(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if super::is_enter(event) {
            self.run_client(false, cx);
        }
    }

    pub(super) fn run_client(&mut self, stream: bool, cx: &mut Context<'_, Self>) {
        if self.client_busy {
            return;
        }
        let Some(server) = self.client.clone() else {
            self.set_client_error(self.server_unavailable(cx), cx);
            return;
        };
        let inputs = match self.client_inputs(cx) {
            Ok(inputs) => inputs,
            Err(error) => {
                self.set_client_error(error, cx);
                return;
            }
        };
        let client = self.ai_client.clone();
        let generation = self.config_generation;
        self.client_busy = true;
        self.client_error = None;
        self.client_result = None;
        cx.notify();
        let task =
            cx.background_spawn(async move { run_request(client, server, inputs, stream).await });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            deliver_client(view, cx, generation, result);
        })
        .detach();
    }

    fn server_unavailable(&self, cx: &Context<'_, Self>) -> String {
        self.init_error
            .clone()
            .unwrap_or_else(|| tr(cx, "ai-server.unavailable").to_owned())
    }

    fn set_client_error(&mut self, error: String, cx: &mut Context<'_, Self>) {
        self.client_error = Some(error);
        cx.notify();
    }

    fn client_inputs(&self, cx: &Context<'_, Self>) -> Result<ClientInputs, String> {
        let provider = self.requested_provider.read(cx).value().trim().to_owned();
        let model = self.client_model.read(cx).value().trim().to_owned();
        let base_url = self.client_base_url.read(cx).value().trim().to_owned();
        let message = self.client_message.read(cx).value().trim().to_owned();
        if provider.is_empty() {
            return Err(tr(cx, "ai-client.error.provider").to_owned());
        }
        if model.is_empty() {
            return Err(tr(cx, "ai-client.error.model").to_owned());
        }
        if message.is_empty() {
            return Err(tr(cx, "ai-client.error.message").to_owned());
        }
        let protocol = parse_protocol(&self.client_protocol.read(cx).value())
            .map_err(|protocol| protocol_error(protocol, cx))?;
        let key = feedback::key_input(&self.key_input.read(cx).value());
        let public_providers =
            feedback::parse_public_providers(&self.public_providers.read(cx).value());
        let config = client_config(&provider, &model, &base_url, public_providers);
        Ok(ClientInputs {
            provider,
            model,
            message,
            protocol,
            key,
            config,
        })
    }

    fn finish_client(
        &mut self,
        generation: u64,
        result: Result<ClientResult, String>,
        cx: &mut Context<'_, Self>,
    ) {
        if generation != self.config_generation {
            return;
        }
        self.client_busy = false;
        match result {
            Ok(result) => {
                self.client_result = Some(result);
            }
            Err(error) => {
                self.client_error = Some(error);
            }
        }
        cx.notify();
    }
}

pub(super) fn parse_protocol(raw: &str) -> Result<Option<ChatProtocol>, &str> {
    let raw = raw.trim();
    if raw.is_empty() || raw.eq_ignore_ascii_case(PROTOCOL_AUTO) {
        return Ok(None);
    }
    ChatProtocol::parse(raw).map(Some).ok_or(raw)
}

fn protocol_error(protocol: &str, cx: &Context<'_, AiServerDebug>) -> String {
    protocol_error_text(tr(cx, "ai-client.error.protocol"), protocol)
}

pub(super) fn protocol_error_text(template: &str, protocol: &str) -> String {
    crate::i18n::interpolate(template, &[("protocol", protocol)])
}

pub(super) fn client_config(
    provider: &str,
    model: &str,
    base_url: &str,
    public_providers: Vec<String>,
) -> AuthConfig {
    let custom_providers = if base_url.is_empty() {
        Vec::new()
    } else {
        vec![custom_provider(provider, model, base_url)]
    };
    AuthConfig {
        public_providers,
        custom_providers,
    }
}

fn custom_provider(provider: &str, model: &str, base_url: &str) -> CustomProvider {
    CustomProvider {
        id: provider.to_owned(),
        name: provider.to_owned(),
        doc: None,
        base_url: Some(base_url.to_owned()),
        env: None,
        anonymous: true,
        models: vec![CustomModel {
            id: model.to_owned(),
            name: None,
            base_url: Some(base_url.to_owned()),
        }],
    }
}

async fn run_request(
    client: DesktopAiClient,
    server: axlauncher_core::desktop::ai_server::DesktopAiServer,
    inputs: ClientInputs,
    stream: bool,
) -> Result<ClientResult, String> {
    let target = client
        .resolve(
            &server,
            &inputs.key,
            &inputs.provider,
            &inputs.model,
            inputs.protocol,
            &inputs.config,
        )
        .map_err(|error| error.to_string())?;
    let request = ChatRequest::user(inputs.message);
    if stream {
        run_stream(&client, target, &inputs.key, request).await
    } else {
        run_chat(&client, target, &inputs.key, request).await
    }
}

async fn run_chat(
    client: &DesktopAiClient,
    target: ResolvedTarget,
    key: &ProviderKeyInput,
    request: ChatRequest,
) -> Result<ClientResult, String> {
    let response = client
        .chat(&target, key, &request)
        .await
        .map_err(|error| error.to_string())?;
    Ok(ClientResult {
        target,
        text: response.message.text,
        tool_calls: response.message.tool_calls,
        finish_reason: response.finish_reason,
        usage: response.usage,
        streamed: false,
    })
}

#[derive(Default)]
pub(super) struct StreamAccumulator {
    text: String,
    tool_calls: Vec<ToolCall>,
    finish_reason: Option<FinishReason>,
    usage: Usage,
    retained_bytes: usize,
}

impl StreamAccumulator {
    pub(super) fn apply(&mut self, event: StreamEvent) -> Result<(), AiClientError> {
        match event {
            StreamEvent::TextDelta(delta) => {
                self.account(delta.len())?;
                self.text.push_str(&delta);
            }
            StreamEvent::ToolCallStart { id, name } => {
                self.account(id.len().saturating_add(name.len()))?;
                self.tool_calls.push(ToolCall {
                    id,
                    name,
                    arguments: String::new(),
                });
            }
            StreamEvent::ToolCallDelta { id, arguments } => {
                self.account(arguments.len())?;
                append_tool_arguments(&mut self.tool_calls, &id, &arguments);
            }
            StreamEvent::Usage(usage) => self.usage = usage,
            StreamEvent::Finish(reason) => self.finish_reason = Some(reason),
            StreamEvent::Done => {}
        }
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn retained_bytes(&self) -> usize {
        self.retained_bytes
    }

    fn account(&mut self, bytes: usize) -> Result<(), AiClientError> {
        let limit = MAX_STREAM_RESULT_BYTES;
        let next = self
            .retained_bytes
            .checked_add(bytes)
            .ok_or(AiClientError::ResponseTooLarge { limit })?;
        if next > limit {
            return Err(AiClientError::ResponseTooLarge { limit });
        }
        self.retained_bytes = next;
        Ok(())
    }
}

fn append_tool_arguments(tool_calls: &mut [ToolCall], id: &str, arguments: &str) {
    if let Some(call) = tool_calls.iter_mut().find(|call| call.id == id) {
        call.arguments.push_str(arguments);
    }
}

async fn collect_stream(
    stream: &mut ChatStream,
    target: ResolvedTarget,
) -> Result<ClientResult, String> {
    let mut accumulator = StreamAccumulator::default();
    while let Some(event) = stream.next().await {
        let event = event.map_err(|error| error.to_string())?;
        accumulator
            .apply(event)
            .map_err(|error| error.to_string())?;
    }
    Ok(ClientResult {
        target,
        text: accumulator.text,
        tool_calls: accumulator.tool_calls,
        finish_reason: accumulator.finish_reason.unwrap_or(FinishReason::Stop),
        usage: accumulator.usage,
        streamed: true,
    })
}

async fn run_stream(
    client: &DesktopAiClient,
    target: ResolvedTarget,
    key: &ProviderKeyInput,
    request: ChatRequest,
) -> Result<ClientResult, String> {
    let mut stream = client
        .stream_chat(&target, key, &request)
        .await
        .map_err(|error| error.to_string())?;
    tokio::time::timeout(DEBUG_STREAM_DEADLINE, collect_stream(&mut stream, target))
        .await
        .map_err(|_| "AI streaming request exceeded the time limit".to_owned())?
}

fn deliver_client(
    view: WeakEntity<AiServerDebug>,
    cx: &mut AsyncApp,
    generation: u64,
    result: Result<ClientResult, String>,
) {
    view.update(cx, |this, cx| this.finish_client(generation, result, cx))
        .unwrap_or_else(|error| tracing::debug!(%error, "AI client reply outlived the view"));
}

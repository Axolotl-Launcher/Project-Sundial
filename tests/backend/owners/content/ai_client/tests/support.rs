// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use axlauncher_ai_client::{ChatProtocol, ResolvedTarget};
use axlauncher_ai_server::{ApiKeyInput, ProviderAuthMode};
use axlauncher_network_spi::auth::{
    AuthNetwork, Body, ByteStream, Method, Request, Response, StreamResponse, TransportError,
};
use bytes::Bytes;
use futures::stream::StreamExt;

#[derive(Clone)]
pub struct Captured {
    pub url: String,
    pub post: bool,
    pub headers: Vec<(String, String)>,
    pub bearer: Option<String>,
    pub api_key: Option<String>,
    pub body: String,
    pub http_allowed: bool,
}

pub struct Canned {
    pub status: u16,
    pub chunks: Vec<Result<Vec<u8>, TransportError>>,
}

pub struct FakeState {
    responses: VecDeque<Canned>,
    captured: Vec<Captured>,
}

#[derive(Clone)]
pub struct FakeTransport {
    state: Arc<Mutex<FakeState>>,
}

impl FakeTransport {
    pub fn new(responses: Vec<Canned>) -> Self {
        Self {
            state: Arc::new(Mutex::new(FakeState {
                responses: responses.into(),
                captured: Vec::new(),
            })),
        }
    }

    pub fn captured(&self) -> Vec<Captured> {
        self.state.lock().unwrap().captured.clone()
    }

    fn capture(&self, request: Request<'_>) -> StreamResponse {
        let api_key = request.api_key().map(|key| key.expose_secret().to_owned());
        let options = request.options;
        let headers = options
            .headers
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        let url = request.url.to_owned();
        let post = matches!(request.method(), Method::Post);
        let bearer = {
            let value = request.bearer;
            value.map(str::to_owned)
        };
        let body = match request.into_body() {
            Some(Body::Json(text)) => text,
            _ => String::new(),
        };
        self.state.lock().unwrap().captured.push(Captured {
            url,
            post,
            headers,
            bearer,
            api_key,
            body,
            http_allowed: options.http_allowed,
        });
        let canned = self
            .state
            .lock()
            .unwrap()
            .responses
            .pop_front()
            .expect("canned response");
        let body: ByteStream = futures::stream::iter(
            canned
                .chunks
                .into_iter()
                .map(|chunk| chunk.map(Bytes::from)),
        )
        .boxed();
        (canned.status, None, body)
    }
}

impl AuthNetwork for FakeTransport {
    async fn send(&self, request: Request<'_>) -> Result<Response, TransportError> {
        let _ = self.capture(request);
        Err(TransportError::InvalidResponse)
    }

    async fn send_stream(&self, request: Request<'_>) -> Result<StreamResponse, TransportError> {
        Ok(self.capture(request))
    }
}

pub fn resolved_target(
    protocol: ChatProtocol,
    auth: ProviderAuthMode,
    url: &str,
    allow_http: bool,
) -> ResolvedTarget {
    ResolvedTarget {
        requested_provider: "demo".into(),
        provider_id: "demo".into(),
        provider_name: "Demo".into(),
        model_id: "demo-model".into(),
        model_name: "Demo Model".into(),
        protocol,
        url: url.into(),
        auth,
        fallback: false,
        allow_http,
        supports_tools: true,
        supports_temperature: true,
        supports_top_p: true,
        supports_top_k: true,
        output_limit: Some(128_000),
        request_limit: Some(1024 * 1024),
    }
}

pub fn custom_key() -> ApiKeyInput {
    ApiKeyInput::Text("sk-test-secret".into())
}

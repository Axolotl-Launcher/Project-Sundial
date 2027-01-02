// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fmt;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Delete,
}

use bytes::Bytes;
use futures::stream::BoxStream;

pub type ByteStream = BoxStream<'static, Result<Bytes, TransportError>>;

pub trait AuthNetwork {
    fn send(&self, request: Request<'_>) -> impl Future<Output = Result<Response, TransportError>>;

    fn send_stream(
        &self,
        request: Request<'_>,
    ) -> impl Future<Output = Result<StreamResponse, TransportError>> {
        async move {
            let _ = request;
            Err(TransportError::InvalidResponse)
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct ApiKey(Arc<str>);

impl ApiKey {
    pub fn new(value: &str) -> Option<Self> {
        (!value.is_empty() && value.bytes().all(|byte| byte.is_ascii_graphic()))
            .then(|| Self(Arc::from(value)))
    }

    pub fn expose_secret(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ApiKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ApiKey([redacted])")
    }
}

#[derive(Clone, Copy, Default)]
pub struct RequestOptions<'a> {
    pub headers: &'a [(&'a str, &'a str)],
    pub http_allowed: bool,
}

#[non_exhaustive]
pub struct Request<'a> {
    pub url: &'a str,
    pub user_agent: &'a str,
    pub bearer: Option<&'a str>,
    pub options: RequestOptions<'a>,
    body: Option<Body>,
    api_key: Option<&'a ApiKey>,
    minecraft_service: bool,
    method: Method,
    timeout: Option<Duration>,
    response_limit: Option<usize>,
}

impl<'a> Request<'a> {
    // no-trace: pure request builder or in-memory accessor; no I/O or span context.
    pub fn new(url: &'a str, user_agent: &'a str) -> Self {
        Self {
            url,
            user_agent,
            bearer: None,
            options: RequestOptions::default(),
            body: None,
            api_key: None,
            minecraft_service: false,
            method: Method::Get,
            timeout: None,
            response_limit: None,
        }
    }

    pub fn with_bearer(mut self, token: &'a str) -> Self {
        self.bearer = Some(token);
        self
    }

    // no-trace: pure request builder or in-memory accessor; no I/O or span context.
    pub fn with_options(mut self, options: RequestOptions<'a>) -> Self {
        self.options = options;
        self
    }

    pub fn with_body(mut self, body: Body) -> Self {
        if self.method == Method::Get {
            self.method = Method::Post;
        }
        self.body = Some(body);
        self
    }

    pub fn body(&self) -> Option<&Body> {
        self.body.as_ref()
    }

    pub fn into_body(self) -> Option<Body> {
        self.body
    }

    pub fn delete(url: &'a str, user_agent: &'a str) -> Self {
        Self {
            method: Method::Delete,
            ..Self::new(url, user_agent)
        }
    }
    pub fn put_json(url: &'a str, user_agent: &'a str, json: String) -> Self {
        Self {
            method: Method::Put,
            body: Some(Body::Json(json)),
            ..Self::new(url, user_agent)
        }
    }
    pub fn method(&self) -> Method {
        self.method
    }
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }
    pub fn timeout(&self) -> Option<Duration> {
        self.timeout
    }
    pub fn with_response_limit(mut self, limit: usize) -> Self {
        self.response_limit = Some(limit);
        self
    }
    pub fn response_limit(&self) -> Option<usize> {
        self.response_limit
    }

    pub fn keyed(url: &'a str, user_agent: &'a str, key: &'a ApiKey) -> Self {
        Self {
            api_key: Some(key),
            ..Self::new(url, user_agent)
        }
    }

    pub fn api_key(&self) -> Option<&'a ApiKey> {
        self.api_key
    }

    pub fn with_minecraft_service(mut self) -> Self {
        self.minecraft_service = true;
        self
    }

    pub fn is_minecraft_service(&self) -> bool {
        self.minecraft_service
            && self.api_key.is_none()
            && matches!(
                (self.method, &self.body),
                (Method::Get, None) | (Method::Post, Some(Body::Json(_)))
            )
    }
}

pub enum Body {
    Form(String),
    Json(String),
    GzipJson(String),
    Skin { png: Vec<u8>, slim: bool },
}

pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
    pub retry_after_seconds: Option<u32>,
}

pub type StreamResponse = (u16, Option<u32>, ByteStream);

impl Response {
    pub fn new(status: u16, body: Vec<u8>) -> Self {
        Self {
            status,
            body,
            retry_after_seconds: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportError {
    Unavailable,
    Timeout,
    InvalidResponse,
}

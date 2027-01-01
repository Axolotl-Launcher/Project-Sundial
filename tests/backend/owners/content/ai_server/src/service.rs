// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::task::{Context, Poll};

use axlauncher_network_spi::FetchError;
use axlauncher_storage::DataDir;
use serde_json::{Value, json};

use super::*;
use crate::{ModelFilter, ModelType, PROVIDERS_URL, RefreshOutcome};

#[derive(Clone)]
struct FakeNetwork {
    responses: Arc<StdMutex<HashMap<String, Result<Vec<u8>, FetchError>>>>,
    calls: Arc<StdMutex<Vec<String>>>,
    yields: Arc<AtomicUsize>,
    active: Arc<AtomicUsize>,
    max_active: Arc<AtomicUsize>,
    hook: Arc<StdMutex<Option<Box<dyn FnOnce() + Send>>>>,
}

impl FakeNetwork {
    fn new() -> Self {
        Self {
            responses: Arc::new(StdMutex::new(HashMap::new())),
            calls: Arc::new(StdMutex::new(Vec::new())),
            yields: Arc::new(AtomicUsize::new(0)),
            active: Arc::new(AtomicUsize::new(0)),
            max_active: Arc::new(AtomicUsize::new(0)),
            hook: Arc::new(StdMutex::new(None)),
        }
    }

    fn set(&self, url: &str, body: impl Into<Vec<u8>>) {
        self.responses
            .lock()
            .unwrap()
            .insert(url.to_owned(), Ok(body.into()));
    }

    fn fail(&self, url: &str, message: &str) {
        self.responses
            .lock()
            .unwrap()
            .insert(url.to_owned(), Err(FetchError::Fatal(message.to_owned())));
    }

    fn set_yields(&self, yields: usize) {
        self.yields.store(yields, Ordering::SeqCst);
    }

    fn set_hook(&self, hook: impl FnOnce() + Send + 'static) {
        *self.hook.lock().unwrap() = Some(Box::new(hook));
    }

    fn calls(&self, url: &str) -> usize {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|requested| requested.as_str() == url)
            .count()
    }
}

struct YieldOnce(bool);

impl Future for YieldOnce {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.0 {
            Poll::Ready(())
        } else {
            self.0 = true;
            cx.waker().wake_by_ref();
            Poll::Pending
        }
    }
}

impl Network for FakeNetwork {
    async fn fetch(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        self.calls.lock().unwrap().push(url.to_owned());
        let active = self.active.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_active.fetch_max(active, Ordering::SeqCst);
        let yields = self.yields.load(Ordering::SeqCst);
        for _ in 0..yields {
            YieldOnce(false).await;
        }
        let hook = self.hook.lock().unwrap().take();
        if let Some(hook) = hook {
            hook();
        }
        let response = self
            .responses
            .lock()
            .unwrap()
            .get(url)
            .cloned()
            .unwrap_or_else(|| Err(FetchError::Fatal(format!("no response for {url}"))));
        self.active.fetch_sub(1, Ordering::SeqCst);
        response
    }
}

fn provider_url(id: &str) -> String {
    format!("{PROVIDERS_URL}{id}.json")
}

fn provider_hash(body: &str) -> String {
    crate::store::sha256_hex(body.as_bytes())[..16].to_owned()
}

fn provider_body(id: &str, name: &str, models: Value) -> String {
    json!({
        "id": id,
        "name": name,
        "doc": format!("https://{id}.invalid/docs"),
        "env": [format!("{}_API_KEY", id.to_uppercase())],
        "models": models,
    })
    .to_string()
}

fn index_body(entries: &[(&str, &str, &str, usize, usize)]) -> String {
    let mut providers = serde_json::Map::new();
    for (id, name, hash, bytes, model_count) in entries {
        providers.insert(
            (*id).to_owned(),
            json!({
                "id": id,
                "name": name,
                "doc": format!("https://{id}.invalid/docs"),
                "env": [format!("{}_API_KEY", id.to_uppercase())],
                "hash": hash,
                "bytes": bytes,
                "model_count": model_count,
                "types": ["chat"],
            }),
        );
    }
    json!({"version": 1, "providers": providers}).to_string()
}

fn alpha_models() -> Value {
    json!({
        "alpha-chat": {
            "id": "alpha-chat",
            "type": "chat",
            "name": "Alpha Chat",
            "description": "General assistant",
            "family": "alpha",
            "modalities": {"input": ["text", "image/png"], "output": ["text"]},
            "capabilities": {
                "tools": {"supported": true},
                "reasoning": {"supported": true, "effort": ["high"]},
                "cache": {"implicit": {"min_tokens": 1024}},
                "structured_output": true,
                "temperature": true
            },
            "limit": {"context": 128000, "input": 64000, "output": 8192},
            "cost": {
                "text": {
                    "input": {"price": 3.0, "cache": {"read": 0.3, "write": {"5m": 3.75}}},
                    "output": {"price": 15.0}
                }
            },
            "api": {"messages": {"base_url": "https://alpha.invalid/v1"}},
            "recommended_api": "messages"
        },
        "alpha-image": {
            "id": "alpha-image",
            "type": "image",
            "name": "Alpha Image",
            "description": "Drawing model",
            "modalities": {"input": ["text"], "output": ["image/png"]},
            "capabilities": {"tools": {"supported": false}, "reasoning": {"supported": false}},
            "limit": {},
            "cost": {}
        }
    })
}

fn beta_models() -> Value {
    json!({
        "beta-cheap": {
            "id": "beta-cheap",
            "type": "chat",
            "name": "Cheap Chat",
            "description": "Low-cost assistant",
            "modalities": {"input": ["text"], "output": ["text"]},
            "capabilities": {"tools": {"supported": false}, "reasoning": {"supported": false}},
            "limit": {"context": 32000, "output": 2000},
            "cost": {
                "text": {
                    "input": {"price": 0.1},
                    "output": {"price": 0.2}
                }
            }
        },
        "beta-speech": {
            "id": "beta-speech",
            "type": "speech",
            "name": "Beta Speech",
            "modalities": {"input": ["text"], "output": ["audio/mpeg"]},
            "capabilities": {"tools": {"supported": false}, "reasoning": {"supported": false}},
            "limit": {},
            "cost": {}
        }
    })
}

struct Fixture {
    _root: tempfile::TempDir,
    data: DataDir,
    network: FakeNetwork,
    server: AiServer<FakeNetwork>,
}

fn fixture() -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let network = FakeNetwork::new();
    let alpha = provider_body("alpha", "Alpha", alpha_models());
    let beta = provider_body("beta", "Beta", beta_models());
    let alpha_hash = provider_hash(&alpha);
    let beta_hash = provider_hash(&beta);
    let index = index_body(&[
        ("alpha", "Alpha", &alpha_hash, alpha.len(), 2),
        ("beta", "Beta", &beta_hash, beta.len(), 2),
    ]);
    network.set(INDEX_URL, index);
    network.set(&provider_url("alpha"), alpha);
    network.set(&provider_url("beta"), beta);
    let server = AiServer::new(&data, network.clone());
    Fixture {
        _root: root,
        data,
        network,
        server,
    }
}

#[test]
fn refresh_all_populates_status_and_provider_cache() {
    let fixture = fixture();
    let server = &fixture.server;
    let initial = server.status();
    assert!(initial.index.is_none());
    assert_eq!(initial.total_providers, 0);
    assert_eq!(initial.cached_providers, 0);
    assert!(matches!(server.providers(), Err(AiError::IndexUnavailable)));
    assert!(matches!(
        server.models(&ModelFilter::default()),
        Err(AiError::IndexUnavailable)
    ));

    let report = pollster::block_on(server.refresh_all()).unwrap();
    assert_eq!(report.index.outcome, RefreshOutcome::Refreshed);
    assert_eq!(report.index.version, Some(1));
    assert_eq!(report.index.providers, 2);
    assert_eq!(report.index.models, 4);
    assert_eq!(report.total, 2);
    assert_eq!(report.refreshed, 2);
    assert_eq!(report.unchanged, 0);
    assert!(report.failed.is_empty());

    let status = server.status();
    assert_eq!(status.source, INDEX_URL);
    assert!(status.attribution.contains("models.dev"));
    let index = status.index.as_ref().unwrap();
    assert_eq!(index.version, 1);
    assert_eq!(index.providers, 2);
    assert_eq!(index.models, 4);
    assert_eq!(index.sha256.len(), 64);
    assert_eq!(status.total_providers, 2);
    assert_eq!(status.total_models, 4);
    assert_eq!(status.cached_providers, 2);
    assert_eq!(status.stale_providers, 0);
    assert_eq!(status.cached_models, 4);
    assert!(status.cache_error.is_none());

    let providers = server.providers().unwrap();
    assert_eq!(providers.len(), 2);
    assert!(
        providers
            .iter()
            .all(|provider| provider.cached && !provider.stale)
    );
    assert_eq!(providers[0].id, "alpha");
}

fn refreshed_fixture() -> Fixture {
    let fixture = fixture();
    pollster::block_on(fixture.server.refresh_all()).unwrap();
    fixture
}

#[test]
fn model_filters_cover_type_modality_and_capabilities() {
    let fixture = refreshed_fixture();
    let server = &fixture.server;
    let all = server.models(&ModelFilter::default()).unwrap();
    assert_eq!(all.len(), 4);
    assert_eq!(all[0].provider_id, "alpha");
    assert_eq!(all[0].model.name, "Alpha Chat");

    let chat = server
        .models(&ModelFilter {
            model_type: Some(ModelType::Chat),
            ..ModelFilter::default()
        })
        .unwrap();
    let ids: Vec<_> = chat.iter().map(|record| record.model.id.as_str()).collect();
    assert_eq!(ids, ["alpha-chat", "beta-cheap"]);

    let image_input = server
        .models(&ModelFilter {
            input_modality: Some("IMAGE/PNG".into()),
            ..ModelFilter::default()
        })
        .unwrap();
    assert_eq!(image_input.len(), 1);
    assert_eq!(image_input[0].model.id, "alpha-chat");

    let audio_output = server
        .models(&ModelFilter {
            output_modality: Some("audio/mpeg".into()),
            ..ModelFilter::default()
        })
        .unwrap();
    assert_eq!(audio_output.len(), 1);
    assert_eq!(audio_output[0].model.id, "beta-speech");

    let tool_models = server
        .models(&ModelFilter {
            require_tools: true,
            require_reasoning: true,
            require_structured_output: true,
            ..ModelFilter::default()
        })
        .unwrap();
    assert_eq!(tool_models.len(), 1);
    assert_eq!(tool_models[0].model.id, "alpha-chat");
}

#[test]
fn model_filters_cover_limits_prices_and_query() {
    let fixture = refreshed_fixture();
    let server = &fixture.server;
    let capable = server
        .models(&ModelFilter {
            min_context: Some(50_000),
            min_output: Some(4_000),
            max_input_price: Some(5.0),
            max_output_price: Some(20.0),
            ..ModelFilter::default()
        })
        .unwrap();
    assert_eq!(capable.len(), 1);
    assert_eq!(capable[0].model.id, "alpha-chat");

    let cheap = server
        .models(&ModelFilter {
            max_input_price: Some(1.0),
            ..ModelFilter::default()
        })
        .unwrap();
    assert_eq!(cheap.len(), 1);
    assert_eq!(cheap[0].model.id, "beta-cheap");

    let query = server
        .models(&ModelFilter {
            query: Some("DRAWING".into()),
            ..ModelFilter::default()
        })
        .unwrap();
    assert_eq!(query.len(), 1);
    assert_eq!(query[0].model.id, "alpha-image");
}

#[path = "service/refresh.rs"]
mod refresh;

#[path = "service/queries.rs"]
mod queries;

#[path = "service/selection.rs"]
mod selection;

<!-- SPDX-FileCopyrightText: 2026-2027 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->

# AI client

`axlauncher_ai_client` turns a `ai_server` provider/model selection into one
chat inference request. The catalog, cache, anonymous fallback, custom provider
policy and API key classification stay in [ai-server](ai-server.md); the client
only resolves an endpoint, encodes a request, sends it through the injected
`network_spi::auth::AuthNetwork` and normalizes the response or stream.

## Target resolution

`resolve_target` accepts a `ModelCatalog` implementation, API key input,
requested provider and model, an optional protocol and `AuthConfig`. The
catalog implementation uses `AiServer::select_provider` and `AiServer::model`;
the desktop facade implements the same trait for `DesktopAiServer`.

Resolution rules:

- The selected provider, not the requested provider, owns the model lookup. A
  missing model on a fallback provider is an error and is never redirected.
- Custom provider or custom model base URLs override catalog endpoints. A
  custom model defaults to `chat-completions`; a catalog model uses an explicit
  protocol, then `recommended_api`, then the order `chat-completions`,
  `responses`, `messages`.
- Catalog endpoints must use HTTPS. Base URLs supplied by a custom provider or
  custom model may use HTTP, including loopback and private local addresses.
  Query strings, fragments and embedded credentials are rejected.
- Endpoint paths come from the catalog endpoint when present, otherwise from the
  protocol default (`/chat/completions`, `/responses`, `/messages`).
- Resolved targets carry public metadata and capabilities only; keys are never
  stored in a target.

## Protocols and streaming

Supported protocol adapters:

- OpenAI-compatible `chat-completions` with Bearer authentication.
- OpenAI `responses` with Bearer authentication.
- Anthropic `messages` with `x-api-key` authentication and an
  `anthropic-version` header.

`AiClient::chat` returns normalized text, tool calls, finish reason, usage and
model. `AiClient::stream_chat` returns a `ChatStream` yielding text deltas, tool
call starts and argument deltas, usage, finish reason and a final `Done` event.
SSE parsing accepts chunk splits, CRLF, multi-line `data:` fields and unknown
fields or events. A stream without a protocol completion marker fails with a
decode error instead of appearing complete.

The client does not retry paid requests, execute tools, store conversations or
forward a credential to an anonymous or fallback provider.

## Transport contract

`network_spi::auth::Request` now carries bounded custom headers and an explicit
HTTP opt-in. `AuthNetwork::send_stream` returns a status plus a byte stream;
`AuthHttp` implements it with a dedicated streaming client, a header timeout and
per-chunk timeout/cancellation handled by the consumer. Plain HTTP is possible
only for requests marked with the opt-in, which the client sets solely for
custom provider or model base URLs. Existing `AuthNetwork::send` callers keep
HTTPS-only behavior. Non-streaming AI responses are collected through the same
bounded streaming path.

Request, response, SSE event, tool argument and error body sizes have registered
limits in `config/parameters.toml`. Provider error bodies are bounded, redacted
for the API key and truncated before they reach an error value or the UI.
Tracing spans carry provider, model and protocol only; prompts, completions,
keys and raw error bodies are not logged.

## Desktop and debug page

`core::desktop::ai_client::DesktopAiClient` caches an `AuthHttp` per DNS mode
and is cleared with the desktop runtime terminal path. The Debug page AI server
panel includes an AI client section using the same provider, key and public
provider inputs as provider selection, plus model, protocol, optional base URL
and message fields. A base URL creates a custom provider and therefore enables
HTTP or local endpoints for that test request. Both non-streaming and streaming
requests display the resolved target, finish reason, usage, tool calls and
response text.

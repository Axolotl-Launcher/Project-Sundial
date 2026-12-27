<!-- SPDX-FileCopyrightText: 2026 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->

# AI server catalog

`axlauncher_ai_server` is the runtime catalog and provider-selection foundation
under `core::desktop::ai_server`. It does not issue inference requests, expose a
local HTTP server, bundle a metadata snapshot, or persist API keys.

## Source and contract

The catalog reads the experimental models.dev v2 API:

- `https://models.dev/experimental/v2.0/index.json` returns the index version,
  provider identifiers, environment variable names, content hashes, byte sizes,
  model counts and model types.
- `https://models.dev/experimental/v2.0/providers/<id>.json` returns one
  provider shard with its models, modalities, capabilities, limits, costs and
  protocol endpoints.

The upstream catalog metadata is MIT licensed; see
[models.dev](https://models.dev). The launcher records this attribution in
`ServerStatus` and in the Debug page. No downloaded catalog data is committed.

Parsing tolerates unknown fields so experimental v2 additions do not break an
older launcher. `experimental` stays as raw JSON and the `cache` capability
accepts either a boolean or the explicit/implicit cache object. The loader
accepts index version 1, bounds the index and provider shards to 4 MiB and the
provider count to 4096, rejects invalid provider identifiers, enforces declared
provider byte sizes when downloading, and validates the JSON shape before a
cache file is replaced.

## Runtime sync and cache

`network_spi::Network` is injected for HTTP; cache locations come from storage:

- `DataPath::AiServer` resolves to `<cache>/ai-server`.
- `ManagedFile::AiServerManifest`, `AiServerIndex` and `AiServerProvider`
  resolve `manifest.json`, `index.json` and `providers/<id>.json`.

Every cached artifact is covered by a SHA-256 digest and byte count in the
manifest. Files are written atomically. Index refresh keeps cached shards that
still exist in the new index; if a shard's hash or size changed, it stays
readable as stale last-good data until a valid refresh replaces it. Failed or
mismatched provider refreshes leave that shard untouched. Refresh calls for the
same index or provider coalesce while in flight, and `refresh_all` bounds
provider fetches to eight concurrent requests while reporting per-provider
failures.

## API key and provider selection

`ApiKeyInput` distinguishes absent (`Missing`), JSON `Null` and text values:

- Absent, null, empty and whitespace-only values are anonymous.
- After trimming, ASCII case-insensitive `public`, `anonymous`, `0000000000`,
  `sk-Whatever` and `fake` are placeholders, not real credentials.
- Every other non-empty value is a custom credential. Its `Debug` output is
  redacted.

A custom credential selects the requested provider and is never forwarded to a
fallback provider. Anonymous or placeholder input selects the requested provider
only when it is anonymous-capable (`env` empty, explicitly listed in
`AuthConfig::public_providers`, custom `anonymous`, or custom empty `env`).
Otherwise fallback candidates are tried in order: explicit public providers,
catalog providers with empty `env`, then anonymous custom providers. No match
returns `SelectionError::NoAnonymousProvider`.

`AuthConfig::custom_providers` supplies caller-owned provider and model
overrides, including base URLs. The library keeps them only in memory; the
settings and credential owners remain responsible for any persisted user
configuration or real secret.

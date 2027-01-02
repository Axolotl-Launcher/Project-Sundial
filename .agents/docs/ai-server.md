<!-- SPDX-FileCopyrightText: 2026-2027 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->

# AI server catalog

`axlauncher_ai_server` is the runtime catalog and provider-selection foundation
under `core::desktop::ai_server`. It does not issue inference requests, expose a
local HTTP server, bundle a metadata snapshot, or persist API keys. Inference
requests and protocol adapters live in [ai-client](ai-client.md).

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
provider count to 4096, rejects invalid provider identifiers, validates the
syntax of present 16-hex SHA-256 provider prefixes, enforces declared provider
byte sizes and matching content hashes when downloading, and validates known
pricing field types and the JSON shape before a cache file is replaced.
Malformed present prices fail decoding while an absent cost stays optional. A
provider without an index hash is considered current when its cached shard was
also stored without one and the declared byte size matches.

## Runtime sync and cache

`network_spi::Network` is injected for HTTP; cache locations come from storage:

- `DataPath::AiServer` resolves to `<cache>/ai-server`.
- `ManagedFile::AiServerManifest`, `AiServerIndex`, `AiServerProvider`,
  `AiServerProviders` and `AiServerLock` resolve `manifest.json`,
  `index-<sha256>.json`, `providers/<id>-<sha256>.json`, the `providers`
  directory and `cache.lock`.

Every cached artifact has a content-addressed file name and is covered by a
SHA-256 digest and byte count in the manifest. Responses are read incrementally
with the index/provider byte limits. New artifacts are written before the
manifest is atomically replaced; the manifest is written last, so a failed
publication leaves the previous manifest and its artifacts readable. Readers
hold a shared cache lock and writers an exclusive cache lock across `AiServer`
instances and processes while pairing manifest and artifact reads,
publication and pruning. Status and provider listings check cached shards by
file presence and declared byte length; provider reads verify size, SHA-256 and
the shard schema. Obsolete or orphaned index/provider files are pruned after
the new manifest is committed; incomplete cleanup is logged without failing the
committed refresh and is retried by later publications. The cache manifest has
a 64 MiB aggregate byte budget.

Index refresh keeps cached shards that still exist in the new index; if a
shard's hash or size changed, it stays readable as stale last-good data until a
valid refresh replaces it. Failed, mismatched or obsolete provider refreshes
leave that shard untouched, including when the index changes while a fetch is
in flight. Cache status checks provider shards by file presence and declared
byte length before counting them, and cached model counts come from the stored
artifact. Refresh calls for the same
index or provider coalesce while in flight, and `refresh_all` bounds provider
fetches to eight concurrent requests while reporting per-provider failures.
Queries expose provider/model metadata plus type, modality, capability, limit
and price filters.

## API key and provider selection

`ApiKeyInput` distinguishes absent (`Missing`), JSON `Null` and text values:

- Absent, null, empty and whitespace-only values are anonymous.
- After trimming, ASCII case-insensitive `public`, `anonymous`, `0000000000`,
  `sk-Whatever` and `fake` are placeholders, not real credentials.
- Every other non-empty value is a custom credential. Its `Debug` output is
  redacted.

A custom credential selects the requested provider and is never forwarded to a
fallback provider. Anonymous or placeholder input selects the requested provider
only when it is anonymous-capable. For a catalog provider that means empty
`env`, an explicit `AuthConfig::public_providers` entry, or a custom override
with `anonymous` set or an explicitly empty `env`. A custom `env` that is `None`
inherits the catalog provider's environment variable names when overriding one,
so a paid provider does not become anonymous by omitting `env`; for a standalone
custom provider it means no known credential requirement. Otherwise fallback
candidates are tried in order: explicit public providers, catalog providers with
empty `env`, then anonymous custom providers. No match returns
`SelectionError::NoAnonymousProvider`.

`AuthConfig::custom_providers` supplies caller-owned provider and model
overrides, including base URLs. The library keeps them only in memory; the
settings and credential owners remain responsible for any persisted user
configuration or real secret. When no cached index is readable, a configured
credentialed custom provider can still be selected directly; without catalog
data an override whose `env` is `None` is not assumed anonymous. Invalid
requested identifiers return `SelectionError::InvalidProviderId` before lookup.

## Desktop integration

`DesktopAiServer::bind` uses the current `DownloadOptions` network so catalog
requests follow the user's DNS/source preferences. Each refresh call applies the
`DownloadOptions` it receives before running, so later settings changes reach
the next request without rebinding. The Debug panel performs cache scanning and
refreshes on a background executor through the desktop runtime, masks API key
input, clears it after preview, and clears stale model results when the index
changes.

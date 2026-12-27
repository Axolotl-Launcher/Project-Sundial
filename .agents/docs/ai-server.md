<!-- SPDX-FileCopyrightText: 2026 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->

# AI server catalog

`axlauncher_ai_server` is the runtime catalog foundation for models.dev v2
metadata and cache handling. It does not issue inference requests, expose a
local HTTP server or bundle a metadata snapshot.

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
`ServerStatus`. No downloaded catalog data is committed.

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
in flight. Cache status verifies provider shards before counting them, and
cached model counts come from the stored artifact. Refresh calls for the same
index or provider coalesce while in flight, and `refresh_all` bounds provider
fetches to eight concurrent requests while reporting per-provider failures.
Queries expose provider/model metadata plus type, modality, capability, limit
and price filters.

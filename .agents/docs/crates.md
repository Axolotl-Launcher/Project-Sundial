<!-- SPDX-FileCopyrightText: 2026 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->

# Crate ownership and resource access

Use this contract when adding a dependency, an I/O operation or a public API.
The access rules apply to production code. Tests may create fixtures, inject
doubles and instantiate concrete providers to verify their SPI contracts.

## Resource owners

| Resource | Direct access belongs to | Entry point for callers |
| --- | --- | --- |
| HTTP and DNS | `network` owns HTTP clients, DNS routing, the OAuth loopback listener and transport error classification. | Inject `network_spi::Network` for metadata and transfers or `network_spi::auth::AuthNetwork` for credential-bearing exchanges. Core's `DesktopModrinth` calls the catalog client in `content_catalog`, which owns Network's bounded metadata client and reads HTTP rate-limit headers. The AI model catalog reads models.dev v2 through an injected `Network`. |
| Launcher data paths and atomic writes | `storage` resolves Installed, Portable and Isolated roots, and owns `DataDir`, `GameDir`, `launcher_executable` and `write_atomic`. | Use the [filesystem policy](filesystem-paths.md) and the storage path APIs rather than discovering or constructing managed locations. Use `write_atomic` for owned documents. |
| Minecraft players, external connections and system credentials | `accounts` owns user records, authentication and session refresh. `storage` owns user paths, file locks, legacy binding evidence and platform credentials. | Use `core::desktop::accounts::DesktopAccounts`. Public snapshots identify saved records separately from game UUIDs and omit credential references. |
| Settings, locations, instance manifests and local resources | `state` owns settings, `locations.json`, `.axlprofile` creation and discovery, install status, runtime selections and local resource listing. State owns the file rules for enabling, disabling, removing and replacing individual mods under a storage writer lock. State checks Axolotl profile identity and the Minecraft instances crate checks native instance identity. | Use the injected `SettingsClient` from `core::desktop::settings` for asynchronous settings commands, including workspace and Minecraft-root registration. The scheduler finalizer validates root changes inside the `locations.json` writer lock. Desktop callers use `core::desktop::installation::InstallRequest` for new instances, `core::desktop::instances` for removal, `core::desktop::instance_settings` for heap and name edits, and `core::desktop::java` for per-instance Java preferences. Core sequences the owning State writes and observes successful commits. Use `profile::discover` for instance discovery and `profile::scan_resources` or `profile::scan_kind` for local entries with modification times when available. Use `profile::toggle_state` for suffix-derived state and the corresponding path. Use `profile::mark_installed` or `profile::mark_failed` for install outcomes. Standalone tools can use State directly. |
| Private Java Edition rooms | `multiplayer` validates invites, associates a world with a launch and manages Terracotta. Network owns discovery, probes, status and guest authorization. Launch checks socket ownership and contains helpers. Accounts alone configures a SakuraFrp tunnel and injects its service key. | Use `core::desktop::rooms` for a single cancellable attempt. Events carry only generation, attempt, phase and failure. Fetch private details from the current snapshot. |
| File downloads | `download_engine` schedules connections and ranges, manages shared bandwidth and buffers, tries alternate sources and verifies files before promotion. | Network owns origin health, mirror selection and redirect checks. Inject `download_spi::FileDownloader`. The desktop client uses Core's download workers through the [download task control plane](downloads.md); the standalone converter explicitly injects `download_engine::Direct`. |
| Installation files and asset indexes | `install` plans missing files, exposes the game catalog and local readiness, and prepares the pinned third-party authentication agent. `install_runtime` performs game-file preparation, loader placement and managed Java provisioning. It acquires loader installers and Java objects through the injected `FileDownloader`. | Desktop callers use `desktop::installation`; the standalone converter injects its `Network` and `FileDownloader` directly into `install_runtime` under the storage lock. `auth_agent::prepare` remains on the host. |
| Embedded service libraries and processes | `worker` owns native loading, process and request lifetimes, and the local wire protocol. `storage` owns the scratch layout. | Host shells embed the worker artifacts and dispatch worker mode before GPUI. Desktop clients share the same process manager and never link to the implementations. |
| Schematic documents | `schematic` decodes bounded readers, owns in-memory edits, transforms and material lists, and exports bytes. | Desktop callers use `core::desktop::schematic`. Core opens sources and saves exports through Storage. State owns recent files. |
| Seed map queries and world interpretation | `seed_map` owns Java seed and version rules, structure assets and loot interpretation, and Minecraft world import. The worker host runs Cubiomes in its embedded process. State owns the seed history document. | Desktop callers use `core::desktop::seed_map` for queries and `core::desktop::seed_history` for history. Both use the resolved data root. The seed map owner uses the worker and storage APIs directly. |
| Public Modrinth API | `content_catalog::modrinth` owns the fixed public routes and typed response decoding. The shared operations and value types live in `spi::modrinth`. | Use `core::desktop::discovery` for catalog lookups and `core::desktop::content` for instance content. Core's `DesktopModrinth` forwards validated operations to the in-process catalog and honors its cooldown. |
| CurseForge catalog | `content_catalog::curseforge` owns the fixed API routes, query validation and batch policy. `network::auth` sends bounded authenticated requests. | Use `core::desktop::curseforge::DesktopCurseForge` for project and file metadata. The desktop adapter supplies the modpack planner's `ModpackCatalog` port through the same public lookup methods. |
| AI model catalog and provider selection | `ai_server` owns the models.dev v2 index and provider schemas, validated runtime sync, content-addressed cache manifest under `DataPath::AiServer`, provider/model queries, and API key/provider fallback policy. It uses `network_spi::Network` and `storage`; it does not issue inference requests or persist API keys. | Use `core::desktop::ai_server::DesktopAiServer` for status, refresh, catalog queries and provider selection. The frontend Debug page exposes the same operations through the facade. See [AI server catalog](ai-server.md). |
| Instance content cache and local file identification | `content_index` owns the inventory cache format, synchronization planning and file hashing for instance content. `mod_metadata` supplies pure SHA-1, SHA-512 and CurseForge-compatible MurmurHash2 functions, and reads loader manifests from caller-provided JAR bytes. | Core uses `state::profile::scan_kind` for inventory and the index for file synchronization. `instance_content` uses the index for hashes and cached metadata. The desktop instance supplies the cache location. `content_index` uses `storage` for atomic publication and `mod_metadata` for digest algorithms. The desktop workflow rechecks the owning instance under the content writer lock before saving the index. Crash analysis reads selected local mod manifests through `mod_metadata`. |
| Instance content workflows | `instance_content` owns identification, update candidate and author rules, the content read model, resolution batching and version planning. It accesses catalogs and icons through injected ports. | Core's event-scoped content service supplies the ports over `DesktopModrinth`, `DesktopCurseForge` and `content_catalog::images`, runs remote work on a dedicated thread, sequences State inventory and writes, and publishes lifecycle events. |
| CurseForge application secret | `core::secrets` resolves the launcher's `.env*`, process environment and optional build-time default. | Application wiring injects a typed key into the catalog for requests to `api.curseforge.com`. File downloads use public CDNs and may use the digest-gated MCIM route. The key never goes to mirrors. Use `storage::sanitize_child_environment` for subprocess commands so they cannot inherit the runtime key. |
| Mod loader metadata services | `loader` lists versions and resolves profiles or installer locations through an injected `Network`. It reads downloaded installer bytes. | `loader::provider` supplies the `ModLoader` implementation. `install_runtime` downloads installers using their published SHA-1 when available and places the resulting profile. |
| Minecraft version naming | `mc_version` classifies Mojang catalog entries and matches the Maven versions published for each Forge or NeoForge game line. It has no I/O. | Call `core::mc_version::classify_java` for catalog classification. The loader uses `MavenTarget` for listings and pinned Maven coordinates. `is_path_safe_version` validates pins used in profile URLs. Standalone tools may explicitly wrap `BuiltinJavaVersionParser` with the SPI fallback; the launcher installs no fallback parser. |
| Native Minecraft instances | `minecraft_instances` validates registered roots, reads instances in the version tree, identifies games and loaders, and owns staged publication, native folder edits, content locations and the sidecar schema. State stores root registrations. | Core combines native discovery with State's profiles through `desktop::instance_model`. Desktop services dispatch native installation, edits and content access to the owning crate. The instances crate uses Storage for paths, Launch for version documents and inheritance, and the Maven rules in `mc_version` for Forge and NeoForge identification. |
| Game windows | `game_window` owns enumeration and close requests for game-owned top-level windows. | Call through the launch watchdog. |
| Game version documents, classpath, JARs and natives | `launch` reads version files and JARs, evaluates launch rules and extracts natives. | Use `flow::launch` for prepared installations. Installation planning reuses `version::Version`, the library model and `rules::Target` to decide what to download. |
| Run diagnostics and exported bundles | `crash_analysis` parses bounded run evidence, matches attributed rules, and redacts diagnostic text. `launch` collects only the current run's artifacts and writes ZIP bundles. `core::desktop::diagnostics` retains recent reports and exports them. | Use Core's desktop diagnostics facade. Analysis runs on the launch worker after an abnormal termination. |
| Log sharing service | `log_share` owns fixed LogShare routes, request validation and response decoding. `network::auth` sends the requests. | Call through `core::desktop::log_share`, which prepares redacted previews and holds upload history in memory for the current session. |
| Installation processors | `install_runtime` starts and waits for Java processors in a `launch::contained::ContainedChild`, which stops the whole process tree on exit, cancellation or drop. | Core holds the storage-owned game and workspace locks for the whole in-process installation, so no processor tree or download outlives them. Storage records unfinished processor passes per resolved version; local launch readiness rejects them. |
| Java runtimes and game processes | `java_discovery` enumerates system-wide candidates from storage's roots and registry results. `launch` validates paths, selects Java and provides `ProcessLauncher`. `state` owns the Java catalog. | Use `core::desktop::java` to list or discover runtimes. Resolve a runtime through `Java::executable`. Pass the prepared `LaunchCommand` to `Launcher::launch`. |
| Event output | Core's desktop lifecycle implements the `spi::Telemetry` event sink. | Recording remains behind `Telemetry::record(Event)`. Command metrics belong to `observability`. |
| Structured logs, spans, metrics, hooks and file logging | `observability` owns the shared vocabulary, secret-redaction wrappers, process-local metric registry and the thin file-logging engine: a bounded writer thread, functional-module routing, local-date file slicing, capability-handle filesystem access and a retention cleaner. | Use `axlauncher_observability` directly. Network and worker crates may record the same metrics; event dispatch still belongs to `event` and Core. The file sink and cleaner accept a caller-supplied `&Path`/`PathBuf` log root, so **there is no `axlauncher_observability -> axlauncher_storage_layout` dependency edge**; callers pass `DataPath::Logs`. |
| In-process lifecycle dispatch | `event` owns typed envelopes, scoped queues, runtime callbacks and dispatch diagnostics. Core owns the desktop event context and is the only production publisher. | Use `core::desktop::events` for application composition and `core::event` for scoped registrations. There is no compile-time registration inventory. Core's `spi::Telemetry` adapter remains the output sink. |
| Scheduler library family | `axlauncher_scheduler` owns the frontend-facing `FrontendScheduler`, `Reply`, `UiKey` and `SchedulerError`; `axlauncher_scheduler_backend` owns the backend `BackendScheduler`, lanes, `Pipeline`, `Command`, `Handler` and `Finalizer`. Both are pure libraries at `shared/scheduler` and `shared/scheduler-backend`. | Use the frontend package from UI code and the backend package from `axlauncher_core`. The frontend package exposes no backend type, so a UI build cannot name a queue, handler, finalizer or pipeline. Neither package owns state or publishes events. Use a `Pipeline` only for staged commands with real preparation (content operations, modpacks, settings). An instance tree edit or Java catalog change uses `DesktopEvents::commit` to hold its scope lane until the blocking write and reserved terminal delivery finish. Read-only queries can time out or stop when their reply is dropped. |
| Desktop UI and startup environment | `ui` directly depends on gpui-kit. `frontend` wires the window, displays the active paths, and owns panel-scoped event subscriptions. | Frontend code imports components through `axlauncher_ui`, calls system APIs through `core`, and keeps each panel's event handles in its `PanelSubscriptions` owner. |
| Selected modpack archives | `modpack` reads the user-selected archive and interprets the manifest and payload, including portable MultiMC instance exports with standard game components, and writes a Modrinth or CurseForge archive from already classified files. | Use `core::desktop::modpacks::ModpackClient` for asynchronous inspection, installation, resume and export. Core plans with a catalog capability, acquires and verifies files in private staging, and promotes a workspace profile or native Minecraft version through the owning API during pipeline finalization. |

Frontend code must use `core::desktop` for storage operations. Each layout's
owner handles its own instance discovery and manifest access.

Storage owns workspace relocation, including copying, verification, publication
and removal of the old tree. State persists the active workspace and pending
change in `locations.json`. Core orchestrates the move or switch before
instance discovery and coordinates Java path updates and cleanup. The frontend
displays settings status, progress and recovery actions through Core's desktop
APIs.

For event payloads and logging boundaries, see [desktop lifecycle and domain
observations](#desktop-lifecycle-and-domain-observations) and the
[event diagnostics contract](../../backend/event/README.md#diagnostic-data).

Use `core::desktop` for the workflows that span several owners: profile version
catalogs, game installation and launch. It wires providers, applies settings,
and sequences the owner calls, but does not implement loader protocols, file
preparation, profile writes, or process execution. GPUI workers and channels,
progress redraw throttling, and view state stay in `frontend`.

New instances are published after game installation succeeds. A launch checks
local readiness before spawning and reuses the desktop installation service to
prepare missing files in the owning game tree.

State persists the Java catalog in `settings/javas.json`, with per-major
preferences and machine-local preferences keyed by portable profile ID. Managed
Java runtimes live at `<workspace>/meta/runtimes`. Portable startup rebases moved
paths after verifying the runtime major version. Launch and installation check the
listed executables before use. Core scans for Java on a blocking thread when the
user requests discovery or the saved list is empty at startup. It merges the
candidate paths with configured and managed candidates through `SystemJava`. Listed
entries have the same operations regardless of how they were added. Storage
resolves discovery roots, Windows registry locations and the catalog paths.
Installation registers the specific runtime it provisions for Minecraft. Every
managed-runtime selection requires its completion record. Installers wait
asynchronously for the per-runtime writer lock and withdraw a damaged runtime's
record before repairing it.

Adding the first runtimes for a major or removing its preferred entry selects
and saves a preference. The selection favors host architecture, then standalone
or launcher-managed runtimes over runtimes declared by an enclosing application's
`product-info.json`. It compares releases and builds within each priority group.
Launch can fall back to another available listed runtime without changing the
saved preference.

On Windows, exploratory discovery follows PCL-CE's bounded breadth-first
search from fixed drives, Program Files and user directories. Registry and
Minecraft runtime locations supply additional candidates. Windows executable
lookup covers the working directory and PATH without starting a subprocess.
Automatic discovery excludes `WpSystem` and PCL-CE's excluded directories
before or after resolving a path. Explicit registrations retain their own
validation.

## Download protocol behavior

### TLS trust

Outbound HTTPS clients load the installed native roots once through
`rustls-native-certs` and verify certificates with rustls WebPKI using only
those roots. They do not run the platform chain builder's online revocation
retrieval, so validation cannot block a runtime poller or delay cancellation.
Handshake probes use the same trust anchors.

### Admission and limits

Core submits desktop file jobs to the shared engine. `DownloadPurpose` selects
the admission lane. Loader installers, pack archives and individual content
files have priority. When both other lanes have waiters, regular downloads
and pack files alternate. Diagnostics use the regular lane.

The default ceiling is 256 requests. The shared window starts at 32.
During slow start, assets, content batches on high-capacity hosts and
files eligible for more than 32 requests can raise it to 64. When saturated,
an error-free batch can double the window after half a window of tiny
completions in one interval. Always observe the configured ceiling.
Count completed files for batches dominated by tiny files and bytes
otherwise. Evaluate once a second, or after 250 ms and at least 32 tiny
completions during asset slow start. Remember saturation
between evaluations. A busy error-free window can trial more slots even
at a steady rate. Revert gains below 5% and hold for five seconds.
Isolated asset errors go to the origin circuit while work continues.
Failures across origins or a loss of progress can reduce the global window.
A speed limit freezes the window at one slot per 256 KiB/s, bounded to 4–64
and capped by the configured ceiling. All file bodies share the bandwidth
bucket. A cap disables preconnect, speculative requests and throughput
learning.

Network supplies host identity and capacity separately. The official asset
CDN and recognized Modrinth and CurseForge content CDNs allow up to 256
requests for assets, pack files and content batches. Individual jobs and
other Mojang hosts allow up to 64. Other hosts, BMCLAPI and Aliyun allow
16 each. MCIM allows four.
HTTP/2 streams count separately even when they share a connection.
The engine acquires a file share when applicable, then origin, host, asset
and global capacity in that order. Minecraft assets also share a 256-request
quota. No connection slot is held during retry delays or rescue parking.

Files, ranges and backup requests share an opening window by origin.
Start with five requests, or six for a known file below 4 MiB. For a
large transfer, five successful responses with bodies still open allow
one more probe. Six live successes allow nine requests. From nine on,
admit at most four probes beyond the live count and test just one slot
beyond each power of two before crossing it. Once a large HTTP/1.1
transfer has a window of nine, keep at most four probes waiting for
headers even if other bodies finish and free slots. A full window of
successes can add four slots even when bodies have already closed.
For a short batch with at least nine slots and at most four live bodies,
a full window of successes adds eight slots. Cancellation before headers
adds no evidence. The recovery ceiling bounds each increase. Responses
at that ceiling cannot accumulate credit for a burst when it expires.
The window disappears with its last user.

When a short batch takes at least 450 ms to get its first successful
headers, pace files up to 1 MiB once the window reaches nine slots.
Allow four sends immediately after an idle period, then space them by
the smaller of 3 ms and 200 ms divided by the window width. Only the
front of the queue waits on a timer so a late wakeup cannot release a
backlog. A throttle cancels both the timer and the queue. Larger files
on the same origin skip this pacing.

Network can overlap connection setup with origin admission. If an
HTTP/1.1 request starts a handshake before admission, it uses a client
without idle pooling so a reused connection cannot bypass admission.
For large HTTP/1.1 transfers, a response already streaming during the
first 450 ms lets peers wait for admission before choosing a connection.
Peers can reuse idle connections until the window reaches nine or
the first 450 ms elapse. A multiplexed shard that has attempted a request
waits for admission before sending another stream. Track first use on
the client because a redirect can warm a different origin on the same
shard. A 429 can leave a
reusable connection in a shard that no longer counts as ready. A
rejection wakes pending requests to cancel them. Every connection
in setup already holds its applicable file, host, asset and global quotas.
The eight-second connection timeout covers setup. Response deadlines,
tiny transfer and cold probe deadlines, and the first-byte health
estimate start at send admission.

### Profiles and ranges

These are the defaults for known sizes. The per-file setting can lower any
width. An explicit HTTP/2 policy selects that protocol.

| Size | Default protocol | Maximum parallel primary requests per file |
| --- | --- | --- |
| Up to 1 MiB | Negotiated | 1 primary, whole file |
| Above 1 MiB and below 2 MiB | Negotiated on Mojang, HTTP/1.1 elsewhere | 4 |
| 2 MiB to below 4 MiB | Negotiated on Mojang, HTTP/1.1 elsewhere | 8 |
| 4 MiB to below 16 MiB | HTTP/1.1 | 16 |
| 16 MiB to below 24 MiB | HTTP/1.1 | 32 |
| 24 MiB to below 32 MiB | HTTP/1.1 | 48 |
| At least 32 MiB | HTTP/1.1 | 64 |

MCIM allows at most two requests per file. Below 8 MiB, widths above four
require a trusted digest, a Mojang or recognized content host and no speed
limit. Apply file, host and live connection limits before scheduling.

For a fresh, verified file of known size on Mojang or a recognized content
CDN, confirm range support with the first stripe before sending the others.
Reuse a whole response when the server ignores Range. A valid partial
response releases the other stripes as soon as its headers arrive. If
headers stall, one same-origin request can race the first stripe within
the existing hedge and request limits. On an unmeasured path, allow
1.25 seconds for the first range handshake in the endgame. Keep the
shorter probe for a cold mirror. Keep saved intervals on resume.

Sample committed bytes every 300 ms during startup. A live bandwidth
cap suspends sampling. A 4 to 8 MiB file with 16 HTTP/1.1 slots can
start with five ranges if each fits the configured minimum. Assign
seven sixteenths to the first response, three to the preconnected
peer and two to each remaining peer. Expand to at most 16 when the
measurements indicate a per-connection cap. Explicit HTTP/2 and
automatic protocol choices remain in effect.

For a verified parallel start with at least 32 full-sized slots, assign
roughly seven sixteenths of the file to the first response and half
as much to its warm peer. Start five disjoint ranges, or eight when the
first headers arrive within 450 ms. On the second sample, a late
handshake can leave unequal totals. Compare each leader with its own
previous byte count before expanding. When relying on two new TLS
records per leader, the slower one must also have received at least a
third of the faster one's bytes, allowing 1 KiB for a record boundary.
Wait for another sample if the leaders are still accelerating rapidly,
even if both pass the byte threshold. Once a cold peer delivers data,
compare peers launched together.

On the third sample, compare the last interval on the leading pair as
well. If they advance at similar rates and the next three streams are
moving together, expand before all five have similar byte counts.
A stalled pair or a burst on one connection cannot trigger this shortcut.
Once the fourth sample arrives, require the later streams to catch up.
A few TLS records arriving together on an upstream bottleneck can
otherwise look like a per-connection limit.

After two seconds, two comparable leaders and two advancing cold peers
can compensate for a delayed TLS record. If neither leader has reached
1.5 MiB and the group would stop growing, measure the next 900 to
1,800 ms from a common baseline. If a leader reaches 1 MiB or the
decision relies on a gain above 320 KiB from that baseline, require
four of the five measured streams to make at least half the fastest
gain. Together the three cold peers must also gain at least two thirds
as many bytes as the leading pair. Allow one TLS record at each
boundary. Otherwise keep those streams intact to leave room for
acknowledgements.
If at least two cold streams had not delivered any bytes at the
baseline and a leader reaches 1 MiB, record a second baseline 600 to
900 ms later. When the first comparison fails, a gain above 320 KiB
over at least 900 ms from this later sample can still qualify under
the same peer checks. Keep the original deadline and any earlier
expansion. An uneven group with slower leaders can still reuse idle
connections.

Stop sampling when an original member finishes. Discard the baseline
when a bandwidth cap interrupts the measurement.

Give earlier groups more work as the number of admission rounds increases.
In the endgame, allow an opening or restarted group to split down to
one third of the normal minimum, subject to the endgame minimum. Warm
connections can still help with smaller pieces once the opening phase
ends. When a late start moves past the planned cut, keep the bytes
reserved for writing on the original stream. Split only the remaining
suffix, reducing its stripe count if needed to preserve the minimum.
A cut must leave every pending write inside its original range.

Other eligible fresh transfers can start with eight stripes. Estimate
sustained throughput after three samples. Probe an uncertain path at
up to 16 requests and a suspected per-stream limit at up to 32. A gain
above 25% can double the width. A gain below 5% returns to eight and
combines adjacent unstarted work. Keep saved intervals, delayed retries
and active ranges intact when combining work.

Objects up to 64 KiB with one SHA-1 and no additional verifier can use a
shared buffer and verify before staging. Mirror assets stay whole. For an
unknown length, installers, pack archives, individual content downloads and
single-file diagnostics can probe byte zero when parallelism permits. Reuse
the probe result when switching to temporary staging. Preconnect uses
an HTTPS HEAD at the origin root, without file paths, query parameters or
redirects. A successful warmup is shared per origin and protocol. Failure
and cancellation release the warmup slot. Skip the extra warmup for a
single-stream file up to 1 MiB. The initial race between different cold
origins remains available.

Weighted shares reserve capacity for other files. Range splitting targets
the segment with the most estimated time left. The normal minimum is
512 KiB, or 4 MiB for large MCIM files. Large non-MCIM transfers and
verified parallel starts with at least eight slots may reduce the
minimum to 64 KiB when the lane has no waiter and fewer than half the
window's slots are active. Measured segment speed also constrains the cut.

### Source selection and recovery

Network ranks eligible candidates by tier, circuit state, estimated response
time, throughput and failure history. Health belongs to the requested
origin even across redirects. Headers supply latency and the body outcome
settles success or failure. An open circuit blocks admission. If all
candidates are open, the earliest to recover may probe. An eligible second
metadata source can race the first after a stagger. Cold races share four
slots across metadata and file downloads.

When multiple ready file primaries have no throughput history, race their
distinct origins for up to two seconds within host and connection limits.
For files up to 1 MiB, existing latency measurements also skip the race.
Recheck the winner against current eligibility before starting the transfer.
Keep the ranked order if no connection wins, a mirror is preferred, a
circuit needs a probe, or a real transfer supplies measurements during the race.
Preconnect outcomes never count as transfer failures. For empirical routes with an
eligible alternate, limit cold original admissions to four or half the window
when smaller. A missed tiny-file deadline counts as a transport failure even
when it cancels the network timer. Report the generation from the actual
admission so late results cannot settle another circuit round.

A dispatched race loser gets a temporary ranking penalty. It contributes
no failure sample. If all cold attempts lose before a latency measurement,
one independent asset request can wait up to 1.5 seconds for headers.
An origin trips on five consecutive failures or at least 50% failures
after ten samples. For a previously responsive official asset CDN, first
restrict admission to probes and require an independent failure. Its
initial backoff is three seconds. Other origins start at 15 seconds.
Double the delay to a five-minute base with 20% jitter. Two integrity
mismatches within ten minutes use a separate ten-minute interval.

Only the head of the waiting asset queue watches host releases and the
earliest circuit or cooldown expiry. Reconsider unsent jobs at admission.
A ready slower primary can take work when a faster host fills up. A
recovering asset source gets one whole-object probe from pending work
without speculative competition. Keep a promoted fallback eligible until a successful probe restores normal
selection. Keep the network maximum of two concurrent official probes
and one per mirror across routes.

In automatic mode, Minecraft and loader sources can compete with approved
mirrors for verified downloads. Files and metadata without verification
stay on official sources in this mode. Modrinth and CurseForge file requests prefer
official CDNs. MCIM requires an approved path and a trusted SHA-1 or SHA-512
under every preference. It remains a fallback until eligible transport or
server failure, a slow transfer hedge or an official circuit opening. Official-only
disables the mirror. Mirror preference changes ranking without relaxing
verification, redirect checks or quotas. Catalog credentials never go to
mirrors. CurseForge edge range 404s may trigger a separate redirect lookup.
A mirror cannot redirect through an open circuit.

A body without progress for 1.25 seconds, or 750 ms in the endgame,
can trigger a hedge. After one second, a rate below 32 KiB/s with more than
128 KiB outstanding can also qualify. With at least four live rate samples
in the same group, require the transfer to fall below a quarter of the
median rate, or half in the endgame. The median includes up to four bodies
of at least 256 KiB completed in the last three seconds so that fast peers
remain visible after they finish. This relative threshold also replaces
the 16 KiB/s floor for sustained slowdowns. Latency and throughput inform
ranking without disqualifying a ready peer. Slow transfers prefer a
different ready primary before a fallback. A non-cold whole-file hedge
may duplicate the original when no alternative is ready. For tiny content
and pack batches, defer same-origin duplicates while another request
is active or the transfer had to queue for origin capacity. Give a
single-source range moving at 32 KiB/s at least 1.5 seconds to warm up.
A fast prefix can conceal a sustained slowdown above 64 KiB/s. Once the
queue drains, require two slow samples, at least 512 KiB received, a
fourfold drop from the average, over three seconds of work remaining
and evidence of a faster peer. Community mirrors never receive
same-origin duplicates. Whole files allow one active hedge and two in
total. Trusted ranges can use four attempts, with up to four more when
a wide transfer has no gaps queued and at most four ranges left.
The engine permits eight hedges at once, including at most two targeting
MCIM and eight targeting BMCLAPI. Whole-file copies have separate progress
and staging. Only a verified winner can commit. A replacement for a
moving range must catch up
before taking over its unwritten suffix. Include in-flight writes when
racing a final buffer and skip any overlap after draining those writes.
See [range verification and resume](downloads.md#resuming-a-file).

Each source has three recoveries. Writing 1 MiB between recoveries refreshes
that allowance. Each source has 12 requests per file, including probes,
hedges and retries. Reserve the last request for rescue. A verified file
with at least eight slots gets additional requests for fresh ranges
starting after byte zero on the first eligible source. Their number is
bounded by the file width minus one. A throttle can restore split slots
for cancelled siblings, keeping at most the original allowance available.
The restoration limit halves after each wave until it reaches zero.
Throttling cannot replenish the ordinary retry budget.
Changing sources does not grant more split slots. On a replacement
source, limit the initial range plan to the ordinary request budget
and keep two requests for recovery. Charge one ordinary recovery per
interrupted wave. Join adjacent unstarted ranges and restored siblings
without crossing completed bytes or retry delays. If this leaves a
single suspended range, keep the recovery charge on its prefix and use
restored split slots for the unwritten suffix. Keep ordinary body
retries separate. Distribute the longest gaps first, using the origin ceiling
when calculating how much work to give each connection. Keep the
file width low enough to recover its siblings after another rejection.
Do not shorten active ranges during recovery or send same-origin range
backups for this interrupted file, even after the shared ceiling expires.
A cancelled response may still count toward the server's concurrency limit.

HTTP 429 cools down the submitted origin across jobs, using local backoff
when no usable hint exists. HTTP 503 does so when it includes `Retry-After`.
For the first 429 during opening, use the peak number of simultaneous
successful responses, capped below the rejected concurrency and with a
floor of one. For short files, also count successful requests sent
before the first successful headers. Their bodies can finish before
the next headers arrive. Later serial completions do not raise that
estimate. For concurrent opening probes, wait at least 500 ms for
late headers. Allow a full second if successful headers have already
arrived, so the origin can release cancelled streams. Always respect a
longer server delay. A single-source segmented transfer can observe late
headers for half the remaining cooldown, up to 600 ms. Other rejection waves
halve the applicable concurrency and round down to a power of two, with
a floor of one. Reduce the limit only once per wave. Keep the ceiling
for 30 seconds after cooldown and wake queued requests at expiry.
A large request that waited past expiry releases its host lease and
rejoins normal origin admission. Short batches keep their shared send
window throughout recovery.
For negotiated and HTTP/2 transfers, prefer pools with successful
responses on this origin during the same window. A server may still
count an idle connection and refuse a new one. Other origins keep
rotating through all pools. Ready alternatives can proceed during cooldown. After transient
exhaustion, the engine waits for the lane to drain or ten seconds,
refreshes candidates and allows one rescue round
with a new 30-second scheduled-wait budget. A second transient exhaustion
produces `DownloadFailure::Unavailable`. For pack files, a 403 or 404
from one replica leaves other transient failures eligible for rescue. Keep
the rejecting replica retired for the rest of the engine attempt.

### Name resolution

The `use_doh` setting, on by default, selects name resolution. The host applies
it with the transfer limits and attaches it to each download, installation and
account request; turning it off sends every lookup to the operating
system resolver. With DoH, direct lookups race weighted upstreams, with two
active per address family. Concurrent lookups for one name share a single
query, and answers stay cached for at least 60 seconds. If neither family
resolves within the DoH budget, the operating system resolves the name. Single-label hosts and local DNS suffixes use the system
resolver directly. Applications can supply more suffixes through `DohConfig`.
The transport handles IP literals and proxy requests without a DNS-over-HTTPS
lookup for the destination.

For direct file downloads from the official CurseForge and Modrinth CDNs,
the file client also queries system DNS so a local proxy can route by domain.
It collects unique IPv4 and IPv6 answers from the system and all configured
DoH providers within a bounded window. Concurrent transfers share the result.
The first verified TLS handshake determines the initial preference. New
connections use observed body throughput and occasionally try an unmeasured
address with a real request. The probes send no HTTP requests. A bandwidth
cap disables speculative handshakes and learning. Metadata, account requests
and room probes keep their own resolution policies.

Modpack icons and covers follow the launcher's DNS setting. Their separate
connection pools keep a DNS setting change effective on the next request.
Only HTTPS URLs on the approved provider CDNs are eligible, including on
redirects. Check all DNS answers for public addresses before connecting,
including system answers returned when DoH is unavailable.

Project description images use the system resolver so their external hosts follow
the user's network routing. Their desktop service shares an HTTP connection pool
and runtime, with up to eight active requests and a 15-second deadline covering
queueing and transfer.

## Workspace inventory

| Cargo package | Source | Owns |
| --- | --- | --- |
| `axlauncher_domain` | [domain](../../backend/contracts/domain/src/lib.rs) | Shared resource types, pack identities and validation rules. Keep these free of I/O. |
| `axlauncher_spi` | [spi](../../backend/contracts/spi/src/lib.rs) | Launcher provider contracts for credentials, catalogs, loaders, version naming, Java, process launch and telemetry. |
| `axlauncher_install_marker` | [install_marker](../../backend/contracts/install_marker/src/lib.rs) | The `.axolotl-install.json` wire contract shared with the Axolotl installer: the document and its schema version, the 4096-byte read cap, the macOS bundle path rule, the channel and installer-kind token rules, and the Linux launcher-executable rule. The installer uses the contract independently of desktop startup and owns publication. |
| `axlauncher_network_spi` | [network SPI](../../backend/contracts/network_spi/src/lib.rs) | Buffered network requests, incremental HTTP transfers and authenticated HTTP exchanges. This crate has no workspace dependencies. |
| `axlauncher_download_spi` | [download SPI](../../backend/contracts/download_spi/src/lib.rs) | Integrity-checked file and batch downloads. Uses network SPI for the transfer protocol. |
| `axlauncher_content_index` | [content_index](../../backend/owners/content/content_index/src/lib.rs) | Per-instance file cache, streaming hashes and the shared SQLite cache for remote content metadata. |
| `axlauncher_content_names` | [content_names](../../backend/owners/content/content_names/src/lib.rs) | Bilingual names and one-to-one project pairs in a read-only bundled SQLite index. |
| `axlauncher_instance_content` | [instance_content](../../backend/owners/content/instance_content/src/lib.rs) | Instance content identification, update checks and read models over the content index and injected catalogs. |
| `axlauncher_content_catalog` | [content_catalog](../../backend/owners/content/catalog/src/lib.rs) | Remote Modrinth and CurseForge lookups using Network transport and shared SPI types. Core wires the CurseForge client and the anonymous Modrinth client. |
| `axlauncher_ai_server` | [ai_server](../../backend/owners/content/ai_server/src/lib.rs) | Runtime models.dev v2 catalog sync, validated cache status, provider/model queries and filtering, API key classification and provider fallback policy. It owns no HTTP transport and makes no inference requests. See the [catalog contract](ai-server.md). |
| `axlauncher_loader` | [loader](../../backend/owners/installation/loader/src/lib.rs) | `ModLoader` providers that list versions and resolve profiles, currently Fabric, Legacy Fabric, Quilt, Forge and NeoForge. |
| `axlauncher_mc_version` | [mc_version](../../backend/owners/minecraft/version/src/lib.rs) | Pure version classification, build matching and ordering. It does not read foreign launcher data or decide how to install or launch a version. |
| `axlauncher_minecraft_instances` | [instances](../../backend/owners/minecraft/instances/src/lib.rs) | Native root validation, discovery and Axolotl sidecars for Minecraft instances. |
| `axlauncher_mod_metadata` | [mod_metadata](../../backend/owners/content/mod_metadata/src/lib.rs) | Mod loader types and pure processing of local mod bytes, including file digests, fingerprints and manifest parsing. Game launch rules belong to launch. |
| `axlauncher_crash_analysis` | [crash_analysis](../../backend/owners/crash_analysis/src/lib.rs) | Bounded parsing, local crash rules, evidence resolution and diagnostic redaction with no I/O. |
| `axlauncher_log_share` | [log_share](../../backend/owners/log_share/src/lib.rs) | Validated LogShare request and response models over the authenticated network SPI. |
| `axlauncher_observability` | [observability](../../backend/owners/observability/src/lib.rs) | Structured logs, trace context and spans, counters/gauges/histograms, secret redaction, lifecycle hooks and the process-local file sink plus retention cleaner for caller-supplied log roots. Low-level systems may use it without taking ownership of another resource. Core's desktop lifecycle adapts diagnostic records to `spi::Telemetry`. |
| `axlauncher_event` | [event](../../backend/event/src/lib.rs) | In-process lifecycle dispatch with runtime-only scoped registration and no workspace dependencies. Application composition belongs to Core. |
| `axlauncher_network` | [network](../../backend/owners/network/src/lib.rs) | HTTP transport, retry classification and the shared download digest check. |
| `axlauncher_storage` | [storage](../../backend/owners/storage/src/lib.rs) | Public storage entry point, filesystem primitives, platform credentials and host discovery. Document owners define schemas. |
| `axlauncher_storage_layout` | [layout](../../backend/owners/storage/layout/src/lib.rs) | Storage-private implementation of directories, managed file locations and locks. Only storage may depend on it. |
| `axlauncher_state` | [state](../../backend/owners/state/src/lib.rs) | Launcher settings, instance manifests and local resource state. |
| `axlauncher_multiplayer` | [multiplayer](../../backend/owners/minecraft/multiplayer/src/lib.rs) | World verification, guest sessions, node selection and invitation parsing. |
| `axlauncher_accounts` | [accounts](../../backend/owners/minecraft/accounts/src/lib.rs) | The account document, authentication and credential lifecycle. |
| `axlauncher_download_engine` | [download_engine](../../backend/owners/download_engine/src/lib.rs) | Execution and progress reporting for file downloads. |
| `axlauncher_java_discovery` | [java_discovery](../../backend/owners/java_discovery/src/lib.rs) | Read-only system Java candidate enumeration that Core runs on a blocking thread. |
| `axlauncher_worker` | [worker](../../backend/workers/host/src/lib.rs) | Verified native loading, request framing, and shared process lifetime. |
| `axlauncher_schematic` | [schematic](../../backend/owners/lab/schematic/src/lib.rs) | Litematic and Sponge document sessions for the workshop. No filesystem access. |
| `axlauncher_seed_map` | [seed_map](../../backend/owners/lab/seed_map/src/lib.rs) | Java Edition seed map queries over the embedded worker, structure interpretation, and Minecraft world import. Core binds these operations to the desktop data root for Lab and Quick Play. |
| `axlauncher_install` | [install](../../backend/owners/installation/install/src/lib.rs) | Game catalogs, shared install models, file plans, local readiness and authentication agent preparation. |
| `axlauncher_install_runtime` | [installation](../../backend/owners/installation/install_runtime/src/lib.rs) | Game file preparation, loader installer download and placement, Java provisioning and processor execution. Core runs `session::install` in process with its stage downloader; the crate does not link the download engine. |
| `axlauncher_game_window` | [game_window](../../backend/owners/game_window/src/lib.rs) | Native game-window enumeration and close requests used by launch. |
| `axlauncher_launch` | [launch](../../backend/owners/launch/src/lib.rs) | Building and executing a command from prepared files. JAR extraction uses the crate-local `NativeReader` interface. |
| `axlauncher_core` | [core](../../backend/core/src/lib.rs) | Typed desktop facades and the host bootstrap port. Delegates operations to owners without re-exporting their crates. |
| `axlauncher_host` | [host](../../host/entry/src/lib.rs) | Process bootstrap for platform shells; starts Core and the frontend and takes embedded worker images directly from `axlauncher_worker`. |
| `axlauncher_render` | [render](../../frontend/render/src/lib.rs) | Shared GPU device, offscreen targets and retained meshes. The frontend and Lab own scene data, scheduling and GPUI presentation. |
| `axlauncher_ui` | [ui](../../frontend/ui/src/lib.rs) | Palette, theme installation, shared interface locale and file picker, and component re-exports. |
| `axlauncher_content_render` | [content-render](../../frontend/content-render/src/lib.rs) | UI library for native Markdown and HTML rendering, with shared link and image handling. It uses `axlauncher_ui` for rendering and an injected asynchronous image transport. Callers can supply a document base URL. Each document owns up to 128 image requests, charges its 128 MiB pixel budget during decoding, and releases its image assets on destruction. The library bounds concurrent loads and decodes. HTTP access stays with `network`. |
| `axlauncher_frontend` | [frontend](../../frontend/app/src/lib.rs) | Root view, interaction state, windows and UI task lifecycle. It mounts the Lab view and passes the active data root when the route opens. |
| `axlauncher_lab` | [Lab](../../frontend/lab/src/lib.rs) | Tool selection and retained views for the seed map and schematic workshop. Both tools use Core desktop facades, shared translations and UI file pickers. |
| `axlauncher_modpack` | [modpack](../../backend/owners/modpack/src/lib.rs) | Pure readers for modpack distribution inputs, plus file selection and override planning. It uses provider contracts and pure pack types from domain. Core owns acquisition, staging and publication. |
| `axlauncher_mmc_convert` | [mmc-convert](../../tools/mmc-convert/src/main.rs) | Standalone conversion of selected MultiMC exports into native, isolated profiles. It uses the archive reader and backend owners directly, without Core, the desktop scheduler or the event bus. |
| `axlauncher_platform_windows` | [Windows](../../host/windows/src/main.rs) | Windows executable shell. Delegates to `axlauncher_host::run`. |
| `axlauncher_platform_linux` | [Linux](../../host/linux/src/main.rs) | Linux executable shell. Delegates to `axlauncher_host::run`. |
| `axlauncher_platform_macos` | [macOS](../../host/macos/src/main.rs) | macOS executable shell. Delegates to `axlauncher_host::run`. |
| `axlauncher_attributes` | [attributes](../../shared/attributes/src/lib.rs) | Zero-dependency compile-time `#[compat]` and `#[compat_scope]` proc-macro markers for tracked compatibility branches. |
| `axlauncher_i18n` | [i18n](../../shared/i18n/src/lib.rs) | Embedded desktop translation catalogs, locale-tag lookup with source-catalog and key fallback, and interpolation. It has no launcher, settings, UI or GPUI dependency, so the package can move to its own repository unchanged. The frontend maps `LauncherLanguage` to a locale tag and the UI crate applies it across windows. This is the one package whose tests live inside the crate (`src/tests.rs`) rather than under `tests/`, because a moved crate must still compile and test on its own; the move and its proof are recorded in the pull request that created it. |
| `axlauncher_policy_tests` | [tests](../../tests/tests) | Repository policies, architecture checks and cross-crate SPI contract tests. |

### Project description images

- Desktop callers use `core::desktop::content_catalog::images::project_image`. The
  gateway shares one runtime, admits up to eight concurrent HTTP requests, and
  starts a 15-second deadline at entry, including the gateway queue. Dropping
  the caller cancels outstanding work and releases its request slot.
- `network` owns the shared HTTP client, system DNS and proxy, URL and redirect
  validation, and the 8 MiB response cap. The gateway result preserves transport
  failure categories, HTTP status, and the server's minimum retry delay.
- `content-render` shares the loader across Markdown and HTML. Its eight load
  slots cover download and decode, so downloaded responses cannot build up. Time
  waiting for a load slot precedes the gateway deadline. The renderer allows
  two concurrent decodes globally and one per document. Each document owns its
  cache, up to 128 image requests, and a 128 MiB decoded pixel budget. A manual
  retry invalidates only transient failures whose minimum delay has elapsed.
  Injected transports must enforce the 8 MiB cap while receiving a response.
  The renderer checks the completed payload before decoding and charges SVG
  rasterization to the same pixel budget. SVG image references are skipped.

## Reusing and extending interfaces

1. Check the provider contracts in the inventory and the resource owner above.
   Reuse an existing port or function when it already has the required contract.
   Keep interfaces used inside a single system local, as launch does with `NativeReader`.
2. For new behavior shared across systems, define the port in the SPI crate
   for that role, implement it
   in its owning system and inject it into consumers. Shared domain values can
   be used directly. Keep one implementation of each parser, integrity check
   or atomic write operation in its owning crate.
3. Core systems normally depend only on domain and the SPI crates they use.
   Any crate that owns a compatibility branch may depend on `axlauncher_attributes` for compile-time marker macros; `axlauncher_attributes` itself has no dependencies.
   Launcher SPI and download SPI both use network SPI.
   Modpack, State and Minecraft instances share the pack values and relative-path
   validation in `axlauncher_domain::pack`.
   Instance content uses launcher SPI, download SPI and the content index, with Core supplying the desktop adapters.
   App-facing code accesses the contracts through `core`, without an edge to
   another provider implementation.
   Only Core, the scheduler backend package and the scheduler frontend package
   link to `axlauncher_event` in production, and only Core composes or
   publishes the desktop bus. Frontend
   passes its Core event context to desktop services, reserves request
   completion slots and registers scoped subscriptions; it cannot name
   `EventBus` or publish. Workers can report only their versioned typed replies
   and cannot publish into the desktop bus.
   No production crate outside Core may hold an optional bus or a second
   callback path for event-covered state.
   State and launch may depend on storage for managed paths and atomic writes. Only
   storage may depend on its internal layout crate. The account
   service uses storage and network, plus launch for contained forwarding. Core links it directly.
   Java discovery uses storage for system locations and launch for executable
   probes and validation. Core calls it directly on a blocking thread.
   Core validates heap and display name edits in process with the
   `axlauncher_domain` rules before State commits them.
   Core reaches Modrinth through `axlauncher_content_catalog`, which owns the
   Network dependency.
   Installation reuses install progress and the loader selection contract.
   Install uses the SPI for planned files, storage for installation paths
   and atomic writes, network for metadata digest verification and launch for
   the shared version model and rules. The installation runtime reuses these
   plans, chooses a loader provider and uses the shared Java selection rules
   with the caller's registered paths and preferences. The loader calls `mc_version` for
   Maven build resolution. Installation starts vanilla acquisition and loader
   resolution together. Providers validate pinned versions before putting them
   in profile or installer URLs. A published profile or installer checksum can
   resolve a pin without a listing. Installation downloads Forge and NeoForge
   installer archives through the injected downloader before asking the provider
   for a profile. It builds installer destinations under `GameDir::libraries()`
   from the provider's Maven paths. Historical Forge coordinates may supply an
   alternate artifact, which installation tries after a confirmed HTTP 404. Keep calls across these edges within the listed purposes.
4. When ownership changes, update this guide and the
   [dependency policy test](../../tests/tests/crate_boundaries.rs) together.
   The test inspects production and build dependency declarations, including
   optional, renamed and target-specific dependencies. Review standard library
   I/O and calls through permitted dependencies against the resource table.
   The [SPI contract tests](../../tests/tests/spi_contract.rs) exercise consumers
   with replaceable providers.

`unsafe_code` is denied throughout the workspace. The only exceptions are the
verified image loader,
contained processor trees and game process-tree containment in launch, and native game-window enumeration and close requests in game_window; a policy test checks each exact
file and function. The account service keeps pending profile choices and
session-only tokens in memory. Download batches queue files at a bounded width on Core's download workers. The engine admits connections and applies shared bandwidth limits.
Modrinth lookups share one in-process client and one provider cooldown.
Installation runs in process: Java registration returns the refreshed
selection before a loader retry, and the installation's own runtime lock
covers runtime writes. The host also observes every worker slot as `Spawn`, `Ready`, `Busy`,
`Idle`, `Drain`, `Reap` and `Crash`. Workers never publish desktop events; the
host maps those observations into `WorkerEvent` payloads in a worker scope.
Event payloads and diagnostics carry opaque identities, typed state and bounded
failure reasons only; no credential, token, provider URL or account secret
enters an envelope, receipt or trace.

## Desktop lifecycle and domain observations

`core::desktop::events::DesktopLifecycle` owns one bus and its runtime for
each desktop session. There is no optional or no-bus startup path and no fallback lifecycle:
`DesktopLifecycle::start` is a prerequisite, and an initialization failure is
propagated instead of opening a window without dispatch. Embedded worker mode
bypasses desktop bootstrap because it never composes a desktop bus.
Initialize worker file logging inside the loaded worker library's `serve`
boundary; do not install a second worker sink in the host bootstrap.

The system scope observes `Boot → Config → Secrets → Storage →
Accounts → ContentProviders → Ready`. Boot follows worker image configuration.
Config observes settings loading and Storage observes discovery through the
resolved paths. Recovered or read-only settings and incomplete discovery
report a partial stage. Secrets, accounts and content providers keep
their existing lazy initialization. Their startup events say `Deferred` when
available on demand. If data paths cannot be resolved, Storage reports a failure
while Accounts checks its independent user directory. Ready records the main
window's construction outcome. Stages are recorded at most once. An early
shutdown drains whichever startup events were already admitted. Shutdown is not
a startup stage; it is admitted once through `close_with`.

Each observation runs the bus's pre-hooks, handlers and post-hooks. A veto or
cancellation changes dispatch and skips handlers for that event. The view
receives committed facts through a scoped post-hook even if an advisory
handler is vetoed or fails. Its bounded channel contains typed event envelopes.
Busy state, errors and focus remain in the view that owns the command.
Each payload declares its preprocessor and postprocessor in `EventPayload`.
The preprocessor runs before scoped pre-hooks and may veto or cancel dispatch.
The postprocessor sees the final decision before scoped post-hooks, including
on veto or cancellation. Payloads that drive an existing desktop handle opt
into handle hooks. The panel inbox binds each hook's exact scope or terminal
event ID and drops its registration with the view. Processors operate on the
event and dispatch outcome without I/O. State versions and generations remain
part of the destination's update check.
Windows, Linux and macOS have no shared native quit interception point in
the current desktop shell. The bus streams failure diagnostics to Telemetry
while the app runs, independently of its recent trace. Shutdown is one ordered
sequence: stop worker intake and close event admission atomically with the
`Shutdown` event, drain admitted callbacks and outstanding reservations, flush
dispatch diagnostics, reap worker processes, flush and join the file sink, then release storage.
Workers release their storage handles and scratch directories during reaping,
and the shell drops its `DataDir` snapshots when it exits. A worker lifecycle
event is never published after intake closes. The diagnostic stream is bounded
and reports any overflow count at shutdown. Later shutdown requests do not
start a second reaper or emit a second lifecycle event. Native exit waits up to
30 seconds for the reaper. After draining admitted commands and events, the
desktop runtime shares a two-second budget between local readers and remaining
blocking tasks. When a local reader is still active at the deadline, runtime
teardown is deferred until that reader leaves, so worker reaping can proceed.
The account service stays available while canceled
room attempts reconcile their tunnel leases.

Use the desktop background runtime for disposable network reads. It rejects
new work on shutdown and cancels pending futures when the application closes
or the caller drops its task. Commands with reserved terminal events and
durable writes use their existing owner and drain path.

Instance content refreshes use opaque session scopes keyed by directory.
They publish sampled progress in the instance lane and reserve one terminal
in the system lane. A request for a running instance coalesces with its
existing ticket. Desktop shutdown cancels content work before closing event
admission. A launcher-initiated folder move or deletion holds new refreshes
until the active refresh releases its file handles.

Account and instance writes reserve an event slot and identity before the
owner mutates durable data. The reservation counts toward the existing queue
limits. A closed or saturated bus returns a typed admission error before the
write. Failed, cancelled and unchanged writes release the slot. A successful
write publishes with the reserved identity, including during a normal
shutdown. An interrupted committed delivery is logged and counted in
`event.delivery_gaps` instead of stopping the launcher; storage stays the
truth, and the instance panel rereads a root whose state version moved past
the last delivered commit. Only a finalizer that panics during reservation,
commit or publication is fatal. Lifecycle telemetry and installation progress
are best-effort.

The account service calls Core's reserved commit observer before reading its
next snapshot. The observer survives a dropped request receiver. An ordinary
snapshot read failure still returns an error after the commit has been sent.
`AccountCommitted` carries the operation and any selection change. Adding
or signing in a Minecraft account can select it,
and removing the selected account deselects it. A removal can still report
pending credential deletion through its existing notice. Reads and repeated
selections publish no commit. The Accounts view applies the request result
after `AccountRequestSettled`. Its private snapshot and error remain in the
request result. `LaunchAccountSettled` requests a fresh snapshot for the
matching active service even when launch account resolution fails.

`AccountSessionApplied::Initialized` observes the first accepted user snapshot
in the system scope. Updates carry its revision. Changing workspaces keeps the
user scope and any pending sign-in. `InstanceSessionApplied`
observes selection after the view applies it in the profile root's scope.
These selections are session state. Failed, cancelled and unchanged
selections emit no session observation. Names, paths, device-user digests,
provider URLs and credentials stay out of the domain event payloads.

Desktop instance commits carry a portable profile UUID, an opaque data root and
a monotonic revision in the profile root's scope. Core holds a per-profile-root
lock across the owning State write and event admission, so concurrent writes
publish in commit order. Manifest edits also retain the original identity and
field checks, including rollback on a failed folder move. The events distinguish
new profiles, name and folder changes, heap overrides, machine-local Java
preferences and removal. Removal records whether State recycled the folder or
permanently deleted it. Invalid, cancelled and unchanged edits publish no
instance commit.

The instance list subscribes to commits in its current profile root. Profile
writes reserve both the commit and its possible session-selection event
atomically. The view rereads authoritative discovery and discards old
revisions. It uses opaque, session-local folder identifiers to retain a
moved selection when portable UUIDs are duplicated. It also retains an
explicit selection made after a queued creation. The same subscription
handles profiles published after modpack installation. Profile settings,
Java preferences and session selection have typed paths to invalidate launch
diagnostics.
The Java panel applies its catalog request result after `JavaRequestSettled`.

Each desktop install attempt has an opaque installation scope and carries the
instance UUID when the request comes from a saved profile. Core observes
preparation, start, progress and one `InstallTerminal` outcome after the
installation session finishes and any required loader profile write completes.
The session reports progress, cancellation and Java provisioning retries via
`session::Update`. An explicit retry creates a new attempt.
Progress observations are sampled at most once per 250 ms per attempt and
identical consecutive samples are skipped. The existing progress channel gets
every original progress update. The install reserves its terminal event in the
shared system scope before starting and the view subscribes to that event
identity, so an attempt does not hold a scope lane of its own. The states name
request and retry, preparation, download transfer, loader and processor work,
verification and finalization. The profile refresh and Java panel consume the
terminal outcome through that event path; no install completion callback
reaches the view. Account and Java request
completions follow the same shared-scope, event-identity rule. The bounded
queue records telemetry overload rejections. Admitted events keep their IDs
across handler attempts. An attempt that ends without reporting an outcome
publishes one failed terminal instead of losing the result.

Finalize modpack changes under the owning root’s commit order. Keep provider
URLs and suspended staging out of events. Follow the bus rules for
[admission and delivery](../../backend/event/README.md#admission-delivery-and-shutdown).

Reserve the launch scope and terminal identity before subscribing. Publish
exactly one terminal outcome for every attempt, including failures before spawn
and dropped attempts. For a spawned process, publish after observing exit.
Launch payloads carry only the attempt identity, state and a bounded failure
reason, never a session or account credential. The post-launch account refresh
continues through `LaunchAccountSettled`; the view projects launch state from
the same typed event stream.

## Panel subscriptions

Each panel owns one `frontend::event_subscriptions::PanelSubscriptions` value.
Subscriptions are created while the panel is constructed or after its data
root scope changes, never from `render`. Rebinding to a different scope or
resetting the owner drops the previous generation before the next one starts;
dropping the panel drops every subscription and its foreground projection.
Each window takes one `DesktopEvents::for_window` handle. Its clones share a
subscriber identity so the same label in a second window has an independent
registration and drop guard. Registration labels make repeated binding
idempotent within the panel. A panel subscribes only
to the exact scope it displays, so one window or data root cannot receive
another scope's account, instance, install or launch events. A stale envelope
that was already queued is checked against the current scope before it changes
panel state. Each subscription also drains its inbox during app quit, before the
desktop bus starts draining, so a panel retained until process teardown cannot
hold a reservation open.
An active install or launch watcher is operation-scoped rather than a panel
scope binding: the root view keeps it until its terminal, so switching data
roots cannot strand the row in `Running`. The watcher drops with its panel.

No panel may trigger a second refresh or completion callback for account,
instance, install, launch or worker state that the bound event path already
covers. Committed state reaches the view through its exact-scope subscription;
a request-private result reaches its caller only after the reserved settling
event. Reaching past that path for event-covered state is a boundary violation.

The Downloads panel subscribes to `EventScope::Downloads` and rereads the
revisioned task snapshot for the title bar and the page. It samples transfer
counters while a task runs.

Repeating progress and snapshot notifications use a latest-value mailbox.
The dispatch post-hook replaces the newest sample instead of growing a queue,
so a slow panel redraws once with the newest state and never delays dispatch.
Ordered committed state keeps its bounded channel and treats overflow as a
consistency failure. Request terminals keep a separate one-slot reliable
channel, and the view consumes the latest progress sample before applying the
terminal outcome, so coalescing cannot hide completion. Loading, empty, error
and retry state stay in the panel that owns the request.
System-scope account session notifications stay ordered: replacing one root's
notification with another would lose the refresh for the panel that is
currently displayed.

## Remaining request-local surfaces

These surfaces stay request-local because they are not boundary events for
durable account, instance, install, launch or worker state:

- The sign-in stage callback in `DesktopAccounts::sign_in` carries a transient
  browser URL or device code to the panel that owns the request. It is a UI
  prompt, not committed account state; `AccountCommitted` records the account
  commit, and `AccountRequestSettled` plus `AccountSessionApplied` carry the
  view's durable facts.
- Initial settings, path, account and profile discovery loads at startup or an
  explicit reload are boundary reads. They establish the snapshot before the
  scoped subscription generation, so they are not refresh triggers for
  event-covered state.
- Pure validation, formatting, parsing and path helpers do not publish events.
  A command result that changes no durable state remains its caller's value.

Worker lifecycle observations stay host-only and use the same exact-scope
subscription mechanism when a worker surface needs them.

## Proposing a boundary change

Extend an owner's API or SPI and update its callers directly when access rights
and dependency direction stay the same. For example, adding a desktop query
and displaying its result in a panel is routine cross-crate work.

Moving ownership, allowing a forbidden dependency or weakening an access check
changes the contract. For example, letting the panel read storage directly
would change who may access the resource. Prefer the owner API when it meets
the request. If the task requires a boundary change the user has not already
authorized, name the constraint, explain the trade-off and ask once about that
decision. Continue independent work. Deliver authorized changes together with
the updated caller rules and contract tests.

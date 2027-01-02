<!-- SPDX-FileCopyrightText: 2026-2027 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->
# Special development standard

This is the repository-wide development standard for every implementation PR.
It applies to every change, not only to changes that touch a desktop service or
an observability file. This document currently has 25 checklists. All of them
apply to every implementation PR: confirm every checklist item by item, and
write `N/A: <reason>` for any item that does not apply.

For each `- [ ]` item, mark it `- [x]` when it is satisfied. When an item does
not apply to the change, still mark it `- [x]` and write `N/A: <reason>` beside
it or in the PR description. Do not delete items or leave them unconfirmed. The
PR template has one gate for each checklist; tick each gate only after you have
confirmed every item in the corresponding section.

This standard extends the existing contracts rather than replacing them.
[crates.md](crates.md) assigns observability ownership and requires event
payloads and diagnostics to carry only opaque identities, typed state and
bounded failure reasons. [configuration.md](configuration.md) defines the
parameter registry. [filesystem-paths.md](filesystem-paths.md) defines the
functional log directories. [lifecycle.md](lifecycle.md) defines the desktop
lifecycle registry and its hooks. Existing documents keep their contracts.
The Code comments and tests checklist and P-22 in
[review-lessons.md](review-lessons.md) define the program-code comment rule
enforced by `tests/tests/policy/comment_policy.rs`.

The Settings and schema checklist records the layered settings document model
and the entry points every new setting must touch. The Delivery and review
checklist records evidence, mutation verification, review boundaries, and commit
and push discipline; Product Copy and the deep-link security model live in the
UI consistency and Security boundary checklists. The Platform and shared layer
checklist records the loaded OS shell module re-export boundary and the shared
foundation used by reusable capabilities and assets. The Performance and motion
modes checklist records the performance and balanced modes, their mode-aware
API branches, and the reduced and standard motion preference linked to the
performance mode. The Failure boundary tests checklist records that every
problem met during development becomes a boundary test that prevents the same
crash or failure from returning, and that a remediation which cannot land now is
tracked instead of left as an unrecorded risk. The Yoda conditions checklist
records that comparisons keep the variable or computed expression on the left
and the constant on the right. The Language and runtime pitfalls checklist
records the lessons from mainstream languages and runtimes that keep arithmetic,
text, time, equality, recursion, and callbacks from failing at the edges. The
Database and operating-system pitfalls checklist records the lessons from
SQLite and from Windows, macOS, and Linux file systems and process APIs. The
Submodule and vendored licences checklist records that a new submodule or
vendored third-party directory is annotated in `REUSE.toml` with its upstream
copyright and licence, has a licence text in `LICENSES/`, is allowed by the
submodule hook, and passes `reuse lint` on a checkout with the submodule
populated as well as one with it empty.

## Lifecycle checklist

The desktop lifecycle is built on asynchronous subscriptions, backend/core and
frontend scope isolation, and the event bus pipeline. The registry in
[`config/lifecycle.toml`](../../config/lifecycle.toml) must describe every
existing service, so a service cannot be missed simply because no screen uses
it yet. Every service must attach its required lifecycle hooks whether or not
the feature is currently used, and no service may block a higher-level event or
the shutdown broadcast.

- [ ] I searched the existing desktop services and event domains (`backend/core/src/desktop`, `backend/core/src/desktop.rs`, `backend/core/src/desktop/events`, and `config/lifecycle.toml`) and did not miss an existing service.
- [ ] Every new or changed service or event domain is registered in `config/lifecycle.toml` as `[[service]]` before it is wired into `DesktopEvents` or `DesktopLifecycle`; pure types and stateless facades are registered as `[[excluded]]` with a concrete reason.
- [ ] All five required hook phases are attached on the real path, even when the feature is unused: `startup`, `run`, `cancel`, `shutdown`, and `terminal`.
- [ ] `startup` constructs or registers the service, `run` accepts work, `cancel` stops admission and signals cancellation, `shutdown` joins or reaps without waiting on another service, and `terminal` publishes or releases terminal events and reservations.
- [ ] Every wait in a hook is bounded by a `duration` parameter from `config/parameters.toml`; no unbounded `.await`, `join`, or `wait_while` is introduced.
- [ ] Every new wait point outside a hook (a single-flight coalesced wait, a cross-process cache lock wait, a worker or IPC wait) declares its deadline as a named `duration` parameter registered in `config/parameters.toml` and takes a typed busy or timeout fallback when the deadline expires; an unbounded `join`, `wait_while`, or `await` is registered honestly as `[[unbounded_wait]]` in `config/lifecycle.toml` with its owning service, and a blocking wait on any other primitive (a lock, a condition variable, a channel receive) must be bounded, because the registry cannot record it and an unregistered unbounded wait is never acceptable.
- [ ] A slow, stuck, or buggy service fails or times out on its own budget and never blocks a higher-level event, another service, or the shutdown broadcast. For example, a download service that cannot cancel a task must not keep the rest of the desktop waiting for its hook or prevent the shutdown broadcast from unlocking.
- [ ] Backend/core and frontend scope isolation is preserved: frontend views bind exact scopes or terminal event IDs and drop their registrations with the view, while desktop services publish typed events through the bus and do not keep desktop service state in the frontend.
- [ ] Event names have production `struct` or `enum` declarations and scopes use valid `EventScope` variants; terminal events and reservations are released on the terminal path.
- [ ] Any known missing hook or unbounded wait is recorded honestly in `config/lifecycle.toml` (`status = "gap"` or `"partial"`, and `[[unbounded_wait]]` where applicable) and explained in the PR; no unregistered service or hidden wait is added.
- [ ] New or changed tunable values (timeouts, intervals, limits, sizes, capacities, concurrency, ports, URLs, retry counts) are named constants registered in `config/parameters.toml`.
- [ ] `pnpm lifecycle:check` and `pnpm config:check` pass, and any new desktop module is covered by the registry.
- [ ] If a lifecycle gap cannot be fixed in this PR, the gap and its follow-up are stated in the PR description and tracked in the registry.

## Observability checklist

Every business function chain must carry instrumentation for logs, trace IDs,
O11y metrics, and debug diagnostics. The chain starts at the entry command or
event, continues through the service, and reaches every downstream call. Use the
existing facilities in [`backend/owners/observability`](../../backend/owners/observability)
rather than adding a second logging, tracing, or metrics vocabulary.

- [ ] Every entry command, service operation, and downstream call on the changed business chain is covered by a span: use `operation_span`, `OperationGuard`, or `instrument_result` from `axlauncher_observability` with a stable `'static` operation name. A chain that crosses a worker or event boundary continues with a span on the other side, not only at the outer entry.
- [ ] The span carries a `TraceContext` and emits `trace_id`, `span_id`, and `parent_span_id`. Start a new trace with `TraceContext::root()` only at an external entry boundary; derive nested work with `TraceContext::child()` and reuse the existing trace through service and downstream calls.
- [ ] Across events, propagate the cause's trace with `EventEnvelope::caused_by(scope, origin, payload, &cause.metadata())` (or use the event's `EventMetadata::trace`); `caused_by` keeps the correlation chain and derives a child trace. Do not call `EventEnvelope::new` for a caused event, because that starts a new trace.
- [ ] Across worker or IPC frames, pass the existing `TraceContext` in the request and response fields provided by the worker protocol; do not drop or replace it. Event and operation observers receive the same trace through `EventObservation` and `OperationObservation`; use `event_span` when rendering an event observation as a span.
- [ ] Operations finish with a bounded outcome: `OperationGuard` starts as `Outcome::Failure` so an early `?` return is not reported as success; call `success()` or `finish(Outcome::...)` on the success or cancellation path. `record_outcome` and `record_error` record an `Outcome` and a bounded `error_kind`, never an error payload.
- [ ] Every business operation updates O11y metrics through `Metrics` (global or the desktop event registry) and `axlauncher_observability::metric` constants: counters for requests, successes, failures, cancellations and rejections; histograms for operation durations; gauges for current queues or active work. Reuse existing metric names; add a stable constant to `metric.rs` for a new metric instead of an inline string, and keep label and cardinality bounded.
- [ ] `HookRegistry` and `Hook` observers are used for committed lifecycle or event boundaries when a boundary needs pluggable observation. Hooks are fast, do not publish into the event bus from a dispatch callback, and their failures are isolated and counted; register hooks during startup and drop their handles with the service.
- [ ] Structured logs use `tracing` spans and events on every important boundary: `info` for lifecycle and outcome facts, `warn` or `error` for actionable failures, and `debug` for diagnostics. Include the operation name, trace ID, bounded outcome or error kind, and opaque IDs; avoid per-item hot-loop chatter and unbounded field cardinality.
- [ ] Log records stay on existing crate and module targets so `log_modules::route_module` and `KNOWN_LOG_MODULES` route them into a known functional directory (`accounts`, `app`, `content`, `downloads`, `event`, `install`, `java`, `launch`, `network`, `storage`, `ui`, `worker`). Do not create log directories directly or add a parallel logging sink; workers initialize logging at the worker `serve` boundary as documented in [crates.md](crates.md).
- [ ] No log, span, metric, or hook observation contains credentials, tokens, cookies, passwords, authorization headers, user info, query strings, fragments, or raw URLs. Use `Secret<T>` for owned secrets, `redact(...)` for borrowed text, and `UrlSummary` or `redact_url(...)` for URLs; these render `[REDACTED]` or only scheme, host, and port.
- [ ] Event payloads, diagnostics, envelopes, receipts, and traces remain credential-free and carry only opaque identities, typed state, and bounded failure reasons, as required by [crates.md](crates.md). Do not put URLs, tokens, or account secrets in span fields, metric names, or hook observations.
- [ ] Instrumentation never blocks business work: metrics use atomic counters, gauges, and histograms with bounded registries; hooks are panic-isolated; logs use the bounded file-sink queue. Do not await logging, metrics, hooks, or file I/O on the business path, and do not add unbounded queues or locks around instrumentation.
- [ ] Debug diagnostics let a reviewer follow one operation end to end: include the operation name, trace ID, bounded outcome, relevant opaque IDs, and a redacted target summary; prefer structured fields over free-form strings and avoid duplicate noisy events.
- [ ] If an existing observability helper does not fit, extend `axlauncher_observability` rather than adding a parallel vocabulary. Update this document and [crates.md](crates.md) when a new shared helper or metric category is added.
- [ ] Every command handler and entry span uses `#[instrument(skip_all, level = "info")]` or the existing `axlauncher_observability` span helpers, and a bare `#[instrument]` that records every argument is forbidden; a span declares only bounded attributes.
- [ ] Span and metric `attribute keys` are declared once in the observability attribute and event constant module; call sites use those constants and never pass arbitrary keys.
- [ ] Span attributes, metric labels, log fields, and hook observations never contain file paths, URLs, account names, instance names, or raw error text; only opaque identifiers and stable classifications are recorded.
- [ ] A command span parity test enumerates the registered commands and handlers and asserts each has a span, so a new command cannot ship without instrumentation.
- [ ] On process exit the observability flush waits at most the registered 3-second deadline and then gives up; the deadline is a named parameter in `config/parameters.toml`, and the wait never blocks the shutdown broadcast or another service's hooks.
- [ ] Spans have a registered export and flush path with a bounded flush before exit; changing the log level never silently disables trace export; high-frequency progress events aggregate instead of creating a span per tick; closing collection clears buffered data; log reading handles `\r\n` and UTF-8 split across chunks, and a log-level change takes effect immediately.
- [ ] I confirmed every item in this checklist; every N/A item has a reason in the PR description, and `pnpm standard:check`, `pnpm lifecycle:check`, `pnpm config:check`, and the relevant tests for the touched code pass.

For cancellable worker futures, use `OperationGuard::cancellable()` only when
all returned results explicitly finish the guard. Dropping a pending future
then records cancellation. Use `OperationGuard::record_error` for a bounded
error kind. Seed map metrics count logical queries, including local loot,
and track their active count and duration across all dependent worker calls.

## Residency checklist

Evaluate the business nature of every new or changed module or service before
wiring it: is it a resident service that must stay alive for the whole desktop
session, or is it an on-demand or transient capability that should exist only
while a caller uses it? A module is not made resident just because it is
indispensable.

Inactive modules and capabilities with a large transient cost, such as the
Discover content page, search, catalog indexes, or marketplace listings, must
not stay resident in memory even when they are required. Expose only a
lightweight service or facade (a lib-style interface) that other callers invoke
on demand; the implementation is constructed for the call, returns a bounded
result or handle, and releases its state when the call or idle period ends.
Read-only data and indexes are loaded on demand, not fully at startup.

Resident frontend pages are the exception: a URL page may stay resident in
memory only when it is registered in the whitelisted URL page registry, and
each whitelisted page carries a destruction timer. When the UI leaves the page,
the timer starts; if the UI does not return before the timeout, the page is
destroyed and its memory is released. The timer duration is registered in
`config/parameters.toml`.

- [ ] I evaluated the business nature of every new or changed module or service in this PR and recorded the result (resident, on-demand, or transient) in the PR description.
- [ ] Inactive or transient modules with a large overhead (for example the Discover content page, search, catalog indexes, or marketplace listings) are exposed only as a lightweight service or lib-style facade for other callers and must not stay resident in memory, even when the capability is indispensable.
- [ ] The on-demand implementation is constructed when called and holds memory only for the duration of the call or an explicitly bounded active session; it does not stay alive while unused.
- [ ] After the call, idle timeout, cancellation, or page close, the module drops its state, cancels its tasks, and releases subscriptions, caches, timers, background threads, worker processes, and file handles; nothing is prestarted and no warm cache is kept alive without a caller.
- [ ] Read-only data, directory indexes, and marketplace listings are not fully loaded at startup; they load on demand and can be released again.
- [ ] Cross-module callers use a narrow service interface; heavy state and long-lived caches stay out of the desktop core and frontend, and the frontend keeps only the view state it is displaying.
- [ ] Every frontend page that stays resident in memory is registered in the whitelisted URL page registry before it is kept alive; only URL pages in that whitelist may remain resident, and every other page is constructed on demand and released when the UI leaves it.
- [ ] Each whitelisted resident page carries a destruction timer: when the UI leaves the page, the timer starts; if the UI has not returned before the timeout, the page is destroyed and its memory, subscriptions, and timers are released. Returning before the timeout cancels the timer and keeps the page, and the timer is cleared on page close, cancellation, shutdown, and terminal.
- [ ] The destruction timer duration is a named parameter registered in `config/parameters.toml`; no resident page uses a hard-coded timeout.
- [ ] The service is registered honestly in `config/lifecycle.toml` with its `residency` field: `resident` for a service that lives for the whole desktop session, `on-demand` for a non-resident capability constructed when called, and `transient` for a one-shot task. An `on-demand` entry declares the shutdown or terminal hook that releases its state and is not started from the desktop startup path; a `transient` entry declares its terminal hook.
- [ ] The `shutdown` and `terminal` hooks release all state held by an active on-demand instance and confirm that no task, thread, timer, subscription, or cache survives; if the instance is not active, the hooks are still safe and non-blocking.
- [ ] After idle release or cancellation, no residual task, background loop, subscription, timer, cache, or child process remains, and a later call can construct a fresh instance.
- [ ] I confirmed every residency item; each N/A item has a reason in the PR description, and the evaluation explains why the module is resident if it must stay in memory.

## Dependency change checklist

Evaluate every dependency change before touching it: adding, upgrading,
downgrading, replacing, or removing a Cargo crate, npm package, toolchain, or
external service client. A dependency is not upgraded blindly, and a broken
upstream refactor must stop at this repository's adapter boundary.

For a manifest or lockfile change in a human-authored PR, put the evaluation in
the PR's `## Dependency change` section on a line starting with `Evaluation:`.
For a PR opened by an automated dependency bot such as Dependabot, the reviewing
maintainer evaluates the linked upstream release notes and records the
conclusion in the review; the bot's generated update report is the standard
body for that PR. Give reasons for deprecated allowances and patches on their
own lines starting with `allow(deprecated):` and `patch:` when applicable on
every PR, including bot-authored PRs. Keep these entries outside code blocks so
reviewers can distinguish decisions from examples.

- [ ] I identified every dependency change in this PR (add, upgrade, downgrade, replace, or remove; Cargo crate, npm package, toolchain, or external service client), or marked this checklist `N/A: <reason>` when the PR has no dependency change.
- [ ] Before changing a dependency, I evaluated the dependency's own changes by reading its changelog, release notes, upgrade guide, or migration documentation and comparing API and behaviour between versions: renames, moves, deprecations, semantic changes, default feature changes, and MSRV or engine requirements.
- [ ] I recorded the dependency change impact in the PR description: affected callers, feature flags, build and runtime requirements, and the migration path.
- [ ] I searched the whole repository for compatibility shims and stale references to the old dependency or API: `#[allow(deprecated)]`, old API aliases, compatibility shim or adapter layers, pinned temporary workarounds, copied or vendored patches, feature-flag compatibility branches, todo markers or temporary bypasses in comments, and old usages in documentation and scripts.
- [ ] The dependency change removes obsolete compatibility code instead of keeping dead compatibility branches, old aliases, or workarounds after the upgrade.
- [ ] I did not use deprecated upstream compatibility layers or old aliases, private or undocumented upstream APIs, global patches, forced version overrides, or ignored warnings to bypass a breaking change; the change follows the official migration path or an explicit adaptation at this repository's boundary.
- [ ] The dependency is isolated behind the existing crate or module boundary with a deep module and narrow interface; callers depend only on this repository's types and errors, and upstream types, errors, and version details do not leak into the business layer.
- [ ] Upstream breaking changes and refactors are absorbed inside the adapter layer, so a future upstream break does not spread through the repository; no caller reaches around the boundary.
- [ ] Dependency declarations follow the repository policy: Rust crates inherit from `Cargo.toml [workspace.dependencies]` as required by `AGENTS.md`, JavaScript packages follow `pnpm-workspace.yaml`, licences and sources follow `deny.toml`, dependency-introduced tunables are registered in `config/parameters.toml`, and ownership notes in `crates.md` and the relevant `.agents/docs` are updated.
- [ ] Removing or replacing a dependency also removes all references, feature flags, lockfile entries, registry entries, and documentation mentions.
- [ ] I recorded the dependency change evaluation conclusion in the PR description: impact, compatibility cleanup list, whether breaking changes are involved, and the migration method.
- [ ] A new dependency is declared once in the workspace and inherited by member crates; a member crate does not pin its own version.

## Cancellation safety checklist

The cancellation safety rule is required at every async boundary and background task.

- [ ] Every async business function is cancellation-safe: it does not hold a lock or leave a partial write across an `.await`, and each state update either completes or rolls back when the future is dropped.
- [ ] Every background task is owned by its service through a `JoinHandle` or an equivalent owned task set, and `cancel` and `shutdown` can abort it; no detached spawn is left without an owner.
- [ ] The cancellation path releases locks, temporary files, terminal reservations, and event subscriptions.
- [ ] Cancellation leaves no half-written state behind, and a later call can start from a clean state.
- [ ] Cancellation is reported as a bounded `Outcome` and recorded through `record_outcome`, not treated as an error or failure.
- [ ] `cancel` stops new admission before signalling in-flight work, and every wait uses a deadline parameter from `config/parameters.toml`.
- [ ] Tests cancel an in-flight operation and verify that state, locks, reservations, and subscriptions are released.
- [ ] One instance or content item has at most one change job at a time keyed by instance and content, not by job id; paused jobs still count as active; after cancellation a job writes nothing to disk, is not reported as interrupted or failed, and is not re-queued; an interrupted install returns to a definite state on restart (completed, retryable, or rolled back), a partial failure does not mark valid files as corrupt, and rollback covers a dropped future as well as an `Err` return.
- [ ] Cancellation of a `blocking task` (`spawn_blocking` or a thread-pool job) is passed explicitly because dropping a future does not stop it; the result distinguishes cancelled from a missing dependency or a failure, and a timeout that only ends the wait does not release the lock, delete the temporary directory, or remove the job from the active set; the UI does not add a shorter absolute timeout that leaves the task running.

## Error handling checklist

Every error is classified at the boundary and mapped to a stable, user-safe
result.

- [ ] Every error is classified as user-fixable, retryable, permanent failure, or cancelled.
- [ ] Every business-path error carries a stable, bounded `error_kind` (enum) and zh/en message keys.
- [ ] Business paths do not use `unwrap`, `expect`, or `panic!`; tests and invariant assertions are the only exceptions and state why they are safe.
- [ ] User-visible UI shows only the localized classified message and never raw errors, stack traces, or internal details.
- [ ] Retryable errors have a retry limit and backoff, and both parameters are registered in `config/parameters.toml`.
- [ ] Error mapping happens at the boundary (worker, IPC, or command layer), and upstream error types do not leak into the UI or business layer.
- [ ] Errors are recorded with `record_error` and a bounded `error_kind` through `axlauncher_observability`, without payloads, credentials, or URLs; failed operations still release locks, reservations, and subscriptions.
- [ ] Error classification and the cause chain survive every layer: parse errors are not all folded into one input error, non-HTTP errors are not all reported as network errors, an install or rollback failure keeps its category, a poller does not treat a permanent error as retryable, and one corrupt row or value does not block startup or a whole read; panic logs have a size limit and rotate.
- [ ] An intentionally unhandled error uses the one sanctioned form, `axlauncher_expected_discard::discard_expected(result, DiscardReason::…)`, counted under a typed reason code registered in P-08; no `let _ =` on a `Result`, no statement `.ok();`, and no empty `is_err()` branch silently drops an error, and a new reason variant records its cause and deciding condition in P-08 in the same change.

## Removal checklist

- [ ] Deleting a feature, service, command, or event removes its `config/lifecycle.toml` registration and hooks, its `EventScope` and event declarations and subscriptions, and any related exclusions or unbounded-wait entries.
- [ ] Parameters no longer used are removed from `config/parameters.toml`, and removed i18n keys, `.github/docs/feature-inventory.md` entries, `.agents/docs` notes, and code comments are cleaned up.
- [ ] Tests, fixtures, snapshots, and test data for the removed behavior are deleted or updated.
- [ ] Temporary switches, `#[compat]` branches, and feature flags for the removed path are removed instead of left as dead code.
- [ ] A repository-wide search for the removed type name, module name, string ID, parameter name, and event name finds no stale reference.
- [ ] `pnpm lifecycle:check`, `pnpm config:check`, and `pnpm standard:check` pass after the removal.
- [ ] The PR description states the removal scope, compatibility impact, and migration guidance for users or other modules.

## Persistence and migration checklist

- [ ] Every configuration, instance-layout, cache, or index format change has an explicit schema version.
- [ ] Reading older data uses an explicit migration or refuses with a recoverable message; it never crashes or silently drops data.
- [ ] Migrations are idempotent and re-entrant, and write to a temporary file before an atomic replace.
- [ ] A downgrade or an unknown newer schema version preserves the original data and does not overwrite it.
- [ ] Migration paths and version constants are registered in `config/parameters.toml` or as named struct constants, and old-version fixtures cover the migration.
- [ ] Runtime state is not written into user data directories; persisted files use the directories defined in `.agents/docs/filesystem-paths.md`.
- [ ] Tests cover an old-version fixture, an interrupted migration, and an unknown newer version, and verify the original data remains recoverable.
- [ ] `applied migrations` are immutable: a migration that has been applied anywhere, including a local development database, is never renamed, reordered, edited, or deleted, and an error is corrected by a new higher-version migration; before editing a migration file, I checked the migration record to confirm it has not been applied.
- [ ] A migration with an unknown or mismatched checksum fails explicitly instead of being skipped; reconciling a historical checksum requires an explicit allowlist, structured validation, and a test.
- [ ] Migrations perform local deterministic conversion only: no network access and no dependence on caches or remote state, and no process that applies migrations automatically is started while a migration file is being edited.
- [ ] The `migration test matrix` covers a fresh database, an upgrade from every historical version, malformed or missing optional data, an interrupted migration, and post-migration integrity (foreign keys, indexes, removed old tables, and provider or account identity).
- [ ] When a downgrade mechanism exists, every new migration updates the downgrade mapping and its tests in the same change, and the mapping is not bypassed with an allow-missing flag.
- [ ] A SQLite migration moves or copies the database together with its `-wal` and `-shm` `companion files`, a migration that fails after creating a table rolls back instead of leaving a half migration, the default database path follows the data-directory environment variable, and the downgrade mapping is generated from or validated against the same migration list; a rollback returns only to a snapshot created by the same operation, never overwrites newer data, preserves unknown fields, and deletes old-format files only after a recoverable backup succeeds.

## Settings and schema checklist

Settings merge per key from the built-in default, the deployment document,
and the local document. A new setting changes the settings model and every
entry point that reads it, never the database schema. The full settings model
is recorded in P-28 in [review-lessons.md](review-lessons.md).

- [ ] Settings merge per key in the order built-in default, deployment document, local document, and the local document stores only keys whose value differs from the effective default.
- [ ] `schema_version` is bumped only when the set of keys changes; reading, adopting, or cleaning a document never rewrites the version, a write refuses to lower it, and only an explicit user operation such as sanitise or import may replace a document.
- [ ] A new setting does not add a database column, a SQL mirror, or a migration; it is defined in the settings structure and its domain key mapping.
- [ ] Every `settings entry points` item is decided and updated in the same change: the settings structure, `config/parameters.toml` when the value is tunable, the settings page row, the search index, the command and deep link key allowlist, every locale key, and serialization compatibility.
- [ ] Deleting a setting removes its structure field, domain key, allowlist entry, settings page row, search index entry, and locale keys, while an unknown key written by an older build is still read without error.
- [ ] Changing a default changes only the default implementation and mapping; it never rewrites a local override or triggers a data migration.
- [ ] A scoped write declares only the affected domain, a deployment-owned key is written locally only on an explicit write, and a targeted write rejects a missing or unreadable document instead of overwriting it.
- [ ] When a settings document and core data change in the same operation, the document stage is prepared first and committed after the core decision, with rollback on failure; no path commits the core write before a best-effort document write.
- [ ] When a setting is stored as both a `row record` and a JSON document, writes follow one atomic path: a missing document key does not ignore the row value, a row write does not erase an uncommitted document edit, a newer document is not overwritten by an older row, deployment defaults stay distinguishable from user values, a field type change migrates the old document, and a failed onboarding write does not enter a later snapshot.
- [ ] The PR description lists every setting added, changed, or removed with its merge layer, `schema_version` impact, and entry points.

## Security boundary checklist

- [ ] Every external input (URL, modpack or archive, file name, instance path, frontend message, IPC frame, worker request) is validated at the entry point with size and count limits.
- [ ] Every filesystem path is normalized through the `filesystem-paths` helpers, and path traversal (`..`, absolute paths, symlink escape) is rejected.
- [ ] Only allowlisted protocols and hosts (for example HTTPS) are accepted, and redirects are validated inside the boundary.
- [ ] Credentials and tokens use `Secret<T>` and never appear in logs, plaintext files, or event payloads.
- [ ] Downloaded content is never executed directly, and archive extraction limits entry count, total size, and compression ratio (zip bomb protection).
- [ ] Frontend messages, IPC frames, and worker requests are treated as untrusted input and validated before dispatch.
- [ ] New external entry points have a policy test under `tests/tests/policy/*` or a focused unit test.
- [ ] Boundary error messages do not expose secrets, raw URLs, or internal paths.
- [ ] The `brand gate` fails on any upstream product name, repository path, email address, URL scheme, telemetry endpoint, update source, or signing credential in source, and positively asserts this product's name, bundle identifier, deep link scheme, and User-Agent format.
- [ ] A `deep link` is accepted only for this application's own scheme; `file:`, `javascript:`, `data:`, and unknown namespaces are rejected, and parsing is centralized in one module that emits typed commands.
- [ ] Side-effect deep-link actions such as launch, install, and join require an explicit user confirmation and never skip version, hash, or instance validation; navigation is limited to allowlisted paths and an unknown path falls back to the library or home page; when the external-link setting is off, every deep link only informs the user and performs nothing.
- [ ] A privileged deep-link write is off by default and needs both gates, a 10-second countdown, an explicit risk acknowledgement, and a notification after it is enabled; unknown keys, invalid values, and duplicate keys reject the whole request.
- [ ] The `never-open key` list is never exposed to deep links: telemetry and privacy switches, proxy and AI credentials, array-valued settings, and default account or sign-in state; any new key is checked against this list.
- [ ] Redaction and export sanitising `fail closed`: when redaction cannot run, it returns an error or omits the data instead of returning the original text; support bundles, logs, and telemetry exports strip tokens, absolute paths, and account identifiers by default, deleting an account deletes its credentials, a cleared sign-in proof no longer works, and a log prefix truncates by a byte budget that backs off to a character boundary without panicking.
- [ ] Imported settings, instances, and theme packages are untrusted input: import never executes embedded commands or hooks, never writes to a path the user did not select, never applies without the confirmation warning, and never reads the whole archive into memory before checking its size; an interrupted import is not re-queued, export can be re-imported, and a failed export never overwrites the target file.

## Tests and reproduction checklist

Use a visible `## Testing` heading. Commands can appear inline or in fenced
blocks. Report the actual result and exit code separately from command options.
For example, `--no-tests=fail` specifies how to run a test. It gives no evidence
that a test ran. When skipping a check, explain the reason in the section.

- [ ] A bug fix first adds a failing test that reproduces the bug, then fixes it.
- [ ] New or changed logic has unit tests, and test names and assertions describe observable behavior rather than implementation details.
- [ ] Changes crossing a boundary (events, IPC, workers, filesystem, paths, permissions) run the matching `tests/tests/policy/*` or integration tests.
- [ ] Tests use fixtures instead of real network access, real accounts, or real credentials.
- [ ] The PR Testing section lists every command actually run and its real result; any test not run states why.
- [ ] Tests avoid fixed sleeps and use bounded waits or explicit synchronization for timing-sensitive behavior.
- [ ] Regression tests keep the reproduction case alongside the fix so the bug cannot return silently.
- [ ] Evidence is reported in three parts: what was executed with its command and exit code, what was checked by `file:line`, commit, or `remote SHA`, and what is `unverified` with its reason and impact; a command that was not run is never listed, attribution separates this change from baseline or another author's work, and a failure is compared with an unchanged baseline.
- [ ] A change to platform-conditional code (`#[cfg(windows)]`, `#[cfg(target_os = "macos")]`, a platform-specific module, or FFI) carries compile or test evidence for that target platform, from the matching CI job or a cross-compilation check; a Linux-only pass never counts as verification of platform-specific code, and because CI prunes jobs by path and platform, the PR Testing section names the target-platform job that ran or lists the unrun target check as `unverified` with its impact. Review checks a new platform-specific file against its matching CI result.
- [ ] Every new test, guard, gate, policy test, lint, or ratchet rule ships with `mutation verification`: temporarily break the protected behavior or input, observe the expected failure, restore it, and observe a pass; the temporary break is never committed.
- [ ] A focused test pass is reported as a focused pass, not as a full suite or CI pass; focused tests, package suites, and unrun checks are reported separately, and a defect is only claimed prevented when its negative case failed before the fix or under mutation verification.
- [ ] A test for a new or changed behavior includes an assertion that fails on the old implementation (revert or `mutation verification`); tautological assertions, wrong expected values, and a copy of the tested logic inside the test are forbidden, tests cross the real persistence or IPC boundary instead of bypassing storage to build state, and timing-sensitive tests use a deterministic clock.
- [ ] Tests never modify or delete real user data, a test setup failure is not hidden, Rust changes ship with tests, test code passes formatting, and the coverage script neither drops nor double-counts. The coverage gate rejects a partial or truncated report instead of trusting its summary: every LCOV record's `DA` detail must account for its `LF` and `LH` totals, the covered scope is checked against an independently exported test profile or file list, and a missing record, truncated file, or unknown function section fails the gate rather than shrinking the denominator; the gate script carries negative tests for partial and truncated reports.

## Delivery and review checklist

This checklist covers how a change is reported, reviewed, committed, and
pushed. Evidence comes before self-report, a review request is read-only, and
a commit states why the change was made. P-23 to P-25 and P-29 in
[review-lessons.md](review-lessons.md) record the full rules.

Give each checklist a unique heading and exactly one matching PR template gate.
HTML comments and fenced examples do not count as headings, requirements or
gates. End the PR description with one `Release Notes:` section, a blank line
and one bullet following the [release notes format](../../CONTRIBUTING.md#release-notes).

- [ ] The PR description reports evidence in three parts: executed commands with exit codes, checked `file:line` or `remote SHA`, and `unverified` items with their reason and impact; an unrun command is never listed and attribution separates this change from baseline or another author's work.
- [ ] Every new guard, test, gate, or check has `mutation verification` evidence, and the self-review answers the five questions: does the diff match the plan, was every gate and exit code read, are there negative cases, is any single source treated as fact, and are unverified items stated.
- [ ] A review request is read-only: the reviewer does not edit the reviewed branch, rewrite its commits, or push to a contributor fork; each finding gives `path:line`, the problem, a reproduction command, and a suggested change; a merge rehearsal uses a side-effect-free tree merge.
- [ ] Review covers the `seven items`: contract and interface, error paths, concurrency and races, immutability of `applied migrations`, brand and upstream isolation, i18n and source language, and whether the gate really covers the failure and the root cause is fixed.
- [ ] Commit messages explain why instead of restating the diff, use only the repository trailer vocabulary (`Signed-off-by`, `Co-authored-by`, `Assisted-by`, `Suggested-by`, `Reported-by`, `Tested-by`, `Reviewed-by`, `Acked-by`, `Fixes`, `Closes`, `Link`, `BREAKING CHANGE`) with names and emails from git configuration or the user, and never invent a trailer or a co-author.
- [ ] Files are staged by explicit path, never with `git add -A` or `git add .` in a shared checkout; after committing, `git show --name-only HEAD` confirms the file list; before pushing, the working tree is clean, the gates pass, and the remote is fetched; after pushing, the remote branch is fetched and `git rev-parse origin/<branch>` is compared with local `HEAD`, and the `remote SHA` is reported.
- [ ] One pull request has one purpose: out-of-scope findings are recorded for a follow-up instead of fixed in the same change, documents and implementation are committed separately where practical, already-pushed history is corrected with a follow-up commit unless the user explicitly asks for a rewrite after confirming no one else references the branch, and text sent outside the repository is confirmed as a final draft before it is posted.
- [ ] A rejected review finding cites the code or document that answers it, a "designed this way" decision is recorded in the owning document or PR description so it is not raised again, and an architectural disagreement asks for a proposed design before patching.

## Code comments and tests checklist

Program code must contain no comments. Do not write explanatory, time-sensitive,
to-do, commented-out, or function- or method-bound comments into program code,
because a later behavior change can leave the comment stale. Express intent
through names, types, parameters, and structure, and record rationale in the
commit message, PR description, or owning document. Behavior is guaranteed by
independent positive and negative tests, not by comments.

Only mandatory SPDX licence headers and machine-readable directives required by
the build or a checker are allowed in program code. The
[instrumentation checker](../../scripts/check-instrumentation.ts) accepts
`// no-trace: <reason>` above a function when a separate span is unnecessary.
Replace the placeholder with the owning operation or a specific reason the
function needs no span, such as a pure in-memory lookup. Keep the directive
scoped to that function. A missing business-operation span still needs instrumentation.

This rule supersedes the earlier guidance in `AGENTS.md` that
comments explain only non-obvious reasons and the comment guidance in
`.agents/docs/zed-rules.md`. `tests/tests/policy/comment_policy.rs` now enforces
this checklist and P-22 in [review-lessons.md](review-lessons.md).

- [ ] Program code must contain no comments except mandatory SPDX licence headers and machine-readable directives required by the build or a checker.
- [ ] Intent is expressed through names, types, parameters, and structure, and rationale for a change or a non-obvious decision lives in the commit message, PR description, or owning document rather than in a program-code comment.
- [ ] Every new or changed behavior has independent positive and negative tests: at least one test proves the expected behavior and at least one proves the rejected, invalid, or opposite case, and each test fails when the behavior changes.
- [ ] Positive and negative tests are independent: each test sets up its own state, can run alone, and fails for its own assertion rather than because a shared setup or fixture was omitted.
- [ ] Tests assert observable behavior through public or boundary outcomes rather than implementation details, and do not rely on comments to describe the expected behavior.
- [ ] A requirement currently carried by a comment is moved into a type, a test, or the owning document in the same change, and the comment is deleted instead of updated.
- [ ] Before a comment is deleted, the non-explanatory information it carries is migrated to a durable home in the same change: copyright and licence attribution for third-party code that actually carries an attribution obligation moves to `REUSE.toml`, `NOTICE`, or the third-party component documentation with the upstream link and version, formal-verification trust assumptions (for example an unproven invariant beside `#[verifier::external_body]`) move to the owning document or an executable test or contract, and thread ownership, lock ordering, and lifetime constraints move to the owning document or a test. A comment carrying such information is never deleted as part of comment removal without its migration, and the PR description lists every migration destination. Inspiration from another project and a clean-room reimplementation that contains no upstream code create no attribution obligation and need no attribution entry; do not record one for them or report their absence as a compliance loss.
- [ ] I removed existing explanatory comments in changed code and checked that each retained or added directive has a real consumer. Each `// no-trace:` gives a concrete reason for the exemption.
- [ ] The comment-policy allowlist matches by complete syntax and applicable language, never by prefix alone: an SPDX header matches the standard syntax as a whole line, tool directives such as `// rustfmt::` count only in their real directive syntax, `// no-trace:` is allowed only in a language where a checker consumes it, no free text follows an allowed prefix, and a multi-line licence block contains only pure SPDX lines. Lexing covers each language's real syntax (template strings, here-docs, JSX text, comments after redirection), and an undecidable case fails instead of being silently skipped. Policy tests cover directive lookalikes, prose after an allowed prefix, a directive in a language that does not consume it, and comment-like text inside syntax.
- [ ] The earlier "comments focused on non-obvious reasons" guidance in `AGENTS.md`, the comment guidance in `.agents/docs/zed-rules.md`, and the old mechanical-verb doc-comment policy in `tests/tests/policy/comment_policy.rs` are superseded by this checklist and P-22 in [review-lessons.md](review-lessons.md); `tests/tests/policy/comment_policy.rs` now enforces the allowed-comment rule.
- [ ] The PR description lists the positive and negative tests added or updated for each behavior change, or explains why a positive or negative case is not applicable.
- [ ] Removing an explanatory comment never leaves an empty `if result.is_err() {}` branch or a silent `let _ =` / `.ok();` drop: an intentionally unhandled error goes through `discard_expected` with a registered `DiscardReason` (P-08), so the reason lives in the type and the count, not in a comment.

## Feature flag and compatibility branch checklist

This checklist is P2 priority.

Supporting an older Minecraft release is a product requirement. Minecraft's
versioned identifiers, serialization, game rules and pack formats do not count
toward `compat_branches`. Express them as named capabilities of the target
version and test the versions on both sides of a format change. For example,
Java 1.12 item damage and the Java 26.3 cooking time scale are recipe formats.
Launcher schema migrations and temporary upstream workarounds still require
`#[compat]`, even in a Minecraft tool. A version name alone grants no exemption.

- [ ] Every new flag, `#[compat]` branch, or compatibility branch states `reason` and `remove_when`, plus its owner and default value.
- [ ] Flag defaults and tunable values are registered in `config/parameters.toml`.
- [ ] Each compatibility branch has tests covering both paths, or the PR explains why one path needs no test.
- [ ] Branches past their `remove_when` are tracked in the PR or an issue with an owner.
- [ ] Flags are not used to hide two parallel implementations long-term; the new path replaces the old one or has a bounded removal date.
- [ ] The PR description lists every compatibility branch added or removed and its follow-up.

## Hot-path performance checklist

This checklist is P2 priority. A hot path includes startup, event dispatch, the
render loop, download scheduling, and list scrolling.

- [ ] Hot paths do not perform blocking I/O, take a global lock, or allocate or format strings per item.
- [ ] Per-item logging and metrics are not emitted inside hot loops; instrumentation is sampled, aggregated, or placed at bounded boundaries.
- [ ] Large data sets are paginated or loaded incrementally, and nothing is fully loaded at startup (consistent with the Residency checklist).
- [ ] Every new cache has a size bound and an eviction policy, with its capacity registered in `config/parameters.toml`.
- [ ] Hot-path changes include an overhead assessment in the PR description (allocations, lock contention, I/O, and expected scale).
- [ ] Hot loops avoid unbounded channels, queues, or per-item task spawns; backpressure or batching is explicit.
- [ ] Benchmarks or focused measurements cover the changed hot path when practical, and results are recorded in the PR.
- [ ] Every collection that grows with input is bounded or streamed, a whole archive is never read into memory before its size is checked, quota accounting and rejection are atomic under concurrent requests, a rejected request consumes no quota, pagination agrees with the total, and `u64` sums use checked arithmetic.

## UI consistency checklist

This checklist corresponds to the UI consistency rules in the project guide
§3.19 and UI domain §2.6–2.9. Every user-visible change follows one shared
visual language.

- [ ] Panels do not lay out bare text or raw technical identifiers; use shared `frontend/ui` controls such as field rows, cards, tags, and code blocks.
- [ ] Technical identifiers use a monospace font with label styling; spacing, alignment, and font size use only `tokens.rs` design tokens, never hand-written pixel values.
- [ ] The same information type uses the same component on every page; new sections such as the Lab do not introduce a separate visual language.
- [ ] Hover, selected, expanded, page switch, and list item transitions use the same transition durations and easing curves; parameters are registered in `config/parameters.toml` or referenced by `tokens.rs`, no place mixes animated and hard-cut transitions, and motion never blocks interaction.
- [ ] During a transition, measurement, layout, hit testing, and painting read the same frame's animation sample: when the shell paints an animated navigation width, page layout and hit regions use that animated value instead of the target layout, so content width and hit areas never jump to the final geometry while the navigation is still animating. Tests cover content width and hit-region consistency on an intermediate transition frame.
- [ ] Every element that can render more than once in one frame under one ancestor element-id path carries a stable unique element id: a `Label` created in a loop, iterator closure, or multi-instance helper sets `.id(...)` from its business key (index only when no key exists), a helper that builds a label for several call sites is `#[track_caller]` or takes an id parameter, and a constant element id is never repeated by iteration or by two co-rendered instances; the `ui_element_ids` policy test enforces this, and an allowlist entry there records why an ancestor id or mutually exclusive branches already distinguish the site. Duplicate ids drop nodes from the accessibility tree and panic debug builds while assistive technology is connected.
- [ ] A control whose visible text collapses or hides in a compact, avatar-only, icon-only, or narrow-window state (title-bar account capsule, avatar button, icon-only navigation or tool button) always keeps a persistent accessible name taken from the selected object or the action itself, such as the selected player name or the account menu; the name never depends on the visible text node existing and stays readable in the collapsed state. Positive and negative tests cover the accessible name in both the expanded and collapsed states, checked in the 640 px and 1128 px layouts.
- [ ] Selected, unselected, hover, and pressed each have an independent color token; the hover color for a selected item must not equal the hover color for an unselected item; verify both light and dark themes, and keep a shape or font-weight difference when state is not conveyed by color alone.
- [ ] Navigation, labels, and buttons do not truncate in Chinese or English; long text wraps or abbreviates first.
- [ ] The PR includes 640 px and 1128 px screenshots in Chinese and English, or explains why visual inspection is unavailable (consistent with `.agents/docs/skills.md`).
- [ ] A confirmation or danger dialog renders its title, buttons, and warning from one selection snapshot instead of live props; optimistic selection, navigation highlight, and filter state share the real data source and roll back on failure; an async callback captures the source or project that started it; dialogs have an accessible name and a correct focus trap, clipboard failure reports back, clearing an input does not deserialize `null` into a narrow integer type, and holding a control does not toggle an overlay.
- [ ] Every new or changed visible string helps the user make a decision, states a consequence, or reports a result; a sentence that does none of these is deleted, as required by `Product Copy`.
- [ ] `Product Copy` does not describe implementation details, internal thresholds, iteration rules, unsupported lists, or development notes, and does not hide them in a tooltip.
- [ ] When a limitation changes a decision, the related state states the actual consequence briefly; uncertainty is not hidden and completeness is not claimed when it is not true, and an accurate label, sensible default, or direct result state is preferred over a paragraph explaining a control.
- [ ] Before requesting review, I re-read every added visible string and deleted sentences that only make sense to a developer.
- [ ] Production source contains no hard-coded `CJK` text: user-visible strings come from locale resources; the `CJK` scan excludes tests, locales, announcement catalogs, generated files, and `-zh` assets, and a hit fails the check.

## Cache and disk I/O checklist

Every cache and every disk read or write must have a cleanup measure and must
verify that existing data is reusable before using it. Data that is not
reusable is released instead of left on disk or in memory. The managed paths
and eviction rules in [filesystem-paths.md](filesystem-paths.md) and the
parameter registry in [configuration.md](configuration.md) apply.

Expensive keyed initialization follows the single-flight standard mode: one
leader initializes per key while concurrent callers wait boundedly and share
the same result, instead of each caller repeating the work or waiting without
a deadline. In-process coalescing uses the shared
`axlauncher_single_flight` primitive; a cache shared across processes pairs
it with the cross-process lock discipline below.

- [ ] Every new or changed cache (memory, on-disk, index, decoded image, extracted runtime, or provider metadata) has an explicit cleanup measure: a size, count, or age bound with an eviction policy, an idle or expiry timeout, and a clear or invalidate path that runs on cancel, shutdown, and terminal. No cache is added without one.
- [ ] Every cache capacity, entry limit, TTL, sweep interval, and retention size is a named parameter registered in `config/parameters.toml`; no cache relies on an unbounded map, directory, or default.
- [ ] Every disk I/O path verifies whether its data is reusable before reading or trusting it: existence, size, digest or content check, schema or format version, and ownership or freshness as applicable. A file is never treated as valid only because its path exists.
- [ ] Data proven unusable is released: delete or replace the stale, corrupt, partial, expired, or mismatched file, drop its index entry and reservation, and release its lock and file handle before the next attempt; unreusable data must not accumulate on disk or stay referenced in memory. An entry that cannot be read or verified (permission denied, file in use, transient I/O error) is not proven corrupt: keep the entry, report it as unavailable for this attempt, and let a later attempt retry instead of deleting it as damaged.
- [ ] Verification strength matches the path: list, count, and startup-index hot paths perform only bounded checks (a fixed-length magic or signature prefix, or the digest and generation recorded with the write transaction) and never read a whole file into memory only to validate it; the full digest check runs when the file is actually loaded or used. Both tiers share one rule implementation, and the recorded digest or generation is read and updated inside the same lock or transaction so a stale snapshot never judges new content.
- [ ] A disk cache shared across processes or launcher versions coordinates repair and eviction across processes: lock per cache entry, re-verify inside the lock before deleting or replacing, and protect entries in use by another process with a lease, reference count, or equivalent instead of recursively deleting by version alone; when the lock is busy, fall back to an independent temporary directory rather than blocking or force-deleting. A cache owned by the single launcher instance keeps in-process concurrency handling.
- [ ] A lazily initialized in-memory cache (`OnceLock`, `OnceCell`, `LazyLock`, or equivalent) stores only successful results; a failure is not written into the cache and the next call retries. Suppressing repeated-failure cost uses an expiring or explicitly invalidated failure state, never an immutable permanent cell.
- [ ] Expensive keyed initialization that concurrent callers can trigger (extraction, decode, index build, runtime preparation) coalesces through `axlauncher_single_flight::SingleFlight::get_or_init` or an equivalent single-flight primitive: exactly one leader initializes per key, waiters share the leader's `Arc` result, and no caller hand-rolls a second in-flight registry, a lock-held initialization, or a retry loop that repeats the expensive work per caller. The primitive is synchronous and the leader runs the initializer on its own thread, so callers invoke it only from a bounded worker or blocking context, never from a render, event-dispatch, or other hot path.
- [ ] A single-flight wait is bounded by a `duration` parameter registered in `config/parameters.toml`; on timeout the waiter takes a typed busy fallback (an independent temporary directory, a deferred retry, or a bounded busy error) instead of waiting longer, and the wait never blocks a hot path, a higher-level event, or the shutdown broadcast. Where the fallback would repeat the expensive work once per timed-out waiter, prefer the bounded busy error or a deferred retry, or coalesce and cap concurrent fallbacks, so contention cannot multiply extraction, decode, or disk work.
- [ ] A single-flight failure is not cached: a leader error or panic wakes every waiter, removes the in-flight entry, and lets one waiter retry as the next leader, so no zombie entry or shared permanent failure remains. A completed entry holds only a `Weak` reference, so it never keeps a result alive past its callers, and dead entries are pruned on the next registry access; the registry therefore retains at most dead keys between calls and cannot accumulate live results.
- [ ] Single-flight outcomes are counted through the existing observability facilities with bounded counters (hit, miss, coalesced wait, busy fallback, init failed, leader panicked, mirrored as `single_flight.*` metrics); keys, paths, URLs, and raw error text never enter the counters, labels, or logs.
- [ ] A cross-process cache lock keeps its exclusive scope minimal: existence checks, full digest verification, and lease reads on the hot path run under a shared lock so processes verify in parallel, and the exclusive lock covers rebuild, publish, repair, and eviction writes plus the cold-path re-verification and lease read needed to reuse an entry safely. After acquiring the exclusive lock, re-verify generation and digest inside the lock before replacing or deleting, so a bundle repaired or published while waiting is reused instead of rewritten. Shared and exclusive acquisition share one total deadline from a registered parameter; on timeout the caller falls back to an independent temporary directory with a typed busy outcome instead of blocking or force-deleting, and opportunistic cleanup on a hot hit uses a non-blocking exclusive attempt that is skipped when busy.
- [ ] Single-flight and cross-process lock changes carry acceptance tests: concurrent callers on one key initialize once and receive the same instance (`Arc::ptr_eq`), a leader failure or panic wakes waiters and a later call retries successfully, a wait timeout takes the busy fallback, releasing the last result lets the next call initialize again, and under cross-process contention at most one extraction happens while hot-cache verification by another process does not force a scratch rebuild.
- [ ] The cache cleanup also covers abandoned, partial, orphaned, and expired data outside the normal eviction path: sweep partial downloads and staging directories, prune missing or invalid index entries, and skip locked files without deleting another writer's active data as described in [filesystem-paths.md](filesystem-paths.md).
- [ ] Cache cleanup and reuse decisions run on the owner's bounded budget and never block a hot path or a higher-level event; sweeps and evictions are bounded, cancellable, and use deadlines from `config/parameters.toml`.
- [ ] Cache or on-disk format changes have an explicit schema version and invalidate older entries instead of reading them with the new layout, consistent with the Persistence and migration checklist.
- [ ] Cache and disk-I/O paths record reuse and cleanup outcomes through the existing observability facilities (hit, miss, rejected and released entries or bytes, bounded `error_kind`) without logging raw paths, URLs, or credentials.
- [ ] Tests cover reuse and cleanup: a corrupt, stale, expired, or wrong-version entry is rejected and released, an unreadable entry (for example a permission error) is kept and reported unavailable rather than deleted, a list path does not read whole files only to validate them, a lazy cache retries after a first failure and then caches the success, an interrupted write leaves no reusable partial data, a full cache evicts, and cleanup releases locks, handles, reservations, and index entries.
- [ ] The PR description lists every cache added or changed with its cleanup measure, and how each changed disk I/O path decides reusability and releases what it cannot reuse.
- [ ] A `content-addressed` object is verified on every hit by rechecking its content hash or by provable immutability; path existence, size, mtime, and inode are not proof that a file is unchanged, a fast path that skips the disk check has a provable invalidation condition, content shared across instances never shares a writable hard-linked inode unless writes are copy-on-write, case-conflict detection follows the filesystem's case semantics, and path separators are normalized per platform.

## Unsafe memory checklist

`unsafe_code` is denied throughout the workspace; the only exceptions are the
verified image loader and the loaded OS shell leaf (`axlauncher_host_shell`:
contained processor trees, game process-tree containment, and native
game-window enumeration and close requests), checked by a policy test and
described in [crates.md](crates.md). Every unsafe memory call must validate its pointers and
must not leak, overflow, or corrupt memory.

- [ ] Every `unsafe` block or `unsafe fn` added or changed documents its safety invariant: which pointers are non-null, aligned, initialized, live for the call, and non-aliasing, and which lengths, capacities, and bounds the caller must uphold. No unsafe memory call is added without this contract.
- [ ] Every raw pointer is validated before it is dereferenced or passed to an unsafe call: non-null, correctly aligned, inside the allocation or slice bounds, initialized for its type, and not mutably aliased; pointer arithmetic and offsets are checked with `checked_add`, `checked_mul`, or equivalent before use. Pointers from FFI, callbacks, buffers, or decoded images are untrusted until validated.
- [ ] Every length, count, stride, offset, and capacity crossing an unsafe boundary is checked against the real buffer size with checked arithmetic; overflow, truncation, and multiplication overflow are rejected with a bounded error before allocation or copy, and allocation sizes use `try_reserve` or checked math.
- [ ] Ownership and lifetime across the unsafe boundary are explicit: borrowed pointers do not outlive their owner, `Box::from_raw`, `Vec::from_raw_parts`, and `ManuallyDrop` are paired exactly once with their constructor or drop, and no allocation, mapping, file descriptor, handle, callback, or thread is leaked on success, error, cancel, or panic paths.
- [ ] The destructive operations (free, unmap, deallocate, close, drop-in-place, mutation through a raw pointer, buffer overwrite) are guarded against double free, use-after-free, out-of-bounds write, and corrupting overwrite; shared mutable state is never mutated while another reference is live.
- [ ] Every unsafe call releases the resources it owns on all exits, including early returns and panics, through RAII or drop guards, and long-running services have no per-call memory leak; tests or leak checks verify cleanup where practical.
- [ ] Unsafe code stays inside the exact owner files and functions listed by the policy test and [crates.md](crates.md); a new `unsafe` block, `#[allow(unsafe_code)]`, FFI shim, or vendored patch updates the policy test, the ratchet baseline, and the owner documentation, and an existing exception is never widened silently.
- [ ] Unsafe paths have focused tests for valid input, null, unaligned, and out-of-bounds pointers, overflowing lengths, error and panic cleanup, and repeated open and close; any invariant assertion states why it is safe.
- [ ] The unsafe ratchet counters (`unsafe_blocks`, `unsafe_code_tokens`, `unsafe_attributes`, `unsafe_allowlist_entries`) do not increase without an explained, reviewed need; `cargo clippy` and the unsafe policy test pass.
- [ ] The PR description lists every unsafe memory call added or changed, its pointer validation, its cleanup path, and the safety invariant it relies on.

## Platform and shared layer checklist

Operating-system interoperation crosses one boundary: the OS shell module loaded
for the target re-exports the operations callers may use, and no other module
imports low-level platform dependencies or calls raw OS APIs directly. Reusable
capabilities and assets follow one shared foundation model: the shared layer
owns the shared base once, and each feature composes its own specifics on top of
it, like a class extending a base class, instead of duplicating the capability
or borrowing it from another feature. [crates.md](crates.md) owns the resource
and boundary assignments.

- [ ] New or changed OS interoperation calls only the re-exports of the loaded OS shell module for the current target (`host/windows`, `host/macos`, `host/linux`, through `axlauncher_host`); no module outside the shell imports low-level platform dependencies such as `windows-sys`, `objc2-*`, `libc`, `nix`, or `std::os::*` or calls raw OS APIs directly.
- [ ] A missing OS operation is added to the loaded OS shell module and re-exported as a typed surface; raw handles, OS types, and private shell dependencies do not cross the boundary, and callers do not reach around the shell.
- [ ] A reusable capability is implemented once in the shared layer (shared crates and modules such as `shared/*`, `frontend/ui`, and the domain or SPI crates) and consumed through its public API; features do not duplicate it and do not borrow another feature's implementation across a feature boundary.
- [ ] Assets follow the shared foundation model, like a class: the shared layer owns the shared base, loader, registration, and shared visual resources, and each feature adds only its own specifics instead of copying shared assets or importing another feature's assets.
- [ ] Dependencies point one way from features to the shared layer; the shared layer never depends on a feature, sibling features never depend on each other for reusable behavior or assets, and a new or changed capability records in the PR whether it belongs to the shared layer or the feature and why.
- [ ] Tests or a boundary check cover both directions: a positive case proves the call reaches the OS operation through the shell re-export or the shared API, and a negative case rejects direct low-level dependency use, duplicate shared implementations, and cross-boundary asset borrowing.
- [ ] A capability declaration and query are side-effect free: asking whether a loader adapter or service supports a capability reads only the declared capability set and never triggers a network request, download, install, or file write. The capability set is declared once at the adapter's single SPI implementation, and the desktop `supports` query and the UI reuse that one query entry point instead of keeping a second capability table; tests prove probing performs no network access and a duplicate declaration is rejected.
- [ ] The PR description names every shared-layer or asset ownership change, its callers, and the check or test that proves the boundary; an existing direct low-level call or duplicate implementation moved into the shared layer is called out with its migration.

## Performance and motion modes checklist

Axolotl-2.0 runs in a performance mode and a balanced mode. The launcher
currently defaults to the balanced mode, while the performance mode remains
available through the shared mode source, so every mode-dependent feature keeps
its mode-aware API branch and integration seam instead of hard-coding the performance-only path. The
motion preference is an explicit reduced or standard choice that follows the
system setting by default; the reduced mode uses the existing reduced-motion
paths, the standard mode keeps the full transitions and stronger feedback, and
selecting the performance mode forces the reduced motion behavior.
- [ ] Read the current mode from one shared mode source through a typed mode-aware API that tells a feature what the mode allows; no feature compares the mode enum directly or keeps its own copy of the mode state.
- [ ] Keep the balanced mode integration seam: a mode-dependent behavior registers its mode-aware branch, capability query, or setting for effects, polling, caching, prefetching, decoding, sampling, background work, and UI simplification, even while the balanced mode is the startup default; no feature hard-codes performance-only behavior with no branch for the balanced mode.
- [ ] State the user-visible experience difference of every mode-dependent change in the PR description: what the performance mode simplifies, delays, or omits and what the balanced mode restores, together with the affected settings or capability descriptions.
- [ ] Apply a mode switch at runtime without a restart where the owning feature can support it; switching to the performance mode takes effect immediately and switching back restores the balanced experience without stale state, leaked tasks, or duplicated subscriptions.
- [ ] Expose the motion preference as an explicit user setting with reduced and standard choices that follows the system setting by default, read through one shared accessor instead of per-widget system checks; the reduced mode uses the existing reduced-motion paths and the standard mode keeps the full standard motion transitions and feedback.
- [ ] Selecting the performance mode forces the reduced motion behavior regardless of the stored motion preference or the system setting, the settings page states that the preference is overridden while the performance mode is active instead of silently ignoring it, and leaving the performance mode restores the stored or system-derived preference.
- [ ] Tests cover both modes and the linkage in both directions: a positive case proves the balanced mode and the standard motion path render their full feedback, a negative case proves the performance mode and the reduced motion path skip animation, long timers, and expensive effects, and mode-dependent tests never depend on the developer's machine setting.

## Failure boundary tests checklist
Every problem encountered during development, investigation, review, CI, or in a
sibling project or dependency is a boundary to pin down with a test, not an
anecdote. A crash such as a re-entrant update of an entity that is already
leased, or a panic crossing a non-unwinding callback boundary, shows the
pattern: without a boundary test the next refactor brings the same failure back
silently. Fix the class of failure and pin it with a test in the same change;
never defer the test or the fix into an unrecorded risk.
- [ ] Every problem met while developing, investigating, reviewing, or watching CI, including a crash seen in a sibling project, dependency, or upstream, is recorded and turned into a boundary test in the same change, or into a tracked fix with an owner, priority, and trigger condition; nothing is left as a known risk that nobody is watching.
- [ ] The boundary test reproduces the failing boundary itself (for example a re-entrant update of an entity that is already leased, a panic crossing a non-unwinding callback boundary, a deferred callback running after the lease is released, or a state changed between check and use) and includes a negative case that fails before the fix or under mutation verification, alongside a positive case for the allowed path.
- [ ] A recurring failure class gets one shared guard, policy test, or lint covering every call site of that class, not only the single site where the problem was observed.
- [ ] A remediation that cannot land in this change is recorded honestly with its identifier, priority, trigger condition, and owning follow-up in the project backlog (the execution checklist and the follow-up backlog), is linked from the PR description, and is not dismissed as unlikely or postponed without a record.
- [ ] The PR description names the problem encountered, whether it reproduced locally, the boundary test added, and any deferred remediation with the reason it is deferred.
- [ ] A problem that turns out not to exist after investigation still leaves the evidence in the PR or the backlog entry, so the same question is not re-investigated from scratch.

## Yoda conditions checklist
Comparisons read left to right as subject then expected value: the variable or
computed expression stays on the left and the constant, literal, or expected
value stays on the right. A constant on the left is a Yoda condition and is
rejected. ESLint enforces this for TypeScript and JavaScript through the `yoda`
rule; Rust and other sources are enforced by review and tests. P-41 in
[review-lessons.md](review-lessons.md) records the rule.
- [ ] Write comparisons with the variable or computed expression on the left and the constant, literal, or expected value on the right, such as `value == 0` or `name == "release"`, never a Yoda condition such as `0 == value`.
- [ ] Keep range checks in the natural order, such as `value >= min && value <= max` or `range.contains(&value)`, instead of reversing the bounds around the variable.
- [ ] Use the ESLint `yoda` rule at error level with `never` for TypeScript and JavaScript, and keep `pnpm eslint` at `--max-warnings=0` so a reversed comparison fails the check.
- [ ] Do not use a constant pattern on the left of a match arm or `if let` when equality expresses it, such as `if let Some(2) = value`; write `if value == Some(2)` instead.
- [ ] Cover a new or changed comparison guard with a positive case for the natural order and a negative case that rejects the reversed constant-first form, and cite this checklist in review when a finding repeats it.

## Language and runtime pitfalls checklist
Mainstream languages, runtimes, and frameworks repeat the same failures at their
edges: arithmetic that wraps or truncates, text sliced inside a character,
floating-point comparisons, wall-clock deadlines, loose equality coercion,
unbounded recursion, and callbacks invoked while a lock, lease, or transaction
is held. P-42 in [review-lessons.md](review-lessons.md) records the rule.
- [ ] Arithmetic on untrusted or unbounded sizes uses checked or saturating operations and TryFrom instead of narrowing `as` casts, and never relies on release-mode wrapping or on a debug-only overflow check.
- [ ] Text is sliced and indexed on char boundaries or by validated byte ranges, never by an arbitrary byte offset into a string; lengths, offsets, and buffer sizes are checked against overflow before allocation or copy.
- [ ] Floating-point values are not compared with equality, are not ordered with a partial comparison that can return NaN, and are sorted with a total order; an epsilon or a total-order comparator is used where a float is involved.
- [ ] Timeouts, deadlines, and elapsed durations use a monotonic clock; wall-clock time is used only for timestamps shown to users or persisted, stored in UTC, and never for measuring an interval.
- [ ] Scripts compare with strict equality and inequality, enforced by the ESLint `eqeqeq` rule at error level; implicit type coercion is never relied on.
- [ ] Recursion and iteration over external or nested data are bounded by a depth or count limit registered in `config/parameters.toml`, and regular expressions over external input avoid nested quantifiers or run under a bound.
- [ ] A callback, observer, or listener is not invoked while the caller holds a lock, lease, or transaction; the work is deferred until the guard is released, so re-entrant updates cannot deadlock or panic.

## Database and operating-system pitfalls checklist
Databases and operating systems fail at the boundaries the code assumes are
safe: string-built SQL, partial transactions, per-connection settings that were
never applied, file names that are legal on one platform and illegal on another,
and process arguments passed through a shell. P-43 and P-44 in
[review-lessons.md](review-lessons.md) record the rules.
- [ ] SQL text is built only from constant statements and bound parameters; a value from any variable, path, or remote payload is never concatenated into a statement.
- [ ] Multi-statement writes run in one transaction, a read-modify-write happens inside the same transaction, and WAL journal mode, a busy timeout, and foreign-key enforcement are set on every connection and covered by a test.
- [ ] An upsert uses `ON CONFLICT ... DO UPDATE` when the identity of the existing row matters; `INSERT OR REPLACE` is used only when deleting and reinserting the row, including its triggers and dependent rows, is intended.
- [ ] File names derived from user input or remote metadata are rejected or escaped when they match a reserved device name (CON, PRN, AUX, NUL, COM1 to COM9, LPT1 to LPT9), end with a dot or space, collide case-insensitively with an existing entry, or exceed the target platform path-length limit.
- [ ] Renames and atomic replaces stay on one volume; a cross-device move falls back to copy, flush, and replace, and an interrupted system call is retried rather than reported as a failure.
- [ ] External processes are spawned with an argument vector and an explicit environment, never through a shell string, and their output and lifetime are bounded.
- [ ] Environment variables, inherited handles, and working directories are treated as untrusted input: values that affect paths, credentials, or behavior are validated before use.
## Submodule and vendored licences checklist

A submodule or vendored third-party directory ships upstream files whose
copyright and licence belong to the upstream project. CI checks out submodules
empty by default, so a missing annotation can pass in CI and fail on every
developer checkout that initialises the submodule. `pnpm submodules:check`
verifies that every `.gitmodules` path is covered, and P-45 in
[review-lessons.md](review-lessons.md) records the rule.
- [ ] Every submodule added or changed in `.gitmodules`, and every vendored third-party directory under `vendor/`, is covered by a `REUSE.toml` `[[annotations]]` entry that records the upstream `SPDX-FileCopyrightText` and `SPDX-License-Identifier` matching the upstream licence, unless each file already carries its own SPDX header.
- [ ] The licence identifier in the annotation has a matching text in `LICENSES/` and is allowed by `deny.toml`; a new licence text is added in the same change.
- [ ] The `prek.toml` `forbid-new-submodules` exclude pattern allows exactly the new submodule path, so the hook still rejects any other submodule.
- [ ] `pnpm reuse` passes both with the submodule initialised (`git submodule update --init`) and with it left empty as CI checks it out; the result with the submodule populated is recorded in the PR description.
- [ ] `pnpm submodules:check` passes, and a negative test covers a submodule path that lacks an annotation or whose licence text is missing.
- [ ] The PR `## Dependency change` section records the submodule or vendored change, its upstream licence, and the reason it is vendored.

<!-- SPDX-FileCopyrightText: 2026 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->
# Special development standard

This is the repository-wide development standard for every implementation PR.
It applies to every change, not only to changes that touch a desktop service or
an observability file. This document currently has 16 checklists. All of them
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
Where an older document still states the previous comment guidance, the Code
comments and tests checklist and P-22 in
[review-lessons.md](review-lessons.md) take precedence until a separate change
updates that document.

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
- [ ] I confirmed every item in this checklist; every N/A item has a reason in the PR description, and `pnpm standard:check`, `pnpm lifecycle:check`, `pnpm config:check`, and the relevant tests for the touched code pass.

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
- [ ] The service is registered honestly in `config/lifecycle.toml`. The current registry schema has no residency field, so record the on-demand/non-resident nature in `status`, `gap`, or explanatory text now, and add the dedicated residency field in a separate follow-up PR rather than hiding it.
- [ ] The `shutdown` and `terminal` hooks release all state held by an active on-demand instance and confirm that no task, thread, timer, subscription, or cache survives; if the instance is not active, the hooks are still safe and non-blocking.
- [ ] After idle release or cancellation, no residual task, background loop, subscription, timer, cache, or child process remains, and a later call can construct a fresh instance.
- [ ] I confirmed every residency item; each N/A item has a reason in the PR description, and the evaluation explains why the module is resident if it must stay in memory.

## Dependency change checklist

Evaluate every dependency change before touching it: adding, upgrading,
downgrading, replacing, or removing a Cargo crate, npm package, toolchain, or
external service client. A dependency is not upgraded blindly, and a broken
upstream refactor must stop at this repository's adapter boundary.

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

## Cancellation safety checklist

The cancellation safety rule is required at every async boundary and background task.

- [ ] Every async business function is cancellation-safe: it does not hold a lock or leave a partial write across an `.await`, and each state update either completes or rolls back when the future is dropped.
- [ ] Every background task is owned by its service through a `JoinHandle` or an equivalent owned task set, and `cancel` and `shutdown` can abort it; no detached spawn is left without an owner.
- [ ] The cancellation path releases locks, temporary files, terminal reservations, and event subscriptions.
- [ ] Cancellation leaves no half-written state behind, and a later call can start from a clean state.
- [ ] Cancellation is reported as a bounded `Outcome` and recorded through `record_outcome`, not treated as an error or failure.
- [ ] `cancel` stops new admission before signalling in-flight work, and every wait uses a deadline parameter from `config/parameters.toml`.
- [ ] Tests cancel an in-flight operation and verify that state, locks, reservations, and subscriptions are released.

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

## Security boundary checklist

- [ ] Every external input (URL, modpack or archive, file name, instance path, frontend message, IPC frame, worker request) is validated at the entry point with size and count limits.
- [ ] Every filesystem path is normalized through the `filesystem-paths` helpers, and path traversal (`..`, absolute paths, symlink escape) is rejected.
- [ ] Only allowlisted protocols and hosts (for example HTTPS) are accepted, and redirects are validated inside the boundary.
- [ ] Credentials and tokens use `Secret<T>` and never appear in logs, plaintext files, or event payloads.
- [ ] Downloaded content is never executed directly, and archive extraction limits entry count, total size, and compression ratio (zip bomb protection).
- [ ] Frontend messages, IPC frames, and worker requests are treated as untrusted input and validated before dispatch.
- [ ] New external entry points have a policy test under `tests/tests/policy/*` or a focused unit test.
- [ ] Boundary error messages do not expose secrets, raw URLs, or internal paths.

## Tests and reproduction checklist

- [ ] A bug fix first adds a failing test that reproduces the bug, then fixes it.
- [ ] New or changed logic has unit tests, and test names and assertions describe observable behavior rather than implementation details.
- [ ] Changes crossing a boundary (events, IPC, workers, filesystem, paths, permissions) run the matching `tests/tests/policy/*` or integration tests.
- [ ] Tests use fixtures instead of real network access, real accounts, or real credentials.
- [ ] The PR Testing section lists every command actually run and its real result; any test not run states why.
- [ ] Tests avoid fixed sleeps and use bounded waits or explicit synchronization for timing-sensitive behavior.
- [ ] Regression tests keep the reproduction case alongside the fix so the bug cannot return silently.

## Code comments and tests checklist

Program code must contain no comments. Do not write explanatory, time-sensitive,
to-do, commented-out, or function- or method-bound comments into program code,
because a later behavior change can leave the comment stale. Express intent
through names, types, parameters, and structure, and record rationale in the
commit message, PR description, or owning document. Behavior is guaranteed by
independent positive and negative tests, not by comments.

Only mandatory SPDX licence headers and machine-readable directives required by
the build or linter are allowed in program code; they are not explanatory
comments. This rule supersedes the earlier guidance in `AGENTS.md` that
comments explain only non-obvious reasons, the comment guidance in
`.agents/docs/zed-rules.md`, and the policy in
`tests/tests/policy/comment_policy.rs`. Those references remain until a
separate Rust change rewrites or removes them; this checklist and P-22 in
[review-lessons.md](review-lessons.md) take precedence.

- [ ] Program code must contain no comments: remove explanatory, time-sensitive, to-do, commented-out, and function- or method-bound comments; only mandatory SPDX licence headers and machine-readable directives required by the build or linter are allowed.
- [ ] Intent is expressed through names, types, parameters, and structure, and rationale for a change or a non-obvious decision lives in the commit message, PR description, or owning document rather than in a program-code comment.
- [ ] Every new or changed behavior has independent positive and negative tests: at least one test proves the expected behavior and at least one proves the rejected, invalid, or opposite case, and each test fails when the behavior changes.
- [ ] Positive and negative tests are independent: each test sets up its own state, can run alone, and fails for its own assertion rather than because a shared setup or fixture was omitted.
- [ ] Tests assert observable behavior through public or boundary outcomes rather than implementation details, and do not rely on comments to describe the expected behavior.
- [ ] A requirement currently carried by a comment is moved into a type, a test, or the owning document in the same change, and the comment is deleted instead of updated.
- [ ] Existing explanatory comments in changed program code are removed in the same change; the change does not add new comments, and the only exception is the mandatory SPDX licence header.
- [ ] The earlier "comments focused on non-obvious reasons" guidance in `AGENTS.md`, the comment guidance in `.agents/docs/zed-rules.md`, and `tests/tests/policy/comment_policy.rs` are superseded by this checklist and P-22 in [review-lessons.md](review-lessons.md); they stay until a separate Rust change rewrites or removes them.
- [ ] The PR description lists the positive and negative tests added or updated for each behavior change, or explains why a positive or negative case is not applicable.

## Feature flag and compatibility branch checklist

This checklist is P2 priority.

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

## UI consistency checklist

This checklist corresponds to the UI consistency rules in the project guide
§3.19 and UI domain §2.6–2.9. Every user-visible change follows one shared
visual language.

- [ ] Panels do not lay out bare text or raw technical identifiers; use shared `frontend/ui` controls such as field rows, cards, tags, and code blocks.
- [ ] Technical identifiers use a monospace font with label styling; spacing, alignment, and font size use only `tokens.rs` design tokens, never hand-written pixel values.
- [ ] The same information type uses the same component on every page; new sections such as the Lab do not introduce a separate visual language.
- [ ] Hover, selected, expanded, page switch, and list item transitions use the same transition durations and easing curves; parameters are registered in `config/parameters.toml` or referenced by `tokens.rs`, no place mixes animated and hard-cut transitions, and motion never blocks interaction.
- [ ] Selected, unselected, hover, and pressed each have an independent color token; the hover color for a selected item must not equal the hover color for an unselected item; verify both light and dark themes, and keep a shape or font-weight difference when state is not conveyed by color alone.
- [ ] Navigation, labels, and buttons do not truncate in Chinese or English; long text wraps or abbreviates first.
- [ ] The PR includes 640 px and 1128 px screenshots in Chinese and English, or explains why visual inspection is unavailable (consistent with `.agents/docs/skills.md`).

## Cache and disk I/O checklist

Every cache and every disk read or write must have a cleanup measure and must
verify that existing data is reusable before using it. Data that is not
reusable is released instead of left on disk or in memory. The managed paths
and eviction rules in [filesystem-paths.md](filesystem-paths.md) and the
parameter registry in [configuration.md](configuration.md) apply.

- [ ] Every new or changed cache (memory, on-disk, index, decoded image, extracted runtime, or provider metadata) has an explicit cleanup measure: a size, count, or age bound with an eviction policy, an idle or expiry timeout, and a clear or invalidate path that runs on cancel, shutdown, and terminal. No cache is added without one.
- [ ] Every cache capacity, entry limit, TTL, sweep interval, and retention size is a named parameter registered in `config/parameters.toml`; no cache relies on an unbounded map, directory, or default.
- [ ] Every disk I/O path verifies whether its data is reusable before reading or trusting it: existence, size, digest or content check, schema or format version, and ownership or freshness as applicable. A file is never treated as valid only because its path exists.
- [ ] Data that fails the reusability check is released: delete or replace the stale, corrupt, partial, expired, or mismatched file, drop its index entry and reservation, and release its lock and file handle before the next attempt; unreusable data must not accumulate on disk or stay referenced in memory.
- [ ] The cache cleanup also covers abandoned, partial, orphaned, and expired data outside the normal eviction path: sweep partial downloads and staging directories, prune missing or invalid index entries, and skip locked files without deleting another writer's active data as described in [filesystem-paths.md](filesystem-paths.md).
- [ ] Cache cleanup and reuse decisions run on the owner's bounded budget and never block a hot path or a higher-level event; sweeps and evictions are bounded, cancellable, and use deadlines from `config/parameters.toml`.
- [ ] Cache or on-disk format changes have an explicit schema version and invalidate older entries instead of reading them with the new layout, consistent with the Persistence and migration checklist.
- [ ] Cache and disk-I/O paths record reuse and cleanup outcomes through the existing observability facilities (hit, miss, rejected and released entries or bytes, bounded `error_kind`) without logging raw paths, URLs, or credentials.
- [ ] Tests cover reuse and cleanup: a corrupt, stale, expired, or wrong-version entry is rejected and released, an interrupted write leaves no reusable partial data, a full cache evicts, and cleanup releases locks, handles, reservations, and index entries.
- [ ] The PR description lists every cache added or changed with its cleanup measure, and how each changed disk I/O path decides reusability and releases what it cannot reuse.

## Unsafe memory checklist

`unsafe_code` is denied throughout the workspace; the only exceptions are the
verified image loader, contained processor trees, game process-tree containment
in launch, and native game-window enumeration and close requests in
`game_window`, checked by a policy test and described in
[crates.md](crates.md). Every unsafe memory call must validate its pointers and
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

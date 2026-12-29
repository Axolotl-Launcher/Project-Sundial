<!-- SPDX-FileCopyrightText: 2026 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->
# Special development standard: lifecycle, observability, residency, and dependency changes

This is the repository-wide development standard for every implementation PR.
It applies to every change, not only to changes that touch a desktop service or
an observability file. Confirm all four checklists below item by item.

For each `- [ ]` item, mark it `- [x]` when it is satisfied. When an item does
not apply to the change, still mark it `- [x]` and write `N/A: <reason>` beside
it or in the PR description. Do not delete items or leave them unconfirmed. The
PR template has one gate for each checklist; tick all four gates only after you
have confirmed every item in the corresponding section.

This standard extends the existing contracts rather than replacing them.
[crates.md](crates.md) assigns observability ownership and requires event
payloads and diagnostics to carry only opaque identities, typed state and
bounded failure reasons. [configuration.md](configuration.md) defines the
parameter registry. [filesystem-paths.md](filesystem-paths.md) defines the
functional log directories. [lifecycle.md](lifecycle.md) defines the desktop
lifecycle registry and its hooks. No existing document contradicts this
standard; this document adds the per-PR confirmation checklist, the full-chain
instrumentation rule, the residency evaluation rule, and the dependency change
evaluation rule.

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

- [ ] I evaluated the business nature of every new or changed module or service in this PR and recorded the result (resident, on-demand, or transient) in the PR description.
- [ ] Inactive or transient modules with a large overhead (for example the Discover content page, search, catalog indexes, or marketplace listings) are exposed only as a lightweight service or lib-style facade for other callers and must not stay resident in memory, even when the capability is indispensable.
- [ ] The on-demand implementation is constructed when called and holds memory only for the duration of the call or an explicitly bounded active session; it does not stay alive while unused.
- [ ] After the call, idle timeout, cancellation, or page close, the module drops its state, cancels its tasks, and releases subscriptions, caches, timers, background threads, worker processes, and file handles; nothing is prestarted and no warm cache is kept alive without a caller.
- [ ] Read-only data, directory indexes, and marketplace listings are not fully loaded at startup; they load on demand and can be released again.
- [ ] Cross-module callers use a narrow service interface; heavy state and long-lived caches stay out of the desktop core and frontend, and the frontend keeps only the view state it is displaying.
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

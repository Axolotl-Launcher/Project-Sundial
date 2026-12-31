<!-- SPDX-FileCopyrightText: 2026-2027 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->
# Desktop lifecycle service checklist
[`config/lifecycle.toml`](../../config/lifecycle.toml) is the machine-readable
inventory of desktop services, event domains, and their lifecycle hooks.
`pnpm lifecycle:check` verifies it against the source tree. The registry exists
so a service that already exists cannot be missed when lifecycle behavior is
reviewed or changed.
The hard rule is that every service declares its lifecycle hooks, whether or not
a screen currently uses it, and that no service can block a higher-level event
or the shutdown broadcast. A broken service must fail or time out on its own
budget; it must not leave the rest of the desktop waiting for a hook it never
wired. Known violations are recorded as gaps instead of being hidden.
Every implementation PR must confirm the checklists in the
[special development standard](development-standard.md) item by item, with a
reason for any item that does not apply.
Every `[[service]]` also declares its `residency`: `resident` for a service that
stays alive for the whole desktop session, `on-demand` for a non-resident
capability that is constructed when called and released again, and `transient`
for a one-shot task. Inactive or transient heavy modules stay behind a
lightweight lib-style service and must not stay resident in memory.
## How the lifecycle is organized
[`DesktopLifecycle`](../../backend/core/src/desktop/events/lifecycle.rs) owns one
event bus and one runtime per desktop session. Services publish typed events
through the bus. Each payload declares its preprocessor and postprocessor, and
scoped subscriptions deliver committed facts to views and domain owners. See
[desktop lifecycle and domain observations](crates.md#desktop-lifecycle-and-domain-observations)
for the startup stages, dispatch rules, and shutdown sequence.
Events carry an `EventScope`: `Device`, `Root`, `Launcher`, `Instance`,
`Installation`, `Launch`, `Worker`, `Ui`, `Downloads`, or `System`. The scope
isolates frontend view subscriptions from backend service work, while terminal
reservations and system shutdown observations use the system lane. Views bind
exact scopes or terminal event IDs and drop their registrations with the view.
The frontend does not own desktop service state. A launch requested by the shell
runs as a detached task, and `LaunchAttempt::begin` registers a shutdown hook
that calls `LaunchControl::stop`, so desktop shutdown stops active launches
without waiting for the view.
Shutdown is ordered and bounded. `DesktopLifecycle::begin_shutdown` closes
command admission, runs registered service shutdown hooks, closes background
work, downloads, content and rooms, starts worker shutdown, and publishes the
`LifecycleEvent` in the `Shutdown` stage before `Dispatch::drain` begins. The
drain then waits for rooms (`ROOM_DRAIN_TIMEOUT`), joins the stopped account
thread (`ACCOUNT_JOIN_TIMEOUT`), drains commands (`COMMAND_DRAIN_TIMEOUT`),
closes and drains the bus (`BUS_SHUTDOWN_TIMEOUT`), and joins the diagnostics
reporter (`REPORTER_STOP_TIMEOUT`) while aborting the instrumentation reporter.
Every expired deadline logs a warning and continues; a stuck lower-level service
never blocks the Shutdown broadcast or exit. After flushing, the catalog
terminal hook clears cached clients, the runtime local-read drain uses
`RUNTIME_STOP_TIMEOUT`, and the outer `DesktopShutdown` join uses `EXIT_TIMEOUT`.
## Registry layout
The file holds `version = 1` and three arrays of tables, each sorted by `name`.
`[[service]]` describes a service or event domain. `[[excluded]]` covers a
desktop module that is pure types or a stateless facade. `[[unbounded_wait]]`
lists a wait point that has no deadline.
| Field | Table | Meaning |
| --- | --- | --- |
| `name` | all | Kebab-case identifier, unique across services and exclusions. |
| `modules` | `service`, `excluded` | Desktop paths owned by the entry, relative to `backend/core/src/desktop` or `backend/core/src`. Every desktop module must be claimed once. |
| `owner` | all | Repository-relative Rust file that owns the entry's state or wait point. |
| `scope` | `service` | `EventScope` variants the entry publishes or observes; may be empty for plumbing. |
| `events` | `service` | Payload struct or enum names declared in production Rust. |
| `startup` | `service` | Hooks that register, load, or construct the service. |
| `run` | `service` | Hooks that accept work or drive requests. |
| `cancel` | `service` | Hooks that stop admission and signal cancellation. |
| `shutdown` | `service` | Hooks that join, drain, or reap the service on desktop shutdown. |
| `terminal` | `service` | Hooks that publish or release terminal events and reservations. |
| `deadline` | `service` | `duration` parameter names from [`config/parameters.toml`](../../config/parameters.toml) that bound the entry's work. |
| `status` | `service` | `wired`, `partial`, or `gap`. |
| `gap` | `service` | Required for `partial` and `gap`; states what is missing or unbounded. |
| `residency` | `service` | `resident`, `on-demand`, or `transient`; see [Residency](#residency). |
| `reason` | `excluded` | Why the module has no lifecycle hooks. |
| `service` | `unbounded_wait` | Service entry that owns the impact of the wait. |
| `symbol` | `unbounded_wait` | Function or method in the owner file, as `fn` or `Type::fn`. |
| `wait` | `unbounded_wait` | `join`, `wait_while`, or `await`; the check confirms the function body contains it. |
| `summary` | `unbounded_wait` | One sentence on what waits and what it blocks. |
A `wired` service has all five hook phases, at least one deadline, no gap text,
and no unbounded wait entries. A `partial` entry is a helper or domain without
independent shutdown state; its gap explains what it does not own. A `gap` entry
has an empty hook phase, no deadline, or at least one `[[unbounded_wait]]` entry,
and its gap text states the concrete problem.
## Residency
`residency` records whether a service adds its own lifetime beyond the desktop
session. `[[excluded]]` entries have no residency because they own no hooks.
- `resident` is a service, event domain, or helper on the resident
  `DesktopEvents` pipeline whose state or subscriptions live for the whole
  desktop session. Stateless helpers and facades that hold no independent state
  and run inside the resident pipeline (`delivery`, `launch-access`,
  `subscription`, `instance-settings`) inherit the resident core and are
  recorded as `resident`.
- `on-demand` is a non-resident capability that is not initialized at desktop
  startup. A caller acquires it when it is used, and its `shutdown` or
  `terminal` hook releases the state, caches, tasks, and worker lanes it held.
  The registered startup hook must not be called from the desktop startup path
  (`desktop.rs`, `bootstrap.rs`, `host_bootstrap.rs`, `events.rs`, and
  `events/lifecycle.rs`).
- `transient` is a one-shot task or per-request object that is created for a
  single operation and finished by its `terminal` hook.

Current classification: 18 `resident`, 2 `on-demand` (`content-catalog`, which
loads and caches the CurseForge catalog on first lookup and drops the caches at
terminal, and `seed-map`, whose worker lanes are acquired per request and
reaped on shutdown), and 5 `transient` (`bootstrap`, `completion`,
`installation`, `launching`, and `workspace-relocation`).
Hook symbols are `fn`, `Type::fn`, `path::fn`, or `path::Type::fn`. A relative
symbol resolves in the entry's `owner` file; a path prefix resolves in that file.
The check requires the function to exist, and the type to be declared or
implemented in the same file when one is named. Event names must match a
`struct` or `enum` declaration in production Rust.
## Adding or changing a service
1. Register the service in `config/lifecycle.toml` before wiring it into
   `DesktopEvents` or `DesktopLifecycle`. Give it a unique name, its desktop
   modules, an owner file, scopes, events, and every hook phase it actually has.
2. Attach the required hooks on the real path. `startup` constructs or registers
   the service, `run` accepts requests, `cancel` stops admission and signals
   cancellation, `shutdown` joins or reaps without blocking higher-level events,
   and `terminal` publishes or releases reserved terminals. Use a deadline from
   the parameter registry whenever a wait has a bound.
3. If a hook is missing, mark the entry `gap` with the concrete reason. If the
   service is a pure model or stateless facade, add an `[[excluded]]` entry with
   the module and reason instead.
4. If the service waits without a deadline, add an `[[unbounded_wait]]` entry for
   the function and wait kind. Name the affected service and say what the wait
   blocks.
5. Run `pnpm lifecycle:check` and then `pnpm check`. When a new service or hook
   changes behavior described here, update this document and
   [crates.md](crates.md#desktop-lifecycle-and-domain-observations).
## What `pnpm lifecycle:check` enforces
1. The registry has `version = 1`, known fields only, kebab-case unique names,
   and sorted entries in every table.
2. Every owner is a tracked Rust file. Every module resolves to a tracked file
   or directory, and no module is claimed twice.
3. Every desktop module is covered: top-level files and directories under
   `backend/core/src/desktop`, `backend/core/src/desktop.rs`, and direct entries
   under `backend/core/src/desktop/events`. An unregistered service or module
   fails the check.
4. Every scope is an `EventScope` variant, and every event name has a `struct` or
   `enum` declaration in production Rust.
5. Every hook symbol resolves to an existing function and, when named, type in
   the target file.
6. Every deadline exists in `config/parameters.toml` with kind `duration`.
7. Status and gap text agree: `wired` has every hook and a deadline, `partial`
   explains what it does not own, and `gap` has an empty hook phase, an empty
   deadline, or an unbounded wait entry.
8. Every `[[unbounded_wait]]` names a known service, an owner function that
   exists, and a wait kind that appears in that function body.
9. `[[excluded]]` entries have a tracked owner, resolvable modules, and a reason;
   an excluded module still covers its desktop path.
10. Every `[[service]]` declares a `residency` of `resident`, `on-demand`, or
    `transient`. An `on-demand` service has a `shutdown` or `terminal` hook that
    releases its state, and its startup hook is not called from the desktop
    startup path. A `transient` service has a `terminal` hook.
## Current gaps
The registry no longer records any `[[unbounded_wait]]` entries. The remaining
partial services are deliberate limitations, not unbounded shutdown waits:
- `content` closes by cancelling its shared token without joining individual
  refresh tasks, and its reservations drain through the bounded
  `EventBus::shutdown` (`BUS_SHUTDOWN_TIMEOUT`), which warns on expiry.
- `downloads` cancels unfinished tasks in `DownloadCenter::close` without
  joining them and publishes no per-task terminal event; reservations drain
  through the same bounded bus shutdown.
- `instance-settings` has no service-owned startup hook; per-edit cancellation
  and shared scheduler cancellation stop admitted edits, and shutdown drains
  through bounded `BackendScheduler::drained`.
- `completion`, `delivery`, `launch-access`, `subscription`, and `seed-map` are
  helpers or worker-owned lanes without independent desktop shutdown state.

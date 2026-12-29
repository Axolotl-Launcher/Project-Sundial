<!-- SPDX-FileCopyrightText: 2026 Axolotl Team -->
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
Every implementation PR must confirm the lifecycle, observability, residency,
and dependency items in the
[special development standard](development-standard.md) one by one, with a
reason for any item that does not apply.
The registry schema does not yet have a residency field. Record an on-demand or
non-resident service in `status`, `gap`, or explanatory text now, and add a
dedicated residency field to the registry in a separate follow-up PR. Inactive
or transient heavy modules stay behind a lightweight lib-style service and must
not stay resident in memory.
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
runs as a detached task, which is why `launching` has a gap: nothing on desktop
shutdown stops it.
Shutdown is ordered. `DesktopLifecycle::begin_shutdown` closes admission with a
`LifecycleEvent` in the `Shutdown` stage, then `Dispatch::drain` closes rooms,
joins the account service, drains commands, closes and drains the bus, joins
diagnostics reporters, and finally reaps workers and the runtime. Only the outer
`DesktopShutdown` join uses `EXIT_TIMEOUT`; the runtime local-read drain uses
`RUNTIME_STOP_TIMEOUT`.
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
## Current gaps
The registry records the following gaps rather than treating the shutdown path
as fully bounded. Fixing the wait points themselves is tracked separately from
this inventory.
- `lifecycle`, `rooms`, `accounts`, and `commands` have unbounded waits in the
  shutdown sequence: room draining uses `wait_while`, the account thread is
  joined, account tasks drain with `join_next().await`, and
  `BackendScheduler::drained` awaits replies with no deadline. The `Shutdown`
  broadcast is published only after those waits, and `EventBus::shutdown` waits
  for every active scope and reservation.
- `downloads` cancels unfinished tasks in `DownloadCenter::close` but does not
  wait for them to settle, and it publishes no per-task terminal event. A task
  that ignores cancellation keeps its reservation alive and blocks
  `EventBus::shutdown`.
- `content` closes by flipping a flag and cancelling a token without joining
  tasks; content reservations can keep the bus waiting. `workspace-relocation`
  cancels through a caller-owned `AtomicBool` and runs its cleanup outside
  `close_background` cancellation.
- `launching` has no desktop shutdown hook that stops active launches, and the
  frontend detaches launch tasks. `java`, `modpacks`, and `settings` cancel only
  through per-request guards and drain through the scheduler and bus without a
  deadline.
- `bootstrap`, `content-catalog`, `installation`, `instance-settings`,
  `instances`, `observability`, and `java` have no desktop cancel or shutdown
  hook for in-flight work; their gap text states what is bounded per request and
  what is not joined.
- `observability` reporters run on the shutdown thread without their own
  deadline; `EXIT_TIMEOUT` bounds only the final join.

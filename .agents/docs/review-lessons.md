<!-- SPDX-FileCopyrightText: 2026 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->
# Review lessons

Past pull request reviews on this repository repeat a small set of defects: a
boundary that was not held (paths, caches, unknown fields), an ordering that
was not decided (races, cancellation, shutdown), or a failure that had nowhere
to go (swallowed errors, lost logs, unbounded queues). This page turns those
findings into rules an author checks before requesting review and a reviewer
cites in a comment.

Each rule has a stable identifier, `P-01` to `P-22`, and clauses marked
**MUST** or **SHOULD** with the means that enforces them: a type, a hook, a
test or review. The identifier is for citation, not priority. Where an owning
document already defines the contract, that document stays authoritative and
this page records the review lens and the failure it prevents. The adjudicated
rulings at the end record decisions already made in review; cite them instead
of reopening the question.

## Using this page

- Before requesting review, check the rules that touch the changed code and
  confirm the matching items in
  [development-standard.md](development-standard.md).
- In review, cite the rule identifier and the clause, for example
  `P-03: cache reuse needs a verified digest`. A finding that cites a rule is a
  request for a change or an explicit `N/A` reason, not a preference.
- When a rule cannot be followed, say why in the PR description and update this
  page in the same PR if the rule itself is wrong.

## A. Security and data integrity

### P-01 Paths and symbolic links

Any path built from external input (instance name, version name, save name,
URL, configuration value) is normalized and asserted to stay inside its owning
root before it is read, written, removed or renamed. Directory scans reject
symbolic links and junctions, and deletion only touches entries this operation
created.

- **MUST** (type and hook). Filesystem operations go through the typed roots
  and managed files from Storage (`DataDir`, `ManagedFile`); a path joined from
  external input is never passed to `fs::*` directly. Scans use
  `symlink_metadata` and skip `is_symlink()` entries instead of canonicalizing
  through a link before deciding. Deletion only acts on entries this operation
  created and can prove belong to its root; no recursive cleanup of unknown
  directories.
- **MUST** (tests). Every path rule has at least one out-of-root negative case:
  `..`, an absolute path, a symbolic link, a case variant, and a Windows
  junction.

Seen in #121, #13, #77, #73. Owning documents:
[filesystem-paths.md](filesystem-paths.md) and the Security boundary checklist
in [development-standard.md](development-standard.md).

### P-02 Security and credentials

A credential is visible only to the module that issues the request. Executable
artifacts are verified before they run, and mirrors may change the transport
but not the bytes.

- **MUST** (types and hook). Credentials use `Secret<T>`, whose `Debug` and
  `Display` output `***`; they never appear in `tracing` fields, error context,
  command-line arguments, child-process environments (use
  `storage::sanitize_child_environment`), installer processors, CDN query
  parameters, or UI state. CI adds a secret scan (regular expressions plus known
  prefixes) that fails the check on a hit.
- **MUST** (hook). Executable artifacts (JAR, native library, installer, Java
  runtime) verify a SHA-1 or SHA-256 digest or a signature before first
  execution. A mirror may replace only the transport, never the content digest.
  Third-party preview and description image requests must not reach loopback or
  private network ranges.

Seen in #26, #49, #22, #16, #42, #134. Owning documents:
[crates.md](crates.md) (CurseForge key, observability redaction) and the
Security boundary and Observability checklists in
[development-standard.md](development-standard.md).

### P-03 Cache and verification

A cache hit must be provable from content, not from a file existing or a size
matching. A half-written entry is recognizable as incomplete, and an entry that
fails verification is removed and fetched again.

- **MUST** (hook and review). Every cache entry carries a verifiable integrity
  credential: a digest, a length and a completion marker, none of them omitted.
  The entry is reused only after that credential verifies. A failed verification
  removes the entry and fetches it again; no trust-then-repair.
- **MUST**. Writes go temporary file, flush to disk, atomic rename (for
  documents, `storage::write_atomic`), completion marker. A directory left by
  an interrupted write is recognized as incomplete on the next start.
- **SHOULD**. A verification failure is logged without sensitive paths, and a
  failing path does not force a full rescan on every open; remember the failure
  or fall back to verifying on demand.

Seen in #121, #14, #13, #128, #131. Owning documents:
[filesystem-paths.md](filesystem-paths.md) (Partial downloads) and the
Cache and disk I/O checklist proposed in #258.

### P-04 Compatibility and migration

A persisted document written by a newer build must survive a round trip through
an older one. Unknown fields and unknown enum values are preserved, not
rejected and not downgraded.

- **MUST** (hook and review). Persisted structures do not reject unknown fields
  with `deny_unknown_fields`; they carry `#[serde(flatten)] extra` (or an
  equivalent) and write it back unchanged. Unknown enum values round-trip
  through an `Other(String)` variant; no `unwrap_or_default()` downgrade.
- **MUST**. A structure change goes through a migration marked
  `#[compat(reason = "...", remove_when = "...")]`, or `#[compat_scope]` for
  fields, variants and match arms. Migrations are idempotent and re-entrant, and
  old data is readable before and after the migration.
- **SHOULD**. One document format has one definition (a single schema source),
  never two copies that drift apart. A contract schema reserved for a later
  phase says "no consumer yet" in its document and is covered by a test that
  asserts the reservation has no consumer yet.

Seen in #116, #196, #43, #45, #34, #78. Owning documents: the Persistence and
migration checklist in [development-standard.md](development-standard.md) and
the compatibility policy in [AGENTS.md](../../AGENTS.md).

### P-05 Data and persistence

A logical change that spans several files or directories is all or nothing.
Cleaners delete only what they created, and a data-root switch is one explicit
state transition.

- **MUST** (review). Multi-file writes commit as a group: write the `.tmp` files
  or a snapshot directory first, replace only after all succeed, roll back on
  failure. Never delete while writing.
- **MUST**. Cleaners are allowlisted: they delete only entries that match their
  own naming convention (prefix, UUID, timestamp) and sit under their own root,
  never unknown files that look redundant. Renames handle case-only changes
  (rename to a temporary name first) and a cross-volume failure.
- **SHOULD**. Switching the data root runs one complete migration with
  verification at the entry point, refuses concurrent writes while it runs, and
  leaves the old root usable on failure.

Seen in #116, #136, #130, #73, #48, #12, #128. Owning documents:
[filesystem-paths.md](filesystem-paths.md) and the Persistence and migration
checklist in [development-standard.md](development-standard.md).

## B. Concurrency, cancellation and failure propagation

### P-06 Concurrency and races

Shared mutable state across an `await` or a thread is versioned. An older task
that finishes late discards its result instead of overwriting a newer one.

- **MUST** (hook and review). Every read-modify-write sequence runs inside one
  lock or one transaction; never read under a lock, release it, then write. A
  write-back across an `await` carries a version or generation, compares it
  before writing, and discards a stale result with a log line.
- **MUST**. Starting a long-running task returns a cancellable handle and
  records its epoch or generation. Starting a new task invalidates the results
  of older ones; last-writer-wins is not enough.
- **SHOULD**. In-process concurrency limits come from
  [`config/parameters.toml`](../../config/parameters.toml); no unbounded
  `spawn` or `buffer_unordered` by default.

Seen in #65, #91, #136, #16, #48, #66, #169. Owning documents:
[crates.md](crates.md) (generations, panel subscriptions) and
[configuration.md](configuration.md).

### P-07 Cancellation and shutdown

Cancellation and shutdown are awaitable, observable and final. After either,
no side effect runs; cancellation is reported as cancelled, not as a failure.

- **MUST** (hook and tests). Every service registers its complete lifecycle
  hook set in `config/lifecycle.toml`, and shutdown is awaitable with a
  deadline from `config/parameters.toml`. After shutdown no event is dispatched
  and no file is written. Cancellation and failure use different error variants
  or outcomes: `Cancelled` is not `Failed`.
- **MUST**. Check the cancellation token before each side effect (file write,
  event publish). Work already past its point of no return reports completed
  rather than cancelled.
- **SHOULD**. A shutdown test asserts that resources are released (handles,
  threads, child processes, temporary files), not only that the function
  returned.

Seen in #69, #31, #40, #67, #70, #255, #136. Owning documents:
[lifecycle.md](lifecycle.md) and the Lifecycle and Cancellation safety
checklists in [development-standard.md](development-standard.md).

### P-08 Error handling

No error is swallowed. Every error has a destination: returned, logged with a
degraded state, or shown to the user as an actionable message.

- **MUST** (hook). No `let _ =` on a `Result`, no `.ok()` that discards an
  error, no empty `catch`. Errors use `thiserror` with `#[source]` to keep the
  cause chain, and a conversion across layers never drops the original error.
- **MUST** (hook). A user-facing error distinguishes cancellation, timeout,
  network failure, verification failure, permission failure and disk failure,
  and its message states the next action. Never map an unclassified error to
  "cancelled" or "unknown".
- **SHOULD**. Event and task boundaries record failures with the task id and
  phase, and an early failure is not lost because a buffer is not initialized
  yet.

Seen in #66, #30, #65, #63, #103. Owning documents: the Error handling and
Observability checklists in [development-standard.md](development-standard.md).

### P-09 Resource limits and backpressure

Every collection, queue, cache, concurrency limit, retry count and log buffer
has an upper bound. Reaching the bound is observable; it never silently drops
work or exhausts memory.

- **MUST** (hook). Every `Vec`, `HashMap`, channel, semaphore and retry loop has
  an explicit limit registered in
  [`config/parameters.toml`](../../config/parameters.toml) and covered by
  `pnpm config:check`; no magic numbers.
- **MUST**. Reaching the limit produces an observable result (a `Busy` or limit
  error, or a bounded backpressure wait). Nothing is silently dropped, and a
  guard does not stop working because its counter overflowed.
- **SHOULD**. A derived capacity (heap size, concurrency) is compared with the
  real memory and CPU and clamped into a safe range.

Seen in #19, #34, #73, #65, #169. Owning documents:
[configuration.md](configuration.md) and the Hot-path performance checklist in
[development-standard.md](development-standard.md).

### P-10 Download and network

One download request locks one version: checksum, file name and source stay
bound together. Retry and fallback are explicit policies, not loops.

- **MUST** (tests). A download task binds one version identity and checksum.
  The retry policy is an explicit classification (retryable status codes,
  network errors, timeouts) with a maximum attempt count and backoff; no bare
  `loop {}` and no unbounded retry.
- **MUST**. Resume verifies `Content-Range`, the total length and the digest.
  When the server does not support ranges, download the whole file again
  instead of stitching parts.
- **SHOULD**. A mirror or source fallback has a condition (only after a 404 or a
  checksum failure) and records why it switched. Older servers (HTTP/1.0, a
  missing checksum) have dedicated test cases.

Seen in #15, #30, #28, #194. Owning documents: [downloads.md](downloads.md) and
[download-protocol.md](download-protocol.md).

## C. Gates and verification

### P-11 Tests and verification

A test verifies behavior, not existence. Every gate, policy or guard rule ships
with both a case that passes and a case that must fail.

- **MUST** (hook and review). Any new check rule (lint, ratchet, script, policy
  test) ships with at least one sample that must pass and at least one that must
  be rejected. A rule without a negative case is unfinished.
- **MUST**. Rule input parsing covers the legal writing variants: multi-line
  forms, comments, macros, inline tables and different quoting. Input the rule
  cannot parse counts as rejected, never as passing.
- **MUST** (tests). Every behavior change ships with independent positive and
  negative tests: one case proves the expected behavior and one proves the
  rejected, invalid, or opposite case. Tests are the specification for the
  behavior; see P-22.
- **SHOULD**. A test exemption lists its reason and scope case by case; no
  blanket exemption by directory or depth. Assertions on behavior come before
  assertions on strings.

Seen in #75, #123, #68, #190. Owning documents: [tests/AGENTS.md](../../tests/AGENTS.md)
and the Tests and reproduction checklist in
[development-standard.md](development-standard.md).

### P-12 CI and build

A green CI run means the checks really ran. Every job is self-contained, a
required check cannot be skipped silently, and release jobs prove the artifact
runs.

- **MUST** (hook). Every job checks out the repository and sets up its own
  toolchain; no job depends on an artifact directory from an earlier job. An
  `if:` condition may not skip a required check; a skipped required check counts
  as failed.
- **MUST**. Release and packaging jobs run an executable smoke test (exec gate)
  and verify checksums. A cache key includes the compiler or toolchain version,
  and a cache must not change build output; keep incremental compilation
  disabled in cached CI.
- **SHOULD**. An aggregate result job depends on every sub-job and reads its
  conclusion; any required sub-job failure fails the aggregate.

Seen in #37, #92, #39, #244. Owning documents: the
[before-opening-a-pull-request section](../../CONTRIBUTING.md#before-opening-a-pull-request)
and `.github/workflows`.

### P-13 Dependencies and version pinning

A dependency upgrade is one kind of change per pull request. Major upgrades and
security patches do not share a PR, and a grouped upgrade that breaks several
checks is split instead of patched in place.

- **MUST** (hook). A grouped upgrade PR that touches a major version is split
  or rejected. `.github/dependabot.yml` writes an `ignore` entry for each known
  incompatible range (for example `typescript >= 7.0.0` and `vstd`, which must
  move with the pinned Verus toolchain) and the documentation records the reason
  and the condition to recheck it.
- **SHOULD**. A crate tied to an external toolchain is upgraded together with
  that toolchain and linked in the dependabot configuration. Feature-flag
  combinations enter the CI matrix, at least one debug-only build and one
  default build.

Seen in #54, #51, #212, #231, #103. Owning documents: the Dependency change
checklist in [development-standard.md](development-standard.md),
[`Cargo.toml`](../../Cargo.toml) and [`deny.toml`](../../deny.toml).

### P-14 Code quality

A literal that someone may tune has a name, a unit and a place in the
configuration registry. Unused surface and duplicated decisions are removed
rather than left behind.

- **MUST** (hook). Timeout, capacity, limit and retry-count literals are named
  constants registered in [`config/parameters.toml`](../../config/parameters.toml).
  `clippy::dead_code` and unused exports are denied in CI; ESLint runs with
  `--max-warnings=0`.
- **MUST** (review). Program code contains no comments; behavior is protected
  by independent positive and negative tests rather than comments. See P-22.
- **SHOULD**. A new `pub` item has a caller or a test, otherwise it is not
  exported. The same decision logic written twice becomes a named function.

Seen in #25, #31, #15, #21, #79. Owning documents:
[configuration.md](configuration.md), [`clippy.toml`](../../clippy.toml) and the
Hot-path performance checklist in [development-standard.md](development-standard.md).

### P-15 Logging and observability

A log write either succeeds or reports failure. Every module, worker and early
startup failure reaches the same pipeline, and no log line carries a local path
or a credential.

- **MUST** (tests). A log sink flush returns its real result: a dropped-record
  count above zero is a failure or a warning. A failed write can retry or
  reopen the file. Early-startup and worker errors enter the main log pipeline
  with the same sink and format.
- **MUST**. Log fields are redacted (user directories, credentials, tokens),
  and retention and total-size limits are registered in
  [`config/parameters.toml`](../../config/parameters.toml).
- **SHOULD**. A protection counter handles overflow and enters a conservative
  mode instead of stopping to protect.

Seen in #73, #76, #63, #103. Owning documents: [crates.md](crates.md)
(observability) and the Observability checklist in
[development-standard.md](development-standard.md).

## D. Experience, documentation and architecture

### P-16 UI and state

A list has one state machine. An asynchronous result belongs to the request that
started it, and the UI thread never waits on disk or CPU work.

- **MUST** (review). List state is one enum (Loading, Ready, Empty, Failed). A
  successful refresh returns to Ready and clears the error banner. An async
  result carries a request id or epoch and is dropped when stale.
- **SHOULD**. Keyboard focus and selection survive a list rebuild. GPUI
  `set_items()` keeps the selection by value, so do not save and restore it by
  hand. The UI thread never reads disk, hashes or decodes synchronously; heavy
  work runs as a background task with progress.
- **SHOULD**. Previews and image rendering have size and pixel limits and load
  on demand.

Seen in #33, #66, #74, #87, #42, #147, #152. Owning documents:
[skills.md](skills.md) and the UI consistency checklist in
[development-standard.md](development-standard.md).

### P-17 Internationalization

Parsing a language value always yields a result. An unknown value falls back to
the default without being written back, and a language switch updates every
mounted view.

- **MUST** (tests). Language value parsing is total: every input has a result.
  An unknown value falls back to the default, is not written back, and does not
  lose the original value. Switching the language re-renders every mounted view,
  including open dialogs and hover hints.
- **SHOULD**. New text ships in zh-CN and en-US, the only supported locales, and
  no Chinese string is hardcoded. CJK fonts declare a fallback chain. A variant
  such as zh-TW never maps directly to Simplified resource names.

Seen in #43, #19, #45, #165, #221. Owning documents: the UI consistency
checklist in [development-standard.md](development-standard.md).

### P-18 Documentation and commits

Code, documents and release notes change in the same commit. Program code
carries no comments (P-22). A constant, default or behaviour description that
disagrees with the implementation is a defect.

- **MUST** (hook). Commit messages pass the repository's commit checks
  (`scripts/check-commit-subject.ts` and `scripts/check-commit-message.ts`):
  Conventional Commit type whitelist, scope and spelling, plus
  `Signed-off-by:` and `Assisted-by:` trailers. Missing trailers reject the
  merge.
- **MUST** (review). The same commit updates affected documents and release
  notes: a changed constant updates the owning document that describes it, a
  changed behaviour updates the document that describes it, and a renamed log
  field updates the document and any probe that names it. Program code contains
  no comments to update.
- **SHOULD**. Contributor-facing documentation (skills, guides) states when to
  use it and when not to, not only the steps.

Seen in #76, #25, #29, #57, #242. Owning documents:
[CONTRIBUTING.md](../../CONTRIBUTING.md#commit-conventions) and the Delivery
section of [AGENTS.md](../../AGENTS.md).

### P-19 Launch and runtime

Version and runtime selection is resolved once and passed down. Discovery and
limits account for each platform's real layout.

- **MUST** (tests). Selecting a loader version, game version, build or Java
  runtime comes from one resolver that asserts the compatibility matrix and
  returns a clear error; no call site derives the choice again.
- **SHOULD**. Java discovery covers each platform's standard locations and
  matches the architecture explicitly. Memory limits are compared with physical
  memory and clamped. The temporary directory is probed for executability, with
  a fallback and a clear message when it is mounted `noexec`.

Seen in #14, #32, #34, #31. Owning documents: [crates.md](crates.md) and
[minecraft-instance-layouts.md](minecraft-instance-layouts.md).

### P-20 Architecture and boundaries

Dependency direction is enforced by crate boundaries, not by convention. A
compatibility alias or a reserved contract states its removal condition or its
phase.

- **MUST** (hook). The frontend does not depend on filesystem, registry or
  storage implementations; every read and write goes through a facade trait or
  the owning service. A provider-specific ability is exposed only through a
  capability query, never a `match provider` in a shared component.
- **SHOULD**. A compatibility alias carries
  `#[compat(reason = "...", remove_when = "...")]` (or `#[compat_scope]`), and a
  reserved schema states its phase and enable condition in the documentation and
  a test that asserts the phase or enable condition.

Seen in #14, #34, #32, #64, #94, #116. Owning documents: [crates.md](crates.md)
and `pnpm architecture`.

### P-21 Process and gate governance

A measurement gate counts only what this change introduced. A baseline or
ceiling change is reviewed on its own.

- **MUST** (review). A ratchet or quota baseline change is a separate commit
  with the reason and impact in its description, never mixed into a feature
  change.
- **SHOULD**. A metric counts only items this diff introduces and filters by PR
  ownership. Raising a ceiling needs two maintainers to confirm.

Seen in #91, #92, #75. Owning documents: the Verification section of
[AGENTS.md](../../AGENTS.md), [`tests/ci-ratchet.toml`](../../tests/ci-ratchet.toml)
and [CONTRIBUTING.md](../../CONTRIBUTING.md).

## E. Code comments and behavior tests

### P-22 Code comments and behavior tests

Program code contains no comments. Behavior changes are protected by
independent positive and negative tests instead of comments that describe what
the code is supposed to do.

- **MUST** (review and hook). Program code contains no comments: no explanatory,
  time-sensitive, to-do, commented-out, or function- or method-bound comments.
  Only mandatory SPDX licence headers and machine-readable directives required
  by the build or linter are allowed; they are not explanatory comments. Intent
  is expressed through names, types, parameters, and structure, and rationale
  belongs in the commit message, PR description, or owning document.
- **MUST** (tests). Every new or changed behavior has independent positive and
  negative tests: at least one test asserts the expected behavior and at least
  one asserts the rejected, invalid, or opposite case. Each test sets up its
  own state, can run alone, and fails when the behavior changes.
- **SHOULD**. A changed program file removes explanatory comments it touches
  instead of updating them, and moves any requirement carried by a comment into
  a type, a test, or the owning document.

This rule supersedes the earlier guidance that comments explain only non-obvious
reasons in [AGENTS.md](../../AGENTS.md), the comment guidance in
[zed-rules.md](zed-rules.md), and the policy in
[comment_policy.rs](../../tests/tests/policy/comment_policy.rs). Those references
remain until a separate Rust change rewrites or removes them; this rule and the
Code comments and tests checklist in [development-standard.md](development-standard.md)
take precedence.

Recorded in #258. Owning documents: the Code comments and tests checklist in
[development-standard.md](development-standard.md) and [AGENTS.md](../../AGENTS.md).

## Adjudicated review rulings

These decisions have already been made in review. Cite the ruling and its
evidence instead of reopening the question; a change to a ruling is a
documentation change with its own PR.

| # | Ruling | Evidence | Recorded in |
| --- | --- | --- | --- |
| 1 | The launcher runs as a single instance. It does not guard against two launcher processes, so concurrency guarantees are in-process only. | #45 | P-06 |
| 2 | GPUI `set_items()` keeps the selection by value. Do not save and restore selection by hand after a list rebuild. | #45 | P-16 |
| 3 | Rust tests live under `tests/`; Node tests live beside their script in `scripts/` or under `tests/scripts/`. | #120, #123 | [tests/AGENTS.md](../../tests/AGENTS.md) |
| 4 | `shared/i18n` keeps its tests in `src/tests.rs` so the crate can be copied and tested independently. This is the documented exception to rule 3. | maintainer reply | [tests/AGENTS.md](../../tests/AGENTS.md) |
| 5 | The root build command already filters the host platform in `scripts/desktop.ts`. A bare `turbo` run is for graph validation only. | #112 | [CONTRIBUTING.md](../../CONTRIBUTING.md) |
| 6 | The worker images are compile-time inputs and must be prepared through `node scripts/desktop.ts exec`. | #112 | [CONTRIBUTING.md](../../CONTRIBUTING.md) |
| 7 | Phase 1 is an intentional breaking change: old accounts and credentials stay in the legacy namespace with no compatibility fallback. | #115 | P-04, P-20 |
| 8 | A contract reserved for a later phase (for example the rollout document in #116) keeps its schema without a consumer and is marked "no consumer yet". | #116 | P-04, P-20 |
| 9 | The installer archive size limit is deferred. No fixed clause is recorded here until it is decided. | maintainer reply | this table |
| 10 | A multi-line git trailer does not reproduce on Git 2.56.1: `git interpret-trailers --parse` already unfolds continuation lines. It is excluded from the rules. | maintainer test | P-18 |
| 11 | `Signed-off-by` and `Assisted-by` are required by `AGENTS.md` and the local hooks, but CI does not enforce them yet; #45 and #57 both missed them. Adding the CI hook is the open follow-up. | #45, #57 | P-18 |

Other points that came back in review more than once:

- Repeating progress and snapshot notifications use a latest-value mailbox, which
  is for progress only; it is not a queue for results or events (see
  [crates.md](crates.md)).
- Cargo commands run through `node scripts/desktop.ts exec` so workspace builds,
  Clippy and tests start from the same entry point.
- A change to gpui itself (including its benchmark and test harnesses) always
  gets a `- [GPUI] Improved ...` release note, even when nothing is user-facing,
  because GPUI is consumed as a library.

<!-- SPDX-FileCopyrightText: 2026-2027 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->
# Review lessons

Past pull request reviews on this repository repeat a small set of defects: a
boundary that was not held (paths, caches, unknown fields), an ordering that
was not decided (races, cancellation, shutdown), or a failure that had nowhere
to go (swallowed errors, lost logs, unbounded queues). This page turns those
findings into rules an author checks before requesting review and a reviewer
cites in a comment.

Each rule has a stable identifier, `P-01` to `P-46`, and clauses marked
**MUST** or **SHOULD** with the means that enforces them: a type, a hook, a
test or review. The identifier is for citation, not priority. Where an owning
document already defines the contract, that document stays authoritative and
this page records the review lens and the failure it prevents. The adjudicated
rulings at the end record decisions already made in review; cite them instead
of reopening the question. Rules P-01 to P-21 also carry increments taken from
the historical pull request reviews of the Axolotl 1 repository, marked as
Axolotl 1 evidence with their pull request numbers; those increments refine the
existing rule and do not add new identifiers.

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

- **MUST** (hook). Temporary staging files and directories use `0700`
  permissions and unpredictable random names through `tempfile` or `TempDir`;
  predictable names in a shared temporary directory are forbidden, especially
  for scripts or packages run with elevated privileges. Archive extraction
  preflight rejects symbolic links, hard links, FIFOs, and device files, path
  checks happen at open time (`O_NOFOLLOW` or a directory file descriptor)
  instead of check-then-open, exported or downloaded targets cannot escape the
  instance directory or overwrite an arbitrary file, and invalid platform file
  names are rejected before generation.

Axolotl 1 evidence: #495, #907, #1016, #408, #694, #486, #1172, #1052.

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

- **MUST** (hook). Redaction and export sanitising fail closed: when the
  redaction function cannot run, it returns an error or omits the data instead
  of returning the original text; support bundles, logs, and telemetry exports
  strip tokens, absolute paths, and account identifiers by default; deleting an
  account deletes its credentials, and a cleared sign-in proof no longer works.
  Log prefixes are truncated by a byte budget that backs off to a character
  boundary and never panics.
- **MUST**. Imported settings, instances, or theme packages are untrusted
  input: import never executes embedded commands or hooks, never writes to a
  path the user did not select, never applies without the confirmation warning,
  and never reads a whole archive into memory before checking its size. An
  interrupted import is not re-queued, export is complete enough to re-import,
  and a failed export never overwrites the target file.

Axolotl 1 evidence: #534, #942, #724, #1011, #1034, #1053, #399, #379, #1052, #1171, #1057, #1095.

Seen in #26, #49, #22, #16, #42, #134. Owning documents:
[crates.md](crates.md) (CurseForge key, observability redaction) and the
Security boundary and Observability checklists in
[development-standard.md](development-standard.md).

### P-03 Cache and verification

A cache hit must be provable from content, not from a file existing or a size
matching. A half-written entry is recognizable as incomplete. An entry proven
invalid is removed and fetched again; an entry that merely cannot be read is
kept and reported unavailable, because a transient failure is not proof of
corruption.

- **MUST** (hook and review). Every cache entry carries a verifiable integrity
  credential: a digest, a length and a completion marker, none of them omitted.
  The entry is reused only after that credential verifies. Content proven
  invalid (malformed format, digest mismatch, wrong length) is removed and
  fetched again; no trust-then-repair. A verification that cannot complete
  (permission denied, file in use, transient I/O error) keeps the entry, marks
  it unavailable for this attempt, and retries later instead of deleting it as
  corrupt. A negative test proves a permission error does not delete the entry.
- **MUST**. Verification strength matches the path. List, count, and
  startup-index hot paths perform only bounded checks (a fixed-length magic or
  signature prefix, or the digest and generation recorded with the write
  transaction) and never read a whole file into memory only to validate it;
  the full digest check runs when the file is actually loaded or used. Both
  tiers share one rule implementation, and the recorded digest or generation
  is read and updated inside the same lock or transaction.
- **MUST**. A disk cache shared across processes or launcher versions
  coordinates repair and eviction across processes: lock per cache entry,
  re-verify inside the lock before deleting or replacing, protect entries in
  use by another process with a lease or equivalent, and fall back to an
  independent temporary directory when the lock is busy instead of blocking or
  force-deleting. This bounds adjudicated ruling 1: single-instance
  concurrency guarantees cover launcher-owned state, not a cache other
  processes or versions also read.
- **MUST**. A lazily initialized in-memory cache (`OnceLock`, `OnceCell`,
  `LazyLock`, or equivalent) stores only successful results. A failure is not
  written into the cache and the next call retries; suppressing
  repeated-failure cost uses an expiring or explicitly invalidated failure
  state, never an immutable permanent cell. A test covers a first failure
  followed by a successful retry.
- **MUST**. Writes go temporary file, flush to disk, atomic rename (for
  documents, `storage::write_atomic`), completion marker. A directory left by
  an interrupted write is recognized as incomplete on the next start.
- **SHOULD**. A verification failure is logged without sensitive paths, and a
  failing path does not force a full rescan on every open; remember the failure
  or fall back to verifying on demand.

- **MUST** (hook). A content-addressed object is verified on every hit: recheck
  its content hash (for example SHA-512) or rely on a provably immutable
  object. Path existence, size, mtime, or inode are not proof that a file is
  unchanged, and a fast path that trusts the database hash without a disk check
  needs a provable invalidation condition. Content reused across instances is
  never shared through a writable hard-linked inode unless writes are
  copy-on-write; case-conflict detection follows the filesystem's case
  semantics, and path separators are normalized per platform.

Axolotl 1 evidence: #664, #694, #948, #909, #447.

Seen in #121, #14, #13, #128, #131, #221, #264. Owning documents:
[filesystem-paths.md](filesystem-paths.md) (Partial downloads) and the
Cache and disk I/O checklist in [development-standard.md](development-standard.md).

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

- **MUST** (hook). A SQLite migration moves or copies the `-wal` and `-shm`
  companion files with the database, never the main file alone; a migration
  that fails after creating a table rolls back instead of leaving a half
  migration; the default database path follows the data-directory environment
  variable. The downgrade mapping is generated from, or validated against, the
  same migration list so duplicate keys, missing keys, or wrong timestamps fail
  the check instead of being written by hand, and the script finds the database
  from the actual build or data-directory suffix rather than guessing the
  default.

Axolotl 1 evidence: #529, #539, #592, #1001, #548, #664.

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

- **MUST** (hook). When settings exist as both row records and a JSON document,
  writes have one atomic path: a missing document key does not make the row
  value ignored, a row write does not erase an uncommitted document edit, a
  newer document is not overwritten by an older row, deployment defaults stay
  distinguishable from user values, and a field type change migrates the old
  document. A failed first-run or onboarding write does not enter a later
  snapshot, and a credential is deleted when the user did not choose to
  remember it.
- **MUST**. Rollback returns only to a snapshot created by the operation itself
  and never overwrites newer data produced after that snapshot; restoring a
  snapshot does not restore a revoked permission or authority. Deleting an
  old-format instance first completes a recoverable backup and leaves the files
  untouched when the backup fails. Backups are verifiable and have a retention
  policy, and restore preserves unknown fields instead of dropping them.

Axolotl 1 evidence: #936, #1026, #1038, #1042, #1046, #1052, #1189, #1095, #1005, #997, #1039, #1239.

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

- **MUST** (hook and tests). Every read-modify-write value (settings,
  favourites, mappings, appearance, cache index) uses a single write queue or a
  version or generation compare-and-swap; a late response from an older
  request never overwrites a newer state, a startup concurrent write does not
  bypass the serialization, and registering and unregistering a watcher use the
  same lock over the whole lifetime. Background loops keep their deadline and
  retry limit, and delivering the same job concurrently produces no duplicate
  side effect.

Axolotl 1 evidence: #614, #936, #942, #961, #967, #968, #1030, #1042, #1052, #1039, #1176, #1267, #1279.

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

- **MUST** (hook and tests). One instance or content item has at most one
  change job at a time, keyed by instance and content rather than by job id;
  paused jobs still count as active. After cancellation a job writes nothing to
  disk, is not reported as interrupted or failed, and is not re-queued by
  recovery; cancelling during a preview also rolls back the instance it
  created. An interrupted install returns to a definite state on restart
  (completed, retryable, or rolled back), a partial failure does not mark valid
  files as corrupt, and rollback covers a dropped future, not only an `Err`
  return.
- **MUST**. Cancellation of a blocking task (`spawn_blocking` or a thread-pool
  job) is passed explicitly to the blocking work because dropping a future does
  not stop it; the result distinguishes cancelled from a missing dependency or
  a failure, and a timeout that only ends the wait does not release the lock,
  delete the temporary directory, or remove the job from the active set. The UI
  does not add a shorter absolute timeout that leaves the task running in the
  background.

Axolotl 1 evidence: #591, #664, #694, #740, #996, #999, #1000, #1003, #1158, #1335, #1354, #1359, #650, #1180, #643, #1095.

Seen in #69, #31, #40, #67, #70, #255, #136. Owning documents:
[lifecycle.md](lifecycle.md) and the Lifecycle and Cancellation safety
checklists in [development-standard.md](development-standard.md).

### P-08 Error handling

No error is swallowed. Every error has a destination: returned, logged with a
degraded state, or shown to the user as an actionable message.

- **MUST** (hook). No `let _ =` on a `Result`, no `.ok()` that discards an
  error, no empty `catch`, and no empty `if result.is_err() {}` branch.
  Errors use `thiserror` with `#[source]` to keep the
  cause chain, and a conversion across layers never drops the original error.
- **MUST**. An error that is intentionally not handled has exactly one
  sanctioned form: `axlauncher_expected_discard::discard_expected(result,
  DiscardReason::…)`, which counts the discard under a typed reason code
  (`receiver_gone`, `entity_gone`, `best_effort_cleanup`,
  `wake_already_pending`, `observer_panicked`, `infallible_format`,
  `credential_strip_unsupported`, `best_effort_timeout`, `watch_sender_gone`,
  `score_saturated`, `event_publish_best_effort`, `cache_write_best_effort`,
  `background_task_failed`, `queue_full`, `log_write_best_effort`). Counts
  are mirrored into `discard.*` metrics by
  `Metrics::sync_discard_counts`. A new reason is added as a `DiscardReason`
  variant with its cause and deciding condition recorded here in the same
  change, never as a free-form string, an explanatory comment, or a silent
  drop. Converting a `Result` to `Option` with `.ok()` where the `Option`
  is used is not a discard.
- **MUST** (hook). A user-facing error distinguishes cancellation, timeout,
  network failure, verification failure, permission failure and disk failure,
  and its message states the next action. Never map an unclassified error to
  "cancelled" or "unknown".
- **SHOULD**. Event and task boundaries record failures with the task id and
  phase, and an early failure is not lost because a buffer is not initialized
  yet.

- **MUST**. Classification and cause chain survive every layer: parse errors
  are not all folded into one input error, non-HTTP errors are not all reported
  as network errors, an install failure keeps its category, a rollback error is
  not dropped, a poller does not treat a permanent error as retryable, and one
  corrupt row or value does not block startup or the whole read. Empty catches
  record a line, and panic logs have a size limit and rotate.

Axolotl 1 evidence: #106, #315, #408, #671, #694, #495, #650, #895, #1001, #1031, #1052, #993, #996.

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

- **MUST**. Every collection that grows with input (PTY output, log buffer,
  archive entries, import content, preview decoding) has a bound or is streamed;
  reading a whole archive before checking its size is a defect. Quota
  accounting and rejection are atomic under concurrent requests, and a rejected
  request consumes no quota. Pagination and cursors agree with the total
  without duplicates or gaps, and `u64` sums use checked arithmetic.
  Memory-threshold tests must fail when the threshold is crossed.

Axolotl 1 evidence: #521, #907, #961, #1052, #1057, #1068, #1097, #971, #1016, #1171, #694, #1000, #999.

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

- **MUST** (hook). Authentication headers such as `x-api-key` go only to a URL
  with the same origin as the configured service, decided from the actual
  request URL rather than the route configuration; a redirect to a private
  network or another host is rejected. Proxy settings apply consistently to
  every outbound path (update check, downloads, game processes), and proxy
  credentials are never sent to a different proxy; a user-defined host is not
  overwritten by an update. A Range response is accepted only with status 206
  and falls back to a full GET when the server returns 200; circuit breakers
  bucket by status code so one success does not clear a 429 or 503 bucket, the
  connection pool reclaims idle connections, and the order between
  official-source preference and the breaker is explicit.

Axolotl 1 evidence: #300, #281, #664, #671, #673, #1246, #918, #967, #971, #1100.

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
- **SHOULD** (review). A change to platform-conditional code
  (`#[cfg(windows)]`, `#[cfg(target_os = "macos")]`, a platform-specific module,
  or FFI) carries compile or test evidence for that target platform, from the
  matching CI job or a cross-compilation check; a Linux-only pass never counts
  as verification of platform-specific code. Because CI prunes jobs by path and
  platform, the PR Testing section names the target-platform job that ran or
  lists the unrun target check as `unverified` with its impact, and review
  checks a new platform-specific file against its matching CI result.

- **MUST** (tests). A test for a new or changed behavior includes an assertion
  that fails on the old implementation (revert or mutation verification);
  tautological assertions such as a defined check or a type-only assertion,
  wrong expected values, and a copy of the tested logic inside the test are
  forbidden. Tests pass through the real persistence or IPC boundary instead of
  bypassing the storage layer to build state, never modify or delete real user
  data, use a deterministic clock for timing-sensitive behavior, and do not
  hide a setup failure. Rust changes ship with tests, test code passes
  formatting, and the coverage script neither drops nor double-counts.

Axolotl 1 evidence: #1252, #1186, #1052, #1072, #824, #851, #971, #1038, #1152, #1192, #947, #1026, #1079, #1031, #1013.

Seen in #75, #123, #68, #190; platform-target evidence in #263. Owning
documents: [tests/AGENTS.md](../../tests/AGENTS.md)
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

- **MUST** (hook). A workflow triggered by a fork pull request holds no write
  token and cannot bypass the fork restriction through `workflow_dispatch`; a
  write token is never exposed to a script or label controlled by pull-request
  content. Automated updates (dependency refresh, hash update) fail red on
  failure and never overwrite the branch on a failed refresh. A run with zero
  executed tests reports failure, coverage floors and release digest checks
  fail when a required field is missing, and a release job type-checks the
  packaged artifact before packaging. Skipping a required check counts as a CI
  defect.
- **MUST** (hook). A gate workflow runs only a pinned checker: the checker
  code is taken from a fixed blob or commit on the base branch (for example
  with `git cat-file blob`), never from a script or package alias the pull
  request itself can modify. A gate that depends on the pull-request body runs
  in a workflow that also triggers on `edited`, so editing the description
  refreshes the verdict instead of leaving a stale one. A negative test proves
  that modifying the checker script inside a pull request does not change the
  gate outcome.

Axolotl 1 evidence: #381, #549, #672, #737, #741, #906, #1092, #1094, #1066, #934, #1378, #1252.

Seen in #37, #92, #39, #244, #255. Owning documents: the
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

- **MUST** (hook). A new dependency is declared once in the workspace and
  inherited by member crates; a member crate does not pin its own version.

Axolotl 1 evidence: #694.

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

- **MUST** (hook and tests). Command and IPC names, argument names, field
  naming such as camelCase conversion, and enum semantics come from one source
  or are held together by a compile-time or contract test; the UI does not
  hardcode a command name or platform URL. An optimistic-lock revision
  increments on every write, a batch write has no duplicate keys, shared
  constants and URL construction are centralized, callback and slot props are
  typed, and enum `all` and `any` meanings are not mixed.

Axolotl 1 evidence: #664, #694, #742, #876, #916, #922, #1246, #1359, #927, #1069, #1071, #447.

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

- **MUST** (hook and tests). Spans have a registered export and flush path with
  a bounded flush before exit; changing the log level does not silently disable
  trace export; high-frequency progress events aggregate instead of creating a
  span per tick. Exported trace data contains no absolute paths or user
  content, local telemetry is not sent to a remote proxy, and closing
  collection clears buffered data. Log reading handles `\r\n` and UTF-8 split
  across chunks, deduplication and cursors do not assume a prefix or a whole
  buffer, and a log-level change takes effect immediately.

Axolotl 1 evidence: #1235, #1236, #1256, #1271, #436, #452, #673, #1052, #1086, #1359.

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

- **SHOULD** (review and tests). During a transition, measurement, layout, hit
  testing, and painting read the same frame's animation sample: when the shell
  paints an animated navigation width, page layout and hit regions use that
  animated value, never the target layout, so content width and hit areas do
  not jump to the final geometry mid-animation. Tests cover an intermediate
  transition frame.
- **MUST** (review and tests). A control whose visible text collapses or hides
  in a compact, avatar-only, icon-only, or narrow-window state keeps a
  persistent accessible name taken from the selected object or the action
  itself; the name never depends on the visible text node existing. Positive
  and negative tests cover the expanded and collapsed states.
- **MUST** (review and tests). An element rendered more than once in one frame
  under one ancestor element-id path carries a stable unique element id.
  `Label::new` defaults to its call-site id, so a label built in a loop,
  iterator closure, or multi-instance helper sets `.id(...)` from its business
  key, and a label helper serving several call sites is `#[track_caller]` or
  takes an id parameter; a constant element id never repeats by iteration or
  co-rendered instances. The `ui_element_ids` policy test enforces this, with
  allowlist entries recording the ancestor id or branch exclusivity that
  already distinguishes a site. Duplicate ids silently drop accessibility
  nodes in release builds and panic debug builds while assistive technology
  is connected.

- **MUST** (review). A confirmation or danger dialog renders its title,
  buttons, and warning from the snapshot of one selection, not live props;
  optimistic selection, navigation highlight, and filter state share the real
  data source and roll back on failure. An async callback captures the source
  or project that started it instead of reading a mutable global. A dialog has
  an accessible name and a correct focus trap (topmost dialog first, hidden
  controls not focusable, negative tabindex does not break the trap), clipboard
  or copy failure reports back, clearing an input does not become `null` and
  then deserialize into a narrow integer type, and holding a control does not
  toggle an overlay.

Axolotl 1 evidence: #823, #694, #848, #851, #1173, #1186, #690, #1069, #1013, #1172.

Seen in #33, #66, #74, #87, #42, #147, #152; same-frame sampling in #261 and
collapsed-control accessible names in #273. Owning documents:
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

- **MUST** (tests). Locale codes are normalized to the supported list
  (`zh-Hant-TW`, `zh-TW`, and `zh_CN` all resolve to a supported value), and
  parsing returns only a supported value; when only English and Chinese are
  source languages, a missing key has an explicit fallback order and
  Traditional Chinese is not overwritten by Simplified. Switching the language
  refreshes cached or favourite translated titles, the i18n check does not
  treat a fallback translation as passing, keys of deleted pages are removed,
  and the saved language value is not stale.

Axolotl 1 evidence: #92, #351, #355, #399, #694, #1148, #1149, #823, #1098, #833, #818, #989, #1039, #1095, #1165.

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

- **SHOULD** (hook). Examples and command or IPC names in documentation exist
  and run, and documentation is updated in the same pull request as the
  implementation; a script checks the documented names where practical.

Axolotl 1 evidence: #563, #918, #1189, #552, #1286.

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

- **MUST** (tests). A runtime discovery failure reports its reason instead of
  silently falling back to a download; an installed but undiscovered runtime
  has a diagnostic path. Removing a managed runtime deletes only files it
  recorded and never deletes the user's own runtime or unrelated files, and the
  removed runtime is no longer registered or shown in settings. A process
  record carries a start identifier so PID reuse cannot mistake a new process
  for an old one; a user-terminated process is not reported as a crash; the
  game tick does not lose time to a background wait; a world import does not
  run concurrently with a content write; the launcher and the game process use
  the same proxy configuration.

Axolotl 1 evidence: #110, #1180, #1341, #699, #997, #999, #1001, #1246, #712, #1086.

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

- **MUST** (hook). A business module does not write raw SQL and reads or writes
  only through its store; dependencies point from the outside toward the domain
  and never back.
- **SHOULD**. A capability declaration and query are side-effect free: asking
  whether a loader adapter or service supports a capability reads only the
  declared capability set and never triggers a network request, download,
  install, or file write. The capability set is declared once at the adapter's
  single SPI implementation, and the desktop `supports` query and the UI reuse
  that one query entry point instead of keeping a second capability table.
  Tests prove probing performs no network access and a duplicate declaration
  is rejected.

Axolotl 1 evidence: #1001, #923, #876, #988.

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

- **SHOULD** (review). An automation script performs a real dry run before it
  writes, and its failure path leaves the workspace recoverable.

Axolotl 1 evidence: #548.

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
  by the build or a checker are allowed. This includes a function-specific
  `// no-trace: <reason>` consumed by the [instrumentation checker](../../scripts/check-instrumentation.ts).
  State which operation owns the span or why the function needs none. Intent
  is expressed through names, types, parameters, and structure, and rationale
  belongs in the commit message, PR description, or owning document.
- **MUST** (tests). Every new or changed behavior has independent positive and
  negative tests: at least one test asserts the expected behavior and at least
  one asserts the rejected, invalid, or opposite case. Each test sets up its
  own state, can run alone, and fails when the behavior changes.
- **SHOULD**. A changed program file removes explanatory comments it touches
  instead of updating them, and moves any requirement carried by a comment into
  a type, a test, or the owning document.
- **MUST** (review). Before a comment is deleted, its non-explanatory
  information is migrated in the same change: copyright and licence attribution
  for third-party code that actually carries an attribution obligation moves to
  `REUSE.toml`, `NOTICE`, or the third-party component documentation with the
  upstream link and version; formal-verification trust assumptions move to the
  owning document or an executable test or contract; thread ownership, lock
  ordering, and lifetime constraints move to the owning document or a test. The
  PR description lists every migration destination. Inspiration from another
  project and a clean-room reimplementation containing no upstream code create
  no attribution obligation; recording an attribution entry for them, or
  reporting its absence as a compliance loss, is itself an error.
- **MUST** (tests). The comment-policy allowlist matches by complete syntax
  and applicable language, never by prefix alone: an SPDX header matches the
  standard syntax as a whole line, a tool directive counts only in its real
  directive syntax, `// no-trace:` is allowed only where a checker consumes
  it, no free text follows an allowed prefix, and a multi-line licence block
  contains only pure SPDX lines. Lexing covers each language's real syntax
  (template strings, here-docs, JSX text, comments after redirection), and an
  undecidable case fails instead of being silently skipped. Policy tests cover
  directive lookalikes, prose after an allowed prefix, a directive in a
  language that does not consume it, and comment-like text inside syntax.

This rule supersedes the earlier guidance that comments explain only non-obvious
reasons in [AGENTS.md](../../AGENTS.md) and the comment guidance in
[zed-rules.md](zed-rules.md). [comment_policy.rs](../../tests/tests/policy/comment_policy.rs)
enforces this rule and the Code comments and tests checklist in
[development-standard.md](development-standard.md).

Recorded in #258; migration-before-deletion seen in #266 and #268. Owning
documents: the Code comments and tests checklist in
[development-standard.md](development-standard.md) and [AGENTS.md](../../AGENTS.md).

## F. Evidence, verification and review

### P-23 Evidence over self-report

A delivery note or review reply states three things: what was executed, what
was checked, and what remains unverified. A pass claim without a command, an
exit code, and a location is not evidence.

- **Proposal.** Report evidence in three parts: what was executed with its
  command and exit code, what was checked by `file:line`, commit, or remote
  SHA, and what is unverified with its reason and impact. A command that was
  not run is never listed. Attribution separates this change from baseline or
  another author's work, and a failure is compared with an unchanged baseline
  to separate an existing failure from a regression.
- **Why.** Self-report collapses "I ran it" and "it passed" into one claim and
  hides which checks were skipped, so a reviewer cannot reproduce or challenge
  it.
- **Benefit.** Every pass or fixed claim can be checked from the pull request
  alone, and unverified areas stay visible.
- **Recommended decision.** MUST in the PR Testing section and every review
  reply. Report focused tests, package suites, and unrun checks separately; a
  focused pass does not claim a full suite or CI pass, and a defect is only
  claimed prevented when its negative case failed before the fix or under
  mutation verification.

Source: Axolotl 1 `REVIEW.md` §2 Core principles, §6 Opening pull requests,
§7–§8 (A3, A5, C1, E3, E5, E6). Owning documents: Tests and reproduction
checklist and Delivery and review checklist in
[development-standard.md](development-standard.md).

### P-24 Mutation verification

Every new test, guard, gate, policy test, lint, or ratchet rule is proven able
to fail.

- **Proposal.** Temporarily break the protected behavior or input, observe the
  expected failure, restore it, and observe a pass. The temporary break is
  never committed.
- **Why.** A check that never failed may be vacuous or wired to nothing; a
  green run does not show that the check would catch the defect.
- **Benefit.** Each guard has evidence that it catches its failure, so a later
  change cannot hollow it out silently.
- **Recommended decision.** MUST for new guards and assertions; record the
  break, the expected failure message, the restore, and the pass in the PR. A
  guard without a failing case is unfinished, consistent with P-11.

Source: Axolotl 1 `REVIEW.md` §7 Reviewing code changes and §8 Self-review
before delivery (E4), with Axolotl 1 PR evidence #824, #851, #971, #1052,
#1074, #1186. Owning documents: Tests and reproduction checklist, Delivery and
review checklist, and P-11.

### P-25 Review read-only and seven-item coverage

A review request is read-only, and every finding can be checked and
reproduced.

- **Proposal.** The reviewer does not edit the reviewed branch, rewrite its
  commits, or push to a contributor fork; the author applies fixes. Each
  finding gives `path:line`, the problem, a reproduction command, and a
  suggested change. Review covers the seven items: contract and interface,
  error paths, concurrency and races, immutability of applied migrations,
  brand and upstream isolation, i18n and source language, and whether the gate
  really covers the failure and the root cause is fixed. A rejected finding
  cites the code or document that answers it, and a "designed this way"
  decision is recorded in the owning document or PR description so it is not
  raised again.
- **Why.** A reviewer who writes to the branch destroys the author's ownership
  and the review trail; a vague finding such as "looks fine" cannot be
  verified or reproduced, and an unrecorded design decision is raised again on
  the next change.
- **Benefit.** The author keeps control of the branch, and every finding ends
  in a change or a recorded ruling.
- **Recommended decision.** MUST for read-only review, the finding format, and
  the seven-item coverage. Review focus follows the change type: behavior
  changes check contract, boundary, and concurrency; migration changes check
  immutability and the migration test matrix; UI changes check surface
  hierarchy, i18n, and Product Copy. A merge rehearsal uses a side-effect-free
  tree merge (`git merge-tree --write-tree --name-only`) without checking out
  the branch, and an architectural disagreement asks for a proposed design
  before patching.

Source: Axolotl 1 `REVIEW.md` §1–§2 and §6–§7 (A2, A10–A12, C3, C5), with
Axolotl 1 PR evidence #592, #907, #532, #818. Owning documents: Delivery and
review checklist and Security boundary checklist.

## G. Data, settings and observability

### P-26 Migration immutability and test matrix

A migration that has been applied anywhere, including a local development
database, is immutable, and every database upgrade path is tested.

- **Proposal.** Applied migrations are never renamed, reordered, edited, or
  deleted; an error is corrected by a new higher-version migration, and before
  editing a migration file the migration record is checked to confirm it has
  not been applied. A migration with an unknown or mismatched checksum fails
  explicitly instead of being skipped; reconciling a historical checksum
  requires an explicit allowlist, structured validation, and a test. Migrations
  perform local deterministic conversion only: no network access, no
  dependence on caches or remote state, and no process that applies migrations
  automatically is started while a migration file is being edited. The
  migration test matrix covers a fresh database, an upgrade from every
  historical version, malformed or missing optional data, an interrupted
  migration, and post-migration integrity (foreign keys, indexes, removed old
  tables, and provider or account identity). When a downgrade mechanism
  exists, every new migration updates the downgrade mapping and its tests in
  the same change, without an allow-missing bypass flag.
- **Why.** An edited applied migration leaves databases with the same version
  but different contents, so checksums, upgrades, and rollbacks diverge
  silently; without a matrix only the fresh-install path is tested.
- **Benefit.** Every user database follows one deterministic path, and a broken
  migration is caught before release.
- **Recommended decision.** MUST for immutability, checksum failure, local-only
  conversion, the test matrix, and the downgrade mapping when the mechanism
  exists.

Source: Axolotl 1 `packages/app-lib/AGENTS.md` Database Migration Safety,
`CONTRIBUTING.md` data directory and database migrations, and
`scripts/axolotl/check-migrations.mjs` (H1–H3, H5–H8), with Axolotl 1 PR
evidence #529, #539, #592, #548, #664, #1001. Owning documents: Persistence
and migration checklist and P-04.

### P-27 Observability hard rules

Instrumentation is bounded, centralized, and free of user content.

- **Proposal.** Every command handler or entry span uses
  `#[instrument(skip_all, level = "info")]` or the existing observability span
  helpers; a bare `#[instrument]` that records every argument is forbidden, and
  a span declares only bounded attributes. Attribute keys are declared once in
  the observability attribute and event constant module, and call sites never
  pass arbitrary keys. Span attributes, metric labels, log fields, and hook
  observations never contain file paths, URLs, account names, instance names,
  or raw error text; only opaque identifiers and stable classifications are
  recorded. A command span parity test enumerates the registered commands and
  handlers and asserts each has a span. On process exit the observability
  flush waits at most the registered 3-second deadline and then gives up,
  never blocking the shutdown broadcast. Local capture buffers, series, and
  span limits are bounded and registered in `config/parameters.toml`; closing
  capture drops captured data and capture never writes to disk or the network.
- **Why.** A bare instrument records every argument, including paths, URLs, and
  user content; unregistered spans and unbounded exit flushes fail silently or
  stall shutdown.
- **Benefit.** Instrumentation cannot leak user content or be omitted for a new
  command, and shutdown stays bounded.
- **Recommended decision.** MUST for `skip_all`, centralized attribute keys,
  the forbidden-field list, the command parity test, the 3-second exit flush
  parameter, and bounded local capture.

Source: Axolotl 1 `docs/observability.md` and `apps/app/AGENTS.md` Tauri
Command Completion (G4–G10), with Axolotl 1 PR evidence #1235, #1236, #1256,
#436. Owning documents: Observability checklist and [crates.md](crates.md).

### P-28 Settings layering, schema_version and entry points

Settings are layered documents merged per key, versioned only by their key
set, and complete across every entry point.

- **Proposal.** Settings merge per key from the built-in default, the
  deployment document, and the local document, and the local document stores
  only keys that differ from the effective default. `schema_version` is bumped
  only when the key set changes; reading, adopting, or cleaning a document
  never rewrites the version, a write refuses to lower it, and only an explicit
  user operation such as sanitise or import may replace a document. A new
  setting does not add a database column, a SQL mirror, or a migration. Every
  new setting decides and updates the full settings entry points in the same
  change: the settings structure, `config/parameters.toml` when tunable, the
  settings page row, the search index, the command and deep-link key
  allowlist, every locale key, and serialization compatibility. Deleting a
  setting removes those entry points while an unknown key written by an older
  build is still read without error. Changing a default changes only the
  default implementation and never rewrites a local override or triggers a
  data migration. A scoped write declares only the affected domain, a
  deployment-owned key is written locally only on an explicit write, and a
  targeted write rejects a missing or unreadable document. When a settings
  document and core data change in the same operation, the document stage is
  prepared first and committed after the core decision, with rollback on
  failure. When a setting is also stored as a row record, one atomic write path
  keeps the row and document consistent: a missing document key does not
  ignore the row value, a row write does not erase an uncommitted document
  edit, and a newer document is not overwritten by an older row.
- **Why.** Layered settings drift when local documents copy defaults, when a
  version bump follows a value change instead of a key change, when a row
  write and a document write disagree, or when a new setting touches only one
  of its entry points.
- **Benefit.** Settings stay small, forward compatible, and complete across
  UI, search, commands, deep links, and locales.
- **Recommended decision.** MUST for the merge order, `schema_version` rules,
  the no-database-change rule, the entry point list, deletion compatibility,
  default-only changes, scoped writes, prepare-then-commit, and row and
  document projection consistency.

Source: Axolotl 1 `.agents/skills/launcher-settings/SKILL.md` and
`packages/app-lib/AGENTS.md` Data Access Interface (H18–H26), with Axolotl 1
PR evidence #936, #1026, #1038, #1042, #1046, #1052, #1189, #1095. Owning
documents: Settings and schema checklist and Persistence and migration
checklist.

## H. Delivery, brand, copy and deep links

### P-29 Commit and push discipline

A commit explains why, stages only its own paths, and a push is confirmed from
the remote.

- **Proposal.** A commit body explains why the change was made and which
  alternatives were rejected instead of restating the diff. Trailers use only
  the repository vocabulary (`Signed-off-by`, `Co-authored-by`, `Assisted-by`,
  `Suggested-by`, `Reported-by`, `Tested-by`, `Reviewed-by`, `Acked-by`,
  `Fixes`, `Closes`, `Link`, `BREAKING CHANGE`), with names and emails from git
  configuration or the user; no trailer or co-author is invented. Files are
  staged by explicit path; `git add -A` and `git add .` are not used in a
  shared checkout; after committing, `git show --name-only HEAD` confirms the
  file list. Before pushing, the working tree is clean, the gates pass, and
  the remote is fetched. After pushing, fetch again, compare
  `git rev-parse origin/<branch>` with local `HEAD`, and report the remote SHA.
  One commit has one purpose, and documents and implementation are committed
  separately where practical. Already-pushed history is corrected with a
  follow-up commit unless the user explicitly asks for a rewrite after
  confirming no one else references the branch. An in-flight change by another
  author stops the commit for confirmation instead of being included or
  cleaned up.
- **Why.** Multi-agent checkouts share one working tree; broad staging,
  invented trailers, and unverified pushes mix other authors' work into a
  commit and hide whether the remote actually received it.
- **Benefit.** Each commit is attributable, reviewable, and provably on the
  remote branch.
- **Recommended decision.** MUST for staging by path, the trailer vocabulary
  and real identities, the post-commit file check, the three push
  preconditions, and the remote SHA read-back; SHOULD for separating document
  and implementation commits and one-purpose commits.

Source: Axolotl 1 `AGENTS.md` Global Safeguards and Verification and Commits,
`REVIEW.md` §3–§5 and §4 Trailers (B2, B4, B7–B11, B13). Owning documents:
Delivery and review checklist, [CONTRIBUTING.md](../../CONTRIBUTING.md#commit-conventions),
and P-18.

### P-30 Brand and upstream identity isolation, source CJK scan

A fresh brand fails most often through a leftover upstream identity or an
untranslated hard-coded string, so both fail in CI.

- **Proposal.** A brand gate fails on any upstream product name, repository
  path, email address, URL scheme, telemetry endpoint, update source, or
  signing credential in source, and positively asserts this product's name,
  bundle identifier, deep-link scheme, and User-Agent format. A source CJK
  scan fails the check on hard-coded Chinese text in production source; tests,
  locales, announcement catalogs, generated files, and `-zh` assets are
  excluded, and the exclusion list lives with the script. New source files
  carry the SPDX header, upstream files keep their original notice beside the
  added notice, GitHub Actions are pinned to a full commit SHA, and installs
  and builds use `--locked` or `--frozen-lockfile`.
- **Why.** A leftover upstream name, endpoint, or signing credential leaks
  identity, and a hard-coded string never reaches the locale files.
- **Benefit.** Identity leaks and missed translations fail in CI instead of
  reaching a release.
- **Recommended decision.** MUST for the brand gate with positive assertions,
  the CJK scan in CI, SPDX headers, and pinned Actions; SHOULD for keeping the
  CJK exclusion list next to the script.

Source: Axolotl 1 `scripts/axolotl/brand-guard.mjs`, `AGENTS.md` SPDX and
Global Safeguards, and `scripts/axolotl/check-chinese-hardcoded.mjs` (I1, I2,
I6, I8, I9, K16). Owning documents: Security boundary checklist and UI
consistency checklist.

### P-31 Product Copy

Every visible sentence earns its space by helping the user decide, understand a
consequence, or see a result.

- **Proposal.** Every added or changed visible string helps the user make a
  decision, states a consequence, or reports a result; a sentence that does
  none of these is deleted. Product Copy does not describe implementation
  details, internal thresholds, iteration rules, unsupported lists, or
  development notes, and does not hide them in a tooltip. When a limitation
  changes a decision, the related state states the actual consequence briefly;
  uncertainty is not hidden and completeness is not claimed when it is not
  true. Prefer an accurate label, a sensible default, or a direct result state
  over a paragraph explaining a control. Before requesting review, re-read
  every added visible string and delete sentences that only make sense to a
  developer.
- **Why.** Interface text written from the implementation explains the code
  instead of helping the user, and tooltip-hidden details still carry the same
  maintenance cost.
- **Benefit.** Screens stay calm, translated text stays short, and each
  sentence earns its space.
- **Recommended decision.** MUST for the visible-string test and for deleting
  developer-facing sentences; SHOULD for preferring labels and defaults over
  explanatory paragraphs.

Source: Axolotl 1 `standards/frontend/DEVELOPMENT.md` Product Copy (J8).
Owning documents: UI consistency checklist.

### P-32 Deep link security model

A deep link is untrusted input from any web page; it is a navigation
convenience, never a remote control.

- **Proposal.** A deep link is accepted only for this application's own scheme;
  `file:`, `javascript:`, `data:`, and unknown namespaces are rejected.
  Parsing is centralized in one module that emits typed commands, and
  side-effect actions such as launch, install, and join require an explicit
  user confirmation and never skip version, hash, or instance validation.
  Navigation is limited to allowlisted paths, and an unknown path falls back to
  the library or home page. When the external-link setting is off, every deep
  link only informs the user and performs nothing. A privileged deep-link write
  is off by default and needs both gates, a 10-second countdown, an explicit
  risk acknowledgement, and a notification after it is enabled; unknown keys,
  invalid values, and duplicate keys reject the whole request. A never-open
  key list is never exposed: telemetry and privacy switches, proxy and AI
  credentials, array-valued settings, and default account or sign-in state.
- **Why.** An action that runs without confirmation, a navigation path outside
  the allowlist, or a writable secret turns the scheme into a remote control.
- **Benefit.** Deep links cannot silently install, launch, join, or change
  sensitive settings.
- **Recommended decision.** MUST for own-scheme-only parsing, confirmation of
  side-effect actions, allowlisted navigation, the disabled-switch behaviour,
  the two-gate privileged flow, whole-request rejection, and the never-open
  key list; SHOULD for documenting how each action's identifier is obtained.

Source: Axolotl 1 `standards/DEEP_LINKS.md` §1–§4 and §6 (L2, L4, L5, L7–L11).
Owning documents: Security boundary checklist.

## I. Platform boundary and shared foundation

### P-33 Operating-system interoperation through the loaded OS shell module

Operating-system calls belong to the shell module loaded for the target, not to
the features that need the operation.

- **Proposal.** A new or changed OS interoperation calls only the re-exports of
  the OS shell module loaded for the target (`host/windows`, `host/macos`,
  `host/linux`, bound by `axlauncher_host`). No module outside the shell imports
  low-level platform dependencies such as `windows-sys`, `objc2-*`, `libc`,
  `nix`, or `std::os::*`, and no module calls a raw OS API directly. When an
  operation is missing, add it to the loaded OS shell module and re-export a
  typed surface; raw handles, OS types, and private shell dependencies do not
  cross the boundary. Callers never reach around the shell to a dependency it
  owns.
- **Why.** Direct low-level calls scatter target conditionals, lifetimes, and
  unsafe assumptions across features, hide platform behavior from the one
  boundary that owns it, and make the platform contract impossible to audit or
  check.
- **Benefit.** One shell owns each OS operation, features stay portable, and a
  boundary check can reject a bypass before review.
- **Recommended decision.** MUST for new or changed OS interoperation, access
  only through the loaded shell's re-exports, no direct low-level dependency
  outside the shell, and positive and negative boundary tests; SHOULD move an
  existing direct call behind the shell when its file is already being changed.

Source: maintainer direction for Axolotl-2.0, with the platform shells in
`host/` and the ownership rules in [crates.md](crates.md).
Owning documents: Platform and shared layer checklist and
[crates.md](crates.md).

### P-34 Reusable capabilities in the shared layer

A capability used by more than one feature lives once in the shared layer and
is consumed through its public API.

- **Proposal.** Implement a reusable capability once in the shared layer
  (`shared/*`, `frontend/ui`, the domain or SPI crates, or the owning shared
  module) and expose it through its public API. A feature does not duplicate
  that implementation and does not borrow another feature's implementation
  across a feature boundary. Dependencies point from features to the shared
  layer: the shared layer never depends on a feature, and sibling features
  never depend on each other for reusable behavior. When a capability is
  trapped in a feature, lift it to the shared layer in the same change or
  record in the PR why the dependency is genuinely one-way.
- **Why.** Duplicated implementations drift and each copy needs its own fixes,
  while borrowing across a feature boundary creates a hidden dependency that
  the owner cannot change safely.
- **Benefit.** One implementation, one test surface, and one owner; features
  compose a stable shared API instead of copying or coupling to a sibling.
- **Recommended decision.** MUST for no duplicate implementation of a reusable
  capability, no cross-boundary borrow from another feature, and a one-way
  feature-to-shared dependency; SHOULD lift a capability into the shared layer
  when a second consumer needs it.

Source: maintainer direction for Axolotl-2.0 and the reuse rules in
[crates.md](crates.md).
Owning documents: Platform and shared layer checklist and
[crates.md](crates.md).

### P-35 Shared foundation for assets, like a class

Assets follow the same ownership model as code: a shared base plus the
feature's own part.

- **Proposal.** The shared layer owns the shared foundation for assets: the
  shared base, loader, registration, and shared visual resources. Each feature
  composes its own specifics on that foundation, like a class extending a base
  class, and declares only what differs. Features do not copy shared assets and
  do not import another feature's assets across a feature boundary. A new or
  changed asset states whether it belongs to the shared base or to the feature
  and is covered by a positive case for the shared path and a negative case or
  boundary check against copying or cross-boundary borrowing.
- **Why.** Copied assets diverge in appearance and identity, and borrowing a
  sibling feature's assets makes one feature's resources part of another
  feature's contract.
- **Benefit.** Shared assets have one owner and one update path, while each
  feature keeps only the part that is genuinely its own.
- **Recommended decision.** MUST for one shared foundation per asset family, no
  copied shared assets, no cross-boundary asset borrowing, and positive and
  negative coverage of the ownership boundary; SHOULD record the shared versus
  feature ownership decision in the PR.

Source: maintainer direction for Axolotl-2.0 and the shared UI asset exports in
`frontend/ui`.
Owning documents: Platform and shared layer checklist, UI consistency checklist,
and [crates.md](crates.md).
## J. Performance and motion modes
### P-36 Performance and balanced modes behind one mode-aware API
The launcher defaults to the balanced mode while the performance mode remains
available, so mode differences live behind one mode-aware API.
- **Proposal.** Read the current mode from one shared mode source through a
  typed mode-aware API that tells a feature what the mode allows; no feature
  compares the mode enum directly or keeps its own copy of the mode state. Every
  mode-dependent behavior keeps its balanced mode integration seam: a
  mode-aware branch, capability query, or setting for effects, polling, caching,
  prefetching, decoding, sampling, background work, and UI simplification, even
  while the balanced mode is the startup default. A mode switch applies
  at runtime where the owning feature supports it, without stale state, leaked
  tasks, or duplicated subscriptions.
- **Why.** Developing only on the performance mode quietly hard-codes its
  shortcuts; when the balanced mode is finished there is no branch or seam to
  restore the fuller experience, and each feature invents its own mode check.
- **Benefit.** The balanced mode can be completed feature by feature without
  rewriting features, and the mode difference stays visible and testable.
- **Recommended decision.** MUST for one shared mode source with a typed
  mode-aware API, a registered branch or seam for every mode-dependent
  behavior, and tests covering both modes; SHOULD record the user-visible
  experience difference of a mode-dependent change in the PR description.
Source: maintainer direction for Axolotl-2.0.
Owning documents: Performance and motion modes checklist and UI consistency
checklist.
### P-37 Explicit motion preference linked to the performance mode
The reduced and standard motion preference is an explicit user setting, and the
performance mode forces the reduced behavior.
- **Proposal.** Expose the motion preference as an explicit user setting with
  reduced and standard choices that follows the system setting by default and
  is read through one shared accessor instead of per-widget system checks. The
  reduced mode uses the existing reduced-motion paths; the standard mode keeps
  the full standard motion transitions and stronger feedback. Selecting the
  performance mode forces the reduced motion behavior regardless of the stored
  preference or the system setting, the settings page states that the
  preference is overridden while the performance mode is active instead of
  silently ignoring it, and leaving the performance mode restores the stored or
  system-derived preference.
- **Why.** A half-built reduced path and an evolving standard path diverge when
  every widget checks the system setting on its own, and a performance mode
  that silently ignores the preference leaves users unsure which motion mode
  they are seeing.
- **Benefit.** One place decides the effective motion mode, both motion paths
  stay exercised, and the performance mode stays consistent with the reduced
  motion experience.
- **Recommended decision.** MUST for the explicit setting, one shared accessor,
  and the performance-mode override with visible explanation and restoration on
  exit; SHOULD cover both motion paths and the linkage in tests without
  depending on the developer's machine setting.
Source: maintainer direction for Axolotl-2.0, with the existing
`cx.reduce_motion()` paths in `frontend/ui` and `frontend/app`.
Owning documents: Performance and motion modes checklist and UI consistency
checklist.
### P-38 Mode differences in experience, settings, and affected surfaces
A mode-dependent change states its user-visible experience difference and keeps
affected settings and surfaces consistent across both modes.
- **Proposal.** A mode-dependent change states in the PR description what the
  performance mode simplifies, delays, or omits and what the balanced mode
  restores, together with the affected settings, capability descriptions, and
  user-visible surfaces. Tests cover the performance and reduced paths with a
  negative case proving animation, long timers, and expensive effects are
  skipped, and the balanced and standard paths with a positive case proving
  the full feedback is rendered; mode-dependent tests never depend on the
  developer's machine setting.
- **Why.** Mode differences that are not written down or tested become
  accidental, and a settings page or capability description that promises a
  behavior one mode never delivers erodes trust.
- **Benefit.** Users can tell what each mode changes, reviewers can check the
  difference, and regressions in either mode fail a test.
- **Recommended decision.** MUST for stating the experience difference and
  covering both modes with positive and negative tests; SHOULD keep the
  settings descriptions and capability text accurate for each mode.
Source: maintainer direction for Axolotl-2.0.
Owning documents: Performance and motion modes checklist and UI consistency
checklist.
## K. Failure boundary tests, deferred remediation and Yoda conditions
Every problem met during development, investigation, review, or CI is a boundary
to pin with a test, a fix that cannot land now is tracked instead of left as a
silent risk, and comparisons read subject first.
### P-39 Every problem met becomes a boundary test, not an anecdote
- **Proposal.** A problem met while developing, investigating, reviewing, or
  watching CI, including a crash reproduced in a sibling project, dependency, or
  upstream, is turned into a boundary test in the same change that reproduces
  the failing boundary, with a negative case that fails before the fix or under
  mutation verification and a positive case for the allowed path. A recurring
  failure class gets one shared guard, policy test, or lint covering every call
  site rather than only the observed one.
- **Why.** A crash that is fixed without a test, such as a re-entrant update
  of an entity that is already leased, returns silently with the next refactor.
- **Benefit.** The boundary stays guarded and the next contributor can see what
  was broken and how it is prevented.
- **Recommended decision.** MUST for a boundary test in the same change; SHOULD
  for covering the whole failure class with one shared guard, policy test, or
  lint.
Source: maintainer direction that problems met during development are pinned
with a boundary test in the same change.
Owning documents: Failure boundary tests checklist, Tests and reproduction
checklist, and P-24.
### P-40 No silent deferral of remediation
- **Proposal.** A remediation that cannot land in the current change is
  recorded with its identifier, priority, trigger condition, and owning
  follow-up in the project backlog, is linked from the PR description, and is
  not dismissed as unlikely or postponed without a record. A problem that turns
  out not to exist still leaves its evidence in the PR or the backlog entry.
- **Why.** An unrecorded risk becomes a latent defect nobody knows about, and a
  question already investigated is re-investigated from scratch.
- **Benefit.** Every known risk has an owner and a trigger, and investigation
  evidence is reused.
- **Recommended decision.** MUST for recording a deferred remediation and its
  trigger condition; SHOULD for linking it from the PR description.
Source: maintainer direction that problems met during development are never left
as potential risks nobody watches.
Owning documents: Failure boundary tests checklist, Delivery and review
checklist.
### P-41 No Yoda conditions
- **Proposal.** Write every comparison with the variable or computed expression
  on the left and the constant, literal, or expected value on the right
  (`value == 0`, `name == "release"`), never reversed (`0 == value`). Keep
  range checks in natural order (`value >= min && value <= max` or
  `range.contains(&value)`). Do not use a constant pattern on the left of a
  match arm or `if let` when equality expresses it (`if value == Some(2)`, not
  `if let Some(2) = value`). ESLint enforces the rule for TypeScript and
  JavaScript through the `yoda` rule at error level; Rust and other sources
  are enforced by review and tests.
- **Why.** A constant-first comparison hides the subject of the condition,
  reads against the order of thought, and the assignment-safety argument that
  motivated it does not apply here: Rust and TypeScript reject accidental
  assignment in a condition. A range written around a variable also inverts
  the natural reading of the bounds.
- **Benefit.** Conditions read consistently, the changed value is always the
  first thing a reviewer sees, and the rule is mechanical for scripts instead
  of a style debate.
- **Recommended decision.** MUST for comparisons, range checks, and match
  patterns; SHOULD for citing this rule when a review finding repeats it.
Source: maintainer direction for Axolotl-2.0.
Owning documents: Yoda conditions checklist, Code comments and tests checklist,
and [development-standard.md](development-standard.md).
## L. Language, runtime, database and operating-system pitfalls
Mainstream languages, runtimes, frameworks, databases, and operating systems
repeat the same failures at their edges. Each rule here is a lesson that has
been learned many times elsewhere; apply it before the code meets the edge.
### P-42 Language and runtime edges: overflow, text, floats, time, equality and callbacks
- **Proposal.** Use checked or saturating arithmetic and `TryFrom` for sizes
  and untrusted numbers, never a narrowing `as` cast or a debug-only overflow
  check. Slice text on char boundaries or validated byte ranges, never on an
  arbitrary byte offset. Do not compare floats with equality or order them with
  a partial comparison that can return NaN; sort with a total order. Measure
  deadlines and durations with a monotonic clock and use wall-clock time only
  for persisted or displayed timestamps in UTC. Scripts use strict equality
  (`eqeqeq` at error level). Bound recursion, nested iteration, and regular
  expressions over external input. Never call a callback, observer, or listener
  while holding a lock, lease, or transaction; defer the work until the guard
  is released.
- **Why.** Each edge has produced crashes and silent corruption across
  languages and frameworks: wrapping and truncating arithmetic, slicing a
  multi-byte character, NaN comparisons that are always false, wall-clock
  deadlines that jump when the system time changes, loose equality coercion,
  stack overflow on adversarial nesting, and re-entrant callbacks that
  deadlock or panic.
- **Benefit.** The code behaves the same at the edges as in the happy path,
  and the failure is caught by types, lints, or tests before it reaches a
  release.
- **Recommended decision.** MUST for arithmetic, text indexing, float
  comparison, time measurement, strict equality, bounded recursion, and
  callback invocation outside a guard.
Source: lessons from mainstream language and runtime practice.
Owning documents: Language and runtime pitfalls checklist, Error handling
checklist, and Unsafe memory checklist.
### P-43 Database pitfalls: bound SQL, transactions and connection state
- **Proposal.** Build SQL only from constant statements and bound parameters;
  never concatenate a variable, path, or remote payload into a statement. Run
  multi-statement writes in one transaction and keep a read-modify-write inside
  the same transaction. Set WAL journal mode, a busy timeout, and foreign-key
  enforcement on every connection and cover the settings with a test. Use
  `ON CONFLICT ... DO UPDATE` when the identity of an existing row matters, and
  `INSERT OR REPLACE` only when deleting and reinserting the row, including its
  triggers and dependent rows, is intended.
- **Why.** String-built SQL is the classic injection path, partial writes leave
  the database inconsistent after a crash, per-connection pragmas that were
  never applied make behavior depend on which connection ran the query, and
  `INSERT OR REPLACE` silently deletes the old row and fires delete triggers.
- **Benefit.** Queries stay safe with untrusted input, writes stay atomic, and
  every connection behaves the same.
- **Recommended decision.** MUST for bound parameters, transactions around
  multi-statement writes, connection settings, and the upsert form.
Source: lessons from SQLite and mainstream database practice.
Owning documents: Database and operating-system pitfalls checklist, Persistence
and migration checklist, and Security boundary checklist.
### P-44 Operating-system pitfalls: file names, volumes, signals and processes
- **Proposal.** Reject or escape file names derived from user input or remote
  metadata that match a reserved device name (CON, PRN, AUX, NUL, COM1 to COM9,
  LPT1 to LPT9), end with a dot or space, collide case-insensitively with an
  existing entry, or exceed the target platform path-length limit. Keep renames
  and atomic replaces on one volume; a cross-device move falls back to copy,
  flush, and replace, and an interrupted system call is retried. Spawn external
  processes with an argument vector and an explicit environment, never through
  a shell string, and bound their output and lifetime. Treat environment
  variables, inherited handles, and working directories as untrusted input and
  validate values that affect paths, credentials, or behavior.
- **Why.** Names that are legal on one platform fail on another, a rename across
  volumes fails with a cross-device error, an interrupted call is not a real
  failure, shell string composition invites argument injection, and inherited
  environment or handles leak state between processes.
- **Benefit.** Files and processes behave the same on Windows, macOS, and Linux,
  and untrusted names or arguments cannot escape the intended directory or
  command.
- **Recommended decision.** MUST for file-name validation, same-volume atomic
  replace with a cross-device fallback, argument-vector process spawning, and
  environment validation.
Source: lessons from Windows, macOS, and Linux file-system and process APIs.
Owning documents: Database and operating-system pitfalls checklist, Security
boundary checklist, and [filesystem-paths.md](filesystem-paths.md).
## M. Third-party code and licences
Third-party source enters this repository as a submodule, a vendored patch, or
a copied asset. Its copyright and licence belong to the upstream project, and
CI checks submodules out empty, so a missing licence annotation can stay hidden
until a local checkout initialises the submodule.
### P-45 Annotate a new submodule or vendored directory before adding it
- **Proposal.** When a submodule is added or changed in `.gitmodules`, or a
  vendored third-party directory is added under `vendor/`, cover its path with
  a `REUSE.toml` `[[annotations]]` entry that records the upstream
  `SPDX-FileCopyrightText` and `SPDX-License-Identifier` matching the upstream
  licence, unless every file already carries its own SPDX header. Add the
  matching licence text to `LICENSES/` and allow the identifier in `deny.toml`.
  Allow exactly the submodule path in the `prek.toml` `forbid-new-submodules`
  exclude pattern. Run `reuse lint` on a checkout with the submodule populated
  and on one with it empty, and let `pnpm submodules:check` reject any
  `.gitmodules` path without an annotation, a licence text, or an allowlist
  entry. Record the upstream licence and the vendoring reason in the PR
  `## Dependency change` section.
- **Why.** CI checks submodules out empty, so `reuse lint` passes there while
  every local checkout that runs `git submodule update --init` fails on
  hundreds of upstream files with no SPDX header. The failure appears only
  after the submodule is added and blocks unrelated work.
- **Benefit.** A new submodule or vendored directory is licence-compliant in
  every checkout from the change that adds it, and the gap fails a fast check
  before review.
- **Recommended decision.** MUST for every new or changed submodule path and
  vendored third-party directory, enforced by `pnpm submodules:check`, `pnpm
  reuse`, and review.
Source: maintainer direction for Axolotl-2.0 after a vendored submodule
without SPDX headers failed local `reuse lint`.
Owning documents: Submodule and vendored licences checklist, Dependency change
checklist, and [development-standard.md](development-standard.md).

## N. Expensive initialization
Concurrent callers that need the same expensive result either repeat the work
per caller or serialize behind an unbounded wait. Both failure shapes appeared
around cache initialization: duplicate extraction under contention, and a
single try-lock that pushed every contender into a scratch rebuild.
### P-46 Coalesce expensive keyed initialization with bounded single-flight
- **MUST**. Expensive keyed initialization that concurrent callers can trigger
  goes through the shared `axlauncher_single_flight` primitive: one leader
  initializes per key, waiters share the leader's `Arc` result, and the wait
  is bounded by a `duration` parameter registered in
  `config/parameters.toml`. On timeout the waiter takes a typed busy fallback
  (independent temporary directory, deferred retry, or bounded busy error);
  it never waits without a deadline and never blocks a hot path or the
  shutdown broadcast. The primitive is synchronous and the leader runs the
  initializer on its own thread, so callers invoke it only from a bounded
  worker or blocking context. Where a fallback would repeat the expensive
  work once per timed-out waiter, prefer the bounded busy error or a
  deferred retry, or coalesce and cap concurrent fallbacks.
- **MUST**. A leader failure or panic wakes every waiter, removes the
  in-flight entry, and lets one waiter retry as the next leader. Failures are
  never cached, a completed entry holds only a `Weak` reference so it never
  keeps a result alive past its callers, and dead entries are pruned on the
  next registry access, so the registry holds no zombie entry and retains
  at most dead keys between calls.
- **MUST**. A cache shared across processes keeps the exclusive lock scope
  minimal: hot-path existence checks, digest verification, and lease reads
  run under a shared lock, the exclusive lock covers rebuild, publish,
  repair, and eviction writes plus the cold-path re-verification and lease
  read needed to reuse an entry safely, and generation and digest are
  re-verified
  inside the exclusive lock before replacing or deleting. Shared and
  exclusive acquisition share one total registered deadline; on timeout the
  caller falls back instead of blocking or force-deleting.
- **MUST**. Outcomes are counted with bounded counters (hit, miss, coalesced
  wait, busy fallback, init failed, leader panicked) mirrored as
  `single_flight.*` metrics, without keys, paths, URLs, or raw error text.
  Acceptance tests prove one initialization per key under concurrency
  (`Arc::ptr_eq`), failure and panic wake-up with successful retry, timeout
  busy fallback, re-initialization after release, and at most one extraction
  under cross-process contention.
- **Why.** "Waits must be bounded" and "caches must not block the hot path"
  state constraints without a standard solution, so each implementation
  chose between unbounded waiting and duplicated work. The standard mode
  gives bounded waiting plus a shared result as the default shape.
Source: maintainer direction for Axolotl-2.0 after the single-flight
primitive and bounded cross-process cache lock waits landed.
Owning documents: Cache and disk I/O checklist, Lifecycle checklist, and
[development-standard.md](development-standard.md).

## Adjudicated review rulings

These decisions have already been made in review. Cite the ruling and its
evidence instead of reopening the question; a change to a ruling is a
documentation change with its own PR.

| # | Ruling | Evidence | Recorded in |
| --- | --- | --- | --- |
| 1 | The launcher runs as a single instance. It does not guard against two launcher processes, so concurrency guarantees are in-process only. A disk cache shared with other processes or launcher versions is the exception and follows the cross-process locking rule in P-03. | #45, #221 | P-06, P-03 |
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

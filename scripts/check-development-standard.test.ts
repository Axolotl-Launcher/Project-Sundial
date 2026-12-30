// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only
import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import {
  AGENTS_PATH,
  LIFECYCLE_PATH,
  PR_TEMPLATE_PATH,
  STANDARD_PATH,
  checkDevelopmentStandard,
  type StandardReport,
} from "./check-development-standard.ts";

const STANDARD_DOC = [
  "<!-- " + "SPDX-" + "FileCopyrightText: 2026 Axolotl Team -->",
  "<!-- " + "SPDX-" + "License-Identifier: GPL-3.0-only -->",
  "# Special development standard",
  "Write N/A: <reason> when an item does not apply.",
  "## Lifecycle checklist",
  "- [ ] Register services in config/lifecycle.toml with startup, run, cancel, shutdown, and terminal hooks.",
  "- [ ] Bound waits with config/parameters.toml so no service blocks a higher-level event or the shutdown broadcast.",
  "- [ ] Check the lifecycle registry.",
  "- [ ] Check the parameter registry.",
  "- [ ] Confirm the lifecycle checklist.",
  "## Observability checklist",
  "- [ ] Use TraceContext, operation_span, event_span, OperationGuard, and instrument_result, and record trace_id with Metrics, metric, HookRegistry, log_modules, and caused_by.",
  "- [ ] Redact with Secret, UrlSummary, and redact.",
  "- [ ] Keep instrumentation non-blocking.",
  "- [ ] Use #[instrument(skip_all, level = \"info\")] with bounded attributes and never a bare #[instrument], declare attribute keys once, keep paths, URLs, account names, and raw error text out of attributes, and keep a command span parity test that enumerates registered commands and bound the exit flush to the registered deadline without blocking the shutdown broadcast.",
  "- [ ] Confirm the observability checklist.",
  "## Residency checklist",
  "- [ ] Evaluate residency for every module: resident, on-demand, or transient.",
  "- [ ] Inactive heavy modules are lightweight lib-style services and must not stay resident in memory.",
  "- [ ] Load state on demand and release it after idle time.",
  "- [ ] Register every resident frontend page in the whitelisted URL page registry and start its destruction timer when the UI leaves.",
  "- [ ] Release all state, tasks, and subscriptions in shutdown and terminal hooks and record the non-resident evaluation in the PR description.",
  "## Dependency change checklist",
  "- [ ] Evaluate every dependency change with changelog, release notes, and migration docs; record N/A with a reason when none applies.",
  "- [ ] Remove deprecated API aliases and any compatibility shim instead of keeping dead code.",
  "- [ ] Keep upstream types behind this repository's boundary and do not use private upstream APIs.",
  "- [ ] Follow Cargo.toml [workspace.dependencies], pnpm-workspace.yaml, deny.toml, and config/parameters.toml, and declare a new dependency once in the workspace and inherit it in member crates.",
  "- [ ] Record the dependency change evaluation in the PR description.",
  "## Cancellation safety checklist",
  "- [ ] Keep cancellation safety across every async boundary and never hold a lock across an await.",
  "- [ ] Own every background task with a JoinHandle and abort it from cancel and shutdown.",
  "- [ ] Release locks, temporary files, reservations, and subscriptions on the cancel path.",
  "- [ ] Report cancellation as a bounded Outcome rather than an error.",
  "- [ ] Keep one change job per instance and content item, keep paused jobs active, make cancellation write nothing, pass cancellation to a blocking task explicitly because dropping a future does not stop it, and test cancellation and confirm no partial state remains.",
  "## Error handling checklist",
  "- [ ] Classify errors as user-fixable, retryable, permanent, or cancelled with a bounded error_kind.",
  "- [ ] Avoid unwrap, expect, and panic on business paths; tests and invariants state why they are safe.",
  "- [ ] Map errors at the worker, IPC, or command boundary and keep upstream error types out of the UI.",
  "- [ ] Bound retries and register retry parameters in config/parameters.toml.",
  "- [ ] Use localized messages instead of raw errors or internal details, preserve error classification and the cause chain, and isolate one corrupt row from startup.",
  "## Removal checklist",
  "- [ ] Remove the config/lifecycle.toml entry, hooks, EventScope, events, and subscriptions.",
  "- [ ] Remove unused config/parameters.toml entries, i18n keys, feature-inventory entries, and docs.",
  "- [ ] Remove tests, fixtures, #[compat] branches, temporary switches, and dead code.",
  "- [ ] Search for the removed type, module, string ID, parameter, and event name.",
  "- [ ] Run pnpm lifecycle:check, pnpm config:check, and pnpm standard:check and record the removal impact.",
  "## Persistence and migration checklist",
  "- [ ] Give every configuration, layout, cache, or index format change a schema version.",
  "- [ ] Migrate old data explicitly or refuse with a recoverable message without data loss, and make migrations idempotent and write a temporary file before an atomic replace.",
  "- [ ] Preserve original data on downgrade or an unknown newer schema version and cover old-version fixtures and register migration constants.",
  "- [ ] Keep applied migrations immutable, check the migration record before editing one, fail on an unknown migration checksum, and move the -wal and -shm companion files with the database.",
  "- [ ] Cover a fresh database, every historical upgrade, malformed data, and integrity in the migration test matrix, roll back to a snapshot created by the same operation, preserve unknown fields, and back up before deleting old files.",
  "## Settings and schema checklist",
  "- [ ] Merge settings per key from the built-in default, the deployment document, and the local document.",
  "- [ ] Bump schema_version only when the key set changes, refuse a version downgrade, and add a new setting without a database column, SQL mirror, or migration.",
  "- [ ] Update every settings entry points item, including the page row, search index, deep link allowlist, locale keys, and serialization.",
  "- [ ] Keep an unknown key from an older build readable after deleting a setting.",
  "- [ ] Keep a row record and a JSON document consistent through one atomic write path, prepare the settings document stage before committing the core change, and reject an unreadable document on a targeted write.",
  "## Security boundary checklist",
  "- [ ] Validate external inputs at the entry point with size and count limits, and normalize paths and reject path traversal, absolute paths, and symlink escapes.",
  "- [ ] Allowlist protocols and hosts, validate redirects, keep credentials in Secret, and never log tokens or write plaintext credentials into event payloads.",
  "- [ ] Limit archive entry count, total size, and compression ratio and add a policy test.",
  "- [ ] Run the brand gate that forbids upstream identity and asserts this product's name, bundle identifier, scheme, and User-Agent format, and accept a deep link only for this application's own scheme and reject file:, javascript:, and data:.",
  "- [ ] Require confirmation for side-effect deep-link actions and allowlisted navigation paths, protect privileged deep-link writes with two gates, a 10-second countdown, and a risk acknowledgement, keep the never-open key list out of deep links, and make redaction and export sanitising fail closed and treat imported settings, instances, and theme packages as untrusted input.",
  "## Tests and reproduction checklist",
  "- [ ] Add a failing reproduction test before a bug fix and unit tests for changed logic.",
  "- [ ] Run tests/tests/policy/* or integration tests when crossing events, IPC, workers, or paths.",
  "- [ ] Use fixtures instead of real networks, accounts, or credentials, and record run and unrun tests with reasons in the PR Testing section.",
  "- [ ] Name tests and assertions for observable behavior and bounded waits, report focused tests and full suites separately, compare failures with an unchanged baseline, and require a test that fails on the old implementation and crosses the real persistence or IPC boundary.",
  "- [ ] Report executed commands, checked locations, and unverified items with reasons and exit codes, and prove each new guard with mutation verification: break, observe failure, restore, observe pass.",
  "## Delivery and review checklist",
  "- [ ] Report evidence as executed commands with exit codes, checked file:line or remote SHA, and unverified items, and prove every new guard with mutation verification and answer the five self-review questions.",
  "- [ ] Keep review read-only and give every finding a path:line, problem, reproduction command, and suggestion, and cover the seven items in review: contract, errors, races, applied migrations, brand isolation, i18n, and gate effectiveness.",
  "- [ ] Explain why in the commit body, use only repository trailers with real identities, and stage by explicit path.",
  "- [ ] Confirm the commit file list, push after a clean tree and passing gates, and report the remote SHA read-back.",
  "- [ ] Keep one purpose per pull request and record out-of-scope findings for follow-up.",
  "## Code comments and tests checklist",
  "- [ ] Program code must contain no comments; only mandatory SPDX licence headers and machine directives are allowed.",
  "- [ ] Express intent through names, types, and structure, and keep rationale in commits, PRs, or documentation.",
  "- [ ] Every behavior change has independent positive and negative tests that fail when the behavior changes.",
  "- [ ] Tests assert observable behavior and can run alone without sharing state.",
  "- [ ] Remove explanatory comments from changed program code instead of updating them; the previous comment guidance and comment_policy.rs are superseded by this checklist.",
  "## Feature flag and compatibility branch checklist",
  "- [ ] Give every flag and #[compat] branch a reason, remove_when, owner, and default.",
  "- [ ] Register flag defaults in config/parameters.toml.",
  "- [ ] Test both compatibility paths or explain why one needs no test.",
  "- [ ] Track expired branches in the PR or an issue and avoid parallel implementations.",
  "- [ ] List compatibility branches added or removed in the PR description.",
  "## Hot-path performance checklist",
  "- [ ] Keep every hot path free of blocking I/O, global locks, and per-item allocations.",
  "- [ ] Avoid per-item logging and metrics in hot loops.",
  "- [ ] Load large data incrementally instead of fully at startup.",
  "- [ ] Bound every cache and register its capacity in config/parameters.toml.",
  "- [ ] Record the overhead assessment for hot-path changes in the PR description, bound or stream every collection that grows with input, and make quota rejection atomic under concurrency.",
  "## UI consistency checklist",
  "- [ ] Use shared frontend/ui controls instead of bare text or raw technical identifiers, style technical identifiers as monospace labels, and use only tokens.rs design tokens.",
  "- [ ] Use the same component for the same information type on every page, including the Lab, and use shared transition durations and easing curves without hard cuts or blocking motion.",
  "- [ ] Give selected, unselected, hover, and pressed independent color tokens in both themes, and keep navigation, labels, and buttons untruncated in Chinese and English.",
  "- [ ] Include 640 px and 1128 px screenshots in Chinese and English or explain the gap, render dialogs from one selection snapshot, roll back optimistic state, keep a correct focus trap, and make every visible string help a decision, state a consequence, or report a result as Product Copy requires.",
  "- [ ] Keep Product Copy free of implementation details, internal thresholds, and developer notes, including in tooltips, re-read added visible strings before review, delete developer-facing sentences, and keep hard-coded CJK text out of production source and pass the CJK scan.",
  "## Cache and disk I/O checklist",
  "- [ ] Give every cache a cleanup measure and register cache cleanup limits in config/parameters.toml.",
  "- [ ] Verify reusability before trusting disk I/O data and release any non-reusable file.",
  "- [ ] Sweep abandoned and partial data outside the normal eviction path.",
  "- [ ] Record reuse and cleanup outcomes without logging raw paths.",
  "- [ ] Test that a corrupt or expired entry is rejected and released, verify a content-addressed object on every hit by rechecking its hash, and never share a writable hard-linked inode across instances.",
  "## Unsafe memory checklist",
  "- [ ] Document the safety invariant of every unsafe memory call and validate every pointer.",
  "- [ ] Check lengths and offsets against overflow before allocation or copy.",
  "- [ ] Pair raw constructors and drops to prevent a memory leak on every exit path.",
  "- [ ] Guard destructive free, unmap, and overwrite operations against double free and use-after-free.",
  "- [ ] Keep unsafe code inside the allowlisted owner files and update the policy test and ratchet.",
  "## Platform and shared layer checklist",
  "- [ ] Call OS operations only through the re-exports of the loaded OS shell module for the current target and import no low-level platform dependencies outside the shell.",
  "- [ ] Add a missing OS operation to the shell as a typed re-export instead of reaching around the boundary.",
  "- [ ] Implement a reusable capability once in the shared layer, never duplicate it, and never borrow it across a feature boundary.",
  "- [ ] Put assets in a shared foundation with a shared base, like a class, and let each feature add only its own specifics.",
  "- [ ] Keep dependencies pointing to the shared layer and test both the allowed re-export or shared API path and the rejected direct dependency or duplicate path.",
].join("\n");

const CHECKLIST_NAMES = [
  "Lifecycle",
  "Observability",
  "Residency",
  "Dependency change",
  "Cancellation safety",
  "Error handling",
  "Removal",
  "Persistence and migration",
  "Settings and schema",
  "Security boundary",
  "Tests and reproduction",
  "Delivery and review",
  "Code comments and tests",
  "Feature flag and compatibility branch",
  "Hot-path performance",
  "UI consistency",
  "Cache and disk I/O",
  "Unsafe memory",
  "Platform and shared layer",
] as const;

function gate(name: string): string {
  return `- [ ] Confirmed every item in the ${name} checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR`;
}

const TEMPLATE = ["## Checklist", ...CHECKLIST_NAMES.map(gate)].join("\n");

function templateWithout(name: string): string {
  return TEMPLATE.split("\n")
    .filter((line) => line !== gate(name))
    .join("\n");
}

function baseFiles(): Record<string, string> {
  return {
    [STANDARD_PATH]: STANDARD_DOC,
    [PR_TEMPLATE_PATH]: TEMPLATE,
    [AGENTS_PATH]: "Follow the [special development standard](.agents/docs/development-standard.md).",
    [LIFECYCLE_PATH]: "Follow the [special development standard](development-standard.md).",
  };
}

function check(files: Record<string, string>): StandardReport {
  const root = mkdtempSync(join(tmpdir(), "development-standard-"));
  try {
    for (const [path, content] of Object.entries(files)) {
      const target = join(root, path);
      mkdirSync(dirname(target), { recursive: true });
      writeFileSync(target, content);
    }
    return checkDevelopmentStandard(root);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}

function hasProblem(report: StandardReport, text: string): boolean {
  return report.problems.some((problem) => problem.includes(text));
}

void test("accepts every checklist and its matching gate", () => {
  const report = check(baseFiles());
  assert.deepEqual(report.problems, []);
  assert.equal(report.checklists, CHECKLIST_NAMES.length);
  assert.ok(report.checklistItems > 0);
  assert.equal(report.templateGates, CHECKLIST_NAMES.length);
});

void test("reports a missing standard document", () => {
  const files = baseFiles();
  Reflect.deleteProperty(files, STANDARD_PATH);
  const report = check(files);
  assert.ok(hasProblem(report, `${STANDARD_PATH}: file is missing or unreadable`));
  assert.equal(report.checklistItems, 0);
});

void test("requires the observability vocabulary and lifecycle terms", () => {
  const files = baseFiles();
  files[STANDARD_PATH] = STANDARD_DOC.replaceAll("TraceContext", "Context");
  const report = check(files);
  assert.ok(hasProblem(report, "missing required term `TraceContext`"));
});

void test("requires the N/A reason wording", () => {
  const files = baseFiles();
  files[STANDARD_PATH] = STANDARD_DOC.replaceAll("N/A: <reason>", "N/A");
  const report = check(files);
  assert.ok(hasProblem(report, "missing required term `N/A: <reason>`"));
});

void test("requires the cache cleanup, unsafe memory, and resident page vocabulary", () => {
  const files = baseFiles();
  files[STANDARD_PATH] = STANDARD_DOC.replaceAll("reusability", "reuse")
    .replaceAll("pointer", "address")
    .replaceAll("destructive", "careful")
    .replaceAll("whitelisted URL page", "listed page")
    .replaceAll("destruction timer", "cleanup timer");
  const report = check(files);
  assert.ok(hasProblem(report, "missing required term `reusability`"));
  assert.ok(hasProblem(report, "missing required term `pointer`"));
  assert.ok(hasProblem(report, "missing required term `destructive`"));
  assert.ok(hasProblem(report, "missing required term `whitelisted URL page`"));
  assert.ok(hasProblem(report, "missing required term `destruction timer`"));
});

void test("requires the code comment and behavior test vocabulary", () => {
  const files = baseFiles();
  files[STANDARD_PATH] = STANDARD_DOC.replaceAll(
    "Program code must contain no comments",
    "Source files should avoid remarks",
  )
    .replaceAll("program code", "source text")
    .replaceAll("positive and negative tests", "behavior tests")
    .replaceAll("comment_policy.rs", "comment policy")
    .replaceAll("superseded", "replaced");
  const report = check(files);
  assert.ok(hasProblem(report, "missing required term `program code`"));
  assert.ok(hasProblem(report, "missing required term `no comments`"));
  assert.ok(hasProblem(report, "missing required term `positive and negative tests`"));
  assert.ok(hasProblem(report, "missing required term `comment_policy.rs`"));
  assert.ok(hasProblem(report, "missing required term `superseded`"));
});

void test("requires the evidence, review, settings, brand, and deep link vocabulary", () => {
  const files = baseFiles();
  files[STANDARD_PATH] = STANDARD_DOC.replaceAll("unverified", "unchecked")
    .replaceAll("mutation verification", "change check")
    .replaceAll("seven items", "listed areas")
    .replaceAll("applied migrations", "past schema changes")
    .replaceAll("migration test matrix", "migration cases")
    .replaceAll("skip_all", "skip fields")
    .replaceAll("attribute keys", "field names")
    .replaceAll("schema_version", "format version")
    .replaceAll("settings entry points", "settings surfaces")
    .replaceAll("remote SHA", "remote commit")
    .replaceAll("brand gate", "name check")
    .replaceAll("CJK", "non-English")
    .replaceAll("Product Copy", "interface wording")
    .replaceAll("deep link", "external link")
    .replaceAll("never-open key", "blocked key")
    .replaceAll("parity test", "consistency check");
  const report = check(files);
  for (const term of [
    "unverified",
    "mutation verification",
    "seven items",
    "applied migrations",
    "migration test matrix",
    "skip_all",
    "attribute keys",
    "schema_version",
    "settings entry points",
    "remote SHA",
    "brand gate",
    "CJK",
    "Product Copy",
    "deep link",
    "never-open key",
    "parity test",
  ]) {
    assert.ok(hasProblem(report, `missing required term \`${term}\``));
  }
});

void test("requires the projection, companion file, content store, blocking task, and platform boundary vocabulary", () => {
  const files = baseFiles();
  const platformTerms = "loaded OS shell module|re-exports|low-level platform dependencies|shared layer|shared foundation|shared base|like a class".split("|");
  files[STANDARD_PATH] = STANDARD_DOC;
  for (const term of platformTerms) {
    files[STANDARD_PATH] = files[STANDARD_PATH].replaceAll(term, "platform substitute");
  }
  files[STANDARD_PATH] = files[STANDARD_PATH].replaceAll("row record", "table row")
    .replaceAll("companion files", "sidecar data")
    .replaceAll("content-addressed", "hash-named")
    .replaceAll("blocking task", "background job")
    .replaceAll("fail closed", "stop safely");
  const report = check(files);
  for (const term of [
    ...platformTerms,
    "row record",
    "companion files",
    "content-addressed",
    "blocking task",
    "fail closed",
  ]) {
    assert.ok(hasProblem(report, `missing required term \`${term}\``));
  }
});

void test("reports a missing PR template gate", () => {
  const files = baseFiles();
  files[PR_TEMPLATE_PATH] = templateWithout("Residency");
  const report = check(files);
  assert.ok(hasProblem(report, "missing unchecked gate for `Residency` checklist"));
});

void test("reports an extra PR template gate", () => {
  const files = baseFiles();
  files[PR_TEMPLATE_PATH] = `${TEMPLATE}\n${gate("Unknown")}`;
  const report = check(files);
  assert.ok(hasProblem(report, "extra gate for unknown checklist `Unknown`"));
});

void test("reports a checklist heading mismatch", () => {
  const files = baseFiles();
  files[STANDARD_PATH] = STANDARD_DOC.replace(
    "## Residency checklist",
    "## Residency policy checklist",
  );
  const report = check(files);
  assert.ok(hasProblem(report, "missing unchecked gate for `Residency policy` checklist"));
  assert.ok(hasProblem(report, "extra gate for unknown checklist `Residency`"));
});

void test("reports an empty checklist", () => {
  const files = baseFiles();
  files[STANDARD_PATH] = STANDARD_DOC.replace(
    /## Residency checklist\n(?:- \[ \] .*\n)+/,
    "## Residency checklist\n",
  );
  const report = check(files);
  assert.ok(hasProblem(report, "`## Residency checklist` needs at least 5"));
});

void test("rejects checked items left in the standard template", () => {
  const files = baseFiles();
  files[STANDARD_PATH] = STANDARD_DOC.replace(
    "- [ ] Confirm the observability checklist.",
    "- [x] Confirm the observability checklist.",
  );
  const report = check(files);
  assert.ok(hasProblem(report, "keep checklist items unchecked"));
});

void test("rejects a checked PR template gate", () => {
  const files = baseFiles();
  files[PR_TEMPLATE_PATH] = TEMPLATE.replace(
    gate("Lifecycle"),
    gate("Lifecycle").replace("- [ ]", "- [x]"),
  );
  const report = check(files);
  assert.ok(hasProblem(report, "gate for `Lifecycle` checklist must stay unchecked"));
  assert.ok(hasProblem(report, "missing unchecked gate for `Lifecycle` checklist"));
});

void test("reports a duplicate PR template gate", () => {
  const files = baseFiles();
  files[PR_TEMPLATE_PATH] = `${TEMPLATE}\n${gate("Lifecycle")}`;
  const report = check(files);
  assert.ok(hasProblem(report, "duplicate gate for `Lifecycle` checklist"));
});

void test("requires links from AGENTS.md and the lifecycle guide", () => {
  const files = baseFiles();
  files[AGENTS_PATH] = "No link here.";
  files[LIFECYCLE_PATH] = "No link here.";
  const report = check(files);
  assert.ok(hasProblem(report, `${AGENTS_PATH}: missing link to ${STANDARD_PATH}`));
  assert.ok(hasProblem(report, `${LIFECYCLE_PATH}: missing link to ${STANDARD_PATH}`));
});

void test("a repeated checklist cannot reuse the first section and its gate", () => {
  const files = baseFiles();
  files[STANDARD_PATH] = STANDARD_DOC + "\n## Lifecycle checklist\n";
  const report = check(files);
  assert.ok(hasProblem(report, "duplicate checklist `Lifecycle`"));
  assert.ok(hasProblem(report, "`## Lifecycle checklist` needs at least 5"));
});

void test("ignores example checklists and gates while preserving real CRLF entries", () => {
  const files = baseFiles();
  files[STANDARD_PATH] = `${STANDARD_DOC}\n~~~md\n## Example checklist\n- [x] Done\n~~~`.replaceAll("\n", "\r\n");
  files[PR_TEMPLATE_PATH] = `${TEMPLATE}\n<!--\n${gate("Example")}\n-->`.replaceAll("\n", "\r\n");
  const expected = check(baseFiles());
  assert.deepEqual(check(files), expected);
});

void test("hidden requirements and example gates cannot satisfy the standard", () => {
  const files = baseFiles();
  files[STANDARD_PATH] = STANDARD_DOC.replaceAll("TraceContext", "Context")
    .replace("- [ ] Confirm the lifecycle checklist.", "<!--\n- [ ] Confirm the lifecycle checklist. TraceContext\n-->");
  files[PR_TEMPLATE_PATH] = TEMPLATE.replace(gate("Lifecycle"), `~~~md\n${gate("Lifecycle")}\n~~~`);
  const report = check(files);
  assert.ok(hasProblem(report, "missing required term `TraceContext`"));
  assert.ok(hasProblem(report, "`## Lifecycle checklist` needs at least 5"));
  assert.ok(hasProblem(report, "missing unchecked gate for `Lifecycle` checklist"));
});

void test("a link in a guide example cannot replace the real standard link", () => {
  const files = baseFiles();
  files[AGENTS_PATH] = `~~~md\n${files[AGENTS_PATH] ?? ""}\n~~~`;
  files[LIFECYCLE_PATH] = `<!--\n${files[LIFECYCLE_PATH] ?? ""}\n-->`;
  const report = check(files);
  assert.ok(hasProblem(report, `${AGENTS_PATH}: missing link to ${STANDARD_PATH}`));
  assert.ok(hasProblem(report, `${LIFECYCLE_PATH}: missing link to ${STANDARD_PATH}`));
});

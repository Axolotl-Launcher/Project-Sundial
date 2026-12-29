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
  "- [ ] Use TraceContext, operation_span, event_span, OperationGuard, and instrument_result.",
  "- [ ] Record trace_id with Metrics, metric, HookRegistry, log_modules, and caused_by.",
  "- [ ] Redact with Secret, UrlSummary, and redact.",
  "- [ ] Keep instrumentation non-blocking.",
  "- [ ] Confirm the observability checklist.",
  "## Residency checklist",
  "- [ ] Evaluate residency for every module: resident, on-demand, or transient.",
  "- [ ] Inactive heavy modules are lightweight lib-style services and must not stay resident in memory.",
  "- [ ] Load state on demand and release it after idle time.",
  "- [ ] Register every resident frontend page in the whitelisted URL page registry and start its destruction timer when the UI leaves.",
  "- [ ] Release all state, tasks, and subscriptions in shutdown and terminal hooks.",
  "- [ ] Record the non-resident evaluation in the PR description.",
  "## Dependency change checklist",
  "- [ ] Evaluate every dependency change with changelog, release notes, and migration docs; record N/A with a reason when none applies.",
  "- [ ] Remove deprecated API aliases and any compatibility shim instead of keeping dead code.",
  "- [ ] Keep upstream types behind this repository's boundary and do not use private upstream APIs.",
  "- [ ] Follow Cargo.toml [workspace.dependencies], pnpm-workspace.yaml, deny.toml, and config/parameters.toml.",
  "- [ ] Record the dependency change evaluation in the PR description.",
  "## Cancellation safety checklist",
  "- [ ] Keep cancellation safety across every async boundary and never hold a lock across an await.",
  "- [ ] Own every background task with a JoinHandle and abort it from cancel and shutdown.",
  "- [ ] Release locks, temporary files, reservations, and subscriptions on the cancel path.",
  "- [ ] Report cancellation as a bounded Outcome rather than an error.",
  "- [ ] Test cancellation and confirm no partial state remains.",
  "## Error handling checklist",
  "- [ ] Classify errors as user-fixable, retryable, permanent, or cancelled with a bounded error_kind.",
  "- [ ] Avoid unwrap, expect, and panic on business paths; tests and invariants state why they are safe.",
  "- [ ] Map errors at the worker, IPC, or command boundary and keep upstream error types out of the UI.",
  "- [ ] Bound retries and register retry parameters in config/parameters.toml.",
  "- [ ] Use localized messages instead of raw errors or internal details.",
  "## Removal checklist",
  "- [ ] Remove the config/lifecycle.toml entry, hooks, EventScope, events, and subscriptions.",
  "- [ ] Remove unused config/parameters.toml entries, i18n keys, feature-inventory entries, and docs.",
  "- [ ] Remove tests, fixtures, #[compat] branches, temporary switches, and dead code.",
  "- [ ] Search for the removed type, module, string ID, parameter, and event name.",
  "- [ ] Run pnpm lifecycle:check, pnpm config:check, and pnpm standard:check and record the removal impact.",
  "## Persistence and migration checklist",
  "- [ ] Give every configuration, layout, cache, or index format change a schema version.",
  "- [ ] Migrate old data explicitly or refuse with a recoverable message without data loss.",
  "- [ ] Make migrations idempotent and write a temporary file before an atomic replace.",
  "- [ ] Preserve original data on downgrade or an unknown newer schema version.",
  "- [ ] Cover old-version fixtures and register migration constants.",
  "## Security boundary checklist",
  "- [ ] Validate external inputs at the entry point with size and count limits.",
  "- [ ] Normalize paths and reject path traversal, absolute paths, and symlink escapes.",
  "- [ ] Allowlist protocols and hosts, validate redirects, and keep credentials in Secret.",
  "- [ ] Never log tokens or write plaintext credentials into event payloads.",
  "- [ ] Limit archive entry count, total size, and compression ratio and add a policy test.",
  "## Tests and reproduction checklist",
  "- [ ] Add a failing reproduction test before a bug fix and unit tests for changed logic.",
  "- [ ] Run tests/tests/policy/* or integration tests when crossing events, IPC, workers, or paths.",
  "- [ ] Use fixtures instead of real networks, accounts, or credentials.",
  "- [ ] Record run and unrun tests with reasons in the PR Testing section.",
  "- [ ] Name tests and assertions for observable behavior and bounded waits.",
  "## Code comments and tests checklist",
  "- [ ] Program code must contain no comments; only mandatory SPDX licence headers and machine directives are allowed.",
  "- [ ] Express intent through names, types, and structure, and keep rationale in commits, PRs, or documentation.",
  "- [ ] Every behavior change has independent positive and negative tests that fail when the behavior changes.",
  "- [ ] Tests assert observable behavior and can run alone without sharing state.",
  "- [ ] Remove explanatory comments from changed program code instead of updating them.",
  "- [ ] The previous comment guidance and comment_policy.rs are superseded by this checklist.",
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
  "- [ ] Record the overhead assessment for hot-path changes in the PR description.",
  "## UI consistency checklist",
  "- [ ] Use shared frontend/ui controls instead of bare text or raw technical identifiers.",
  "- [ ] Style technical identifiers as monospace labels and use only tokens.rs design tokens.",
  "- [ ] Use the same component for the same information type on every page, including the Lab.",
  "- [ ] Use shared transition durations and easing curves without hard cuts or blocking motion.",
  "- [ ] Give selected, unselected, hover, and pressed independent color tokens in both themes.",
  "- [ ] Keep navigation, labels, and buttons untruncated in Chinese and English.",
  "- [ ] Include 640 px and 1128 px screenshots in Chinese and English or explain the gap.",
  "## Cache and disk I/O checklist",
  "- [ ] Give every cache a cleanup measure and register cache cleanup limits in config/parameters.toml.",
  "- [ ] Verify reusability before trusting disk I/O data and release any non-reusable file.",
  "- [ ] Sweep abandoned and partial data outside the normal eviction path.",
  "- [ ] Record reuse and cleanup outcomes without logging raw paths.",
  "- [ ] Test that a corrupt or expired entry is rejected and released.",
  "## Unsafe memory checklist",
  "- [ ] Document the safety invariant of every unsafe memory call and validate every pointer.",
  "- [ ] Check lengths and offsets against overflow before allocation or copy.",
  "- [ ] Pair raw constructors and drops to prevent a memory leak on every exit path.",
  "- [ ] Guard destructive free, unmap, and overwrite operations against double free and use-after-free.",
  "- [ ] Keep unsafe code inside the allowlisted owner files and update the policy test and ratchet.",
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
  "Security boundary",
  "Tests and reproduction",
  "Code comments and tests",
  "Feature flag and compatibility branch",
  "Hot-path performance",
  "UI consistency",
  "Cache and disk I/O",
  "Unsafe memory",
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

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
  "<!-- SPDX-FileCopyrightText: 2026 Axolotl Team -->",
  "<!-- SPDX-License-Identifier: GPL-3.0-only -->",
  "# Special development standard: lifecycle, observability, residency, and dependency changes",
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
  "- [ ] Release all state, tasks, and subscriptions in shutdown and terminal hooks.",
  "- [ ] Record the non-resident evaluation in the PR description.",
  "## Dependency change checklist",
  "- [ ] Evaluate every dependency change with changelog, release notes, and migration docs; record N/A with a reason when none applies.",
  "- [ ] Remove deprecated API aliases and any compatibility shim instead of keeping dead code.",
  "- [ ] Keep upstream types behind this repository's boundary and do not use private upstream APIs.",
  "- [ ] Follow Cargo.toml [workspace.dependencies], pnpm-workspace.yaml, deny.toml, and config/parameters.toml.",
  "- [ ] Record the dependency change evaluation in the PR description.",
].join("\n");

const TEMPLATE = [
  "## Checklist",
  "- [ ] Every lifecycle item in `.agents/docs/development-standard.md` is confirmed",
  "- [ ] Every observability item in `.agents/docs/development-standard.md` is confirmed",
  "- [ ] Every residency item in `.agents/docs/development-standard.md` is confirmed",
  "- [ ] Every dependency item in `.agents/docs/development-standard.md` is confirmed",
].join("\n");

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

void test("accepts the standard, all four PR gates, and both links", () => {
  const report = check(baseFiles());
  assert.deepEqual(report.problems, []);
  assert.ok(report.checklistItems > 0);
  assert.ok(report.templateGates > 0);
});

void test("reports a missing standard document", () => {
  const files = baseFiles();
  Reflect.deleteProperty(files, STANDARD_PATH);
  const report = check(files);
  assert.ok(hasProblem(report, `${STANDARD_PATH}: file is missing or unreadable`));
  assert.equal(report.checklistItems, 0);
});

void test("requires every checklist section and its items", () => {
  const files = baseFiles();
  files[STANDARD_PATH] = STANDARD_DOC.replace("## Observability checklist", "## Notes");
  const report = check(files);
  assert.ok(hasProblem(report, "missing `## Observability checklist`"));
  assert.ok(report.checklistItems > 0);
});

void test("requires the residency checklist section", () => {
  const files = baseFiles();
  files[STANDARD_PATH] = STANDARD_DOC.replace("## Residency checklist", "## Notes");
  const report = check(files);
  assert.ok(hasProblem(report, "missing `## Residency checklist`"));
});

void test("requires the dependency checklist section", () => {
  const files = baseFiles();
  files[STANDARD_PATH] = STANDARD_DOC.replace("## Dependency change checklist", "## Notes");
  const report = check(files);
  assert.ok(hasProblem(report, "missing `## Dependency change checklist`"));
});

void test("requires the observability vocabulary and lifecycle terms", () => {
  const files = baseFiles();
  files[STANDARD_PATH] = STANDARD_DOC.replaceAll("TraceContext", "Context");
  const report = check(files);
  assert.ok(hasProblem(report, "missing required term `TraceContext`"));
});

void test("requires the residency vocabulary", () => {
  const files = baseFiles();
  files[STANDARD_PATH] = STANDARD_DOC.replaceAll("must not stay resident", "may stay loaded");
  const report = check(files);
  assert.ok(hasProblem(report, "missing required term `must not stay resident`"));
});

void test("requires the dependency vocabulary", () => {
  const files = baseFiles();
  files[STANDARD_PATH] = STANDARD_DOC.replaceAll("compatibility shim", "adapter");
  const report = check(files);
  assert.ok(hasProblem(report, "missing required term `compatibility shim`"));
});

void test("rejects checked items left in the standard template", () => {
  const files = baseFiles();
  files[STANDARD_PATH] = STANDARD_DOC.replace(
    "- [ ] Confirm the observability checklist.",
    "- [x] Confirm the observability checklist.",
  );
  const report = check(files);
  assert.ok(hasProblem(report, "keep template items unchecked"));
});

void test("requires all four PR template gates", () => {
  const files = baseFiles();
  files[PR_TEMPLATE_PATH] = [
    "## Checklist",
    "- [ ] Every lifecycle item in `.agents/docs/development-standard.md` is confirmed",
  ].join("\n");
  const report = check(files);
  assert.ok(hasProblem(report, "expected at least 4 unchecked development-standard gates"));
  assert.ok(hasProblem(report, "no development-standard gate mentions observability"));
  assert.ok(hasProblem(report, "no development-standard gate mentions residency"));
  assert.ok(hasProblem(report, "no development-standard gate mentions dependency"));
});

void test("requires the dependency PR template gate", () => {
  const files = baseFiles();
  files[PR_TEMPLATE_PATH] = [
    "## Checklist",
    "- [ ] Every lifecycle item in `.agents/docs/development-standard.md` is confirmed",
    "- [ ] Every observability item in `.agents/docs/development-standard.md` is confirmed",
    "- [ ] Every residency item in `.agents/docs/development-standard.md` is confirmed",
  ].join("\n");
  const report = check(files);
  assert.ok(hasProblem(report, "expected at least 4 unchecked development-standard gates"));
  assert.ok(hasProblem(report, "no development-standard gate mentions dependency"));
});

void test("requires links from AGENTS.md and the lifecycle guide", () => {
  const files = baseFiles();
  files[AGENTS_PATH] = "No link here.";
  files[LIFECYCLE_PATH] = "No link here.";
  const report = check(files);
  assert.ok(hasProblem(report, `${AGENTS_PATH}: missing link to ${STANDARD_PATH}`));
  assert.ok(hasProblem(report, `${LIFECYCLE_PATH}: missing link to ${STANDARD_PATH}`));
});

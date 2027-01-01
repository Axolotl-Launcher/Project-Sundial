// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { checkAll, checkChanges, checkSource, isGatedFile } from "./check-instrumentation.ts";

const MODULE = "backend/core/src/widget.rs";
const SECOND_LINE = 2;
const TRACE_LINE = 3;
const FIFTH_LINE = 5;
const QUALIFIED_COUNT = 3;
const WIRING_FILES = {
  package: new URL("../package.json", import.meta.url),
  workflow: new URL("../.github/workflows/repo-check.yml", import.meta.url),
};

function source(...lines: string[]): string {
  return `${lines.join("\n")}\n`;
}

function git(cwd: string, args: readonly string[]): string {
  return execFileSync("git", args, { cwd, encoding: "utf8" });
}

function initRepo(files: Record<string, string>): string {
  const root = mkdtempSync(join(tmpdir(), "instrumentation-"));
  for (const [file, content] of Object.entries(files)) {
    const target = join(root, file);
    mkdirSync(dirname(target), { recursive: true });
    writeFileSync(target, content);
  }
  git(root, ["init", "-q"]);
  git(root, ["add", "."]);
  git(root, ["-c", "user.name=Test", "-c", "user.email=test@example.com", "commit", "-qm", "init"]);
  return root;
}

void test("accepts a public function with a trace marker", () => {
  const text = source(
    "pub fn start_widget() -> u8 {",
    '    let _span = operation_span("start", trace);',
    "    1",
    "}",
  );
  const result = checkSource(MODULE, text, null);
  assert.equal(result.problems.length, 0);
  assert.equal(result.checked, 1);
});

void test("recognizes public functions with qualifiers", () => {
  const text = source(
    'pub extern "C" fn ffi_entry() -> u8 {',
    "    1",
    "}",
    "pub const unsafe fn constant_entry() -> u8 {",
    "    1",
    "}",
    "pub async unsafe fn async_entry() -> u8 {",
    "    1",
    "}",
  );
  const result = checkSource(MODULE, text, null);
  assert.equal(result.checked, QUALIFIED_COUNT);
  assert.deepEqual(
    result.problems.map((problem) => problem.name),
    ["ffi_entry", "constant_entry", "async_entry"],
  );
});

void test("flags a function whose sole trace marker was deleted", () => {
  const root = initRepo({
    [MODULE]: source(
      "pub fn started() -> u8 {",
      '    let _span = operation_span("started", trace);',
      "    1",
      "}",
    ),
  });
  try {
    writeFileSync(
      join(root, MODULE),
      source("pub fn started() -> u8 {", "    1", "}"),
    );
    const report = checkChanges(root, undefined);
    assert.equal(report.problems.length, 1);
    assert.equal(report.problems[0]?.name, "started");
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

void test("flags an untraced public function with its line", () => {
  const text = source(
    "// header",
    "pub fn start_widget() -> u8 {",
    "    1",
    "}",
  );
  const result = checkSource(MODULE, text, null);
  assert.equal(result.problems.length, 1);
  const [problem] = result.problems;
  assert.ok(problem);
  assert.equal(problem.line, SECOND_LINE);
  assert.equal(problem.file, MODULE);
});

void test("accepts a public function that calls an instrumented same-file helper", () => {
  const text = source(
    "fn helper() -> u8 {",
    '    let _guard = OperationGuard::new("helper", trace);',
    "    1",
    "}",
    "pub(crate) fn entry() -> u8 {",
    "    helper()",
    "}",
  );
  assert.equal(checkSource(MODULE, text, null).problems.length, 0);
});

void test("does not treat an untraced helper call as instrumentation", () => {
  const text = source(
    "fn helper() -> u8 {",
    "    1",
    "}",
    "pub fn entry() -> u8 {",
    "    helper()",
    "}",
  );
  assert.equal(checkSource(MODULE, text, null).problems.length, 1);
});

void test("accepts a no-trace comment with a reason and rejects an empty one", () => {
  const reasoned = source(
    "// no-trace: pure state lookup",
    "pub fn lookup() -> u8 {",
    "    1",
    "}",
  );
  assert.equal(checkSource(MODULE, reasoned, null).problems.length, 0);
  const empty = source(
    "// no-trace:",
    "pub fn lookup() -> u8 {",
    "    1",
    "}",
  );
  assert.equal(checkSource(MODULE, empty, null).problems.length, 1);
});

void test("accepts a no-trace comment above an attribute", () => {
  const text = source(
    "// no-trace: getter only",
    "#[inline]",
    "pub fn lookup() -> u8 {",
    "    1",
    "}",
  );
  assert.equal(checkSource(MODULE, text, null).problems.length, 0);
});

void test("skips test modules, trait declarations, and private functions", () => {
  const text = source(
    "pub trait Widget {",
    "    fn name(&self) -> u8;",
    "}",
    "fn private_helper() -> u8 {",
    "    1",
    "}",
    "#[cfg(test)]",
    "mod tests {",
    "    pub fn untraced_test_helper() -> u8 {",
    "        1",
    "    }",
    "}",
  );
  const result = checkSource(MODULE, text, null);
  assert.equal(result.problems.length, 0);
  assert.equal(result.checked, 0);
});

void test("checks only functions touched by the changed lines", () => {
  const text = source(
    "pub fn untouched() -> u8 {",
    "    1",
    "}",
    "pub fn changed() -> u8 {",
    "    2",
    "}",
  );
  const result = checkSource(MODULE, text, new Set([FIFTH_LINE]));
  assert.equal(result.checked, 1);
  assert.equal(result.problems.length, 1);
  assert.equal(result.problems[0]?.name, "changed");
});

void test("gates only production backend files outside observability", () => {
  assert.equal(isGatedFile(MODULE), true);
  assert.equal(isGatedFile("backend/owners/observability/src/spans.rs"), false);
  assert.equal(isGatedFile("backend/core/tests/widget.rs"), false);
  assert.equal(isGatedFile("backend/core/src/tests.rs"), false);
  assert.equal(isGatedFile("scripts/check-instrumentation.ts"), false);
});

void test("checks untracked files in the working tree", () => {
  const root = initRepo({ "README.md": "root\n" });
  try {
    const target = join(root, MODULE);
    mkdirSync(dirname(target), { recursive: true });
    writeFileSync(target, source("pub fn untraced() -> u8 {", "    1", "}"));
    const report = checkChanges(root, undefined);
    assert.equal(report.problems.length, 1);
    assert.equal(report.problems[0]?.file, MODULE);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

void test("checks modified functions against the pull request base", () => {
  const original = source(
    "pub fn traced() -> u8 {",
    '    let _span = operation_span("x", trace);',
    "    1",
    "}",
    "pub fn plain() -> u8 {",
    "    1",
    "}",
  );
  const root = initRepo({ [MODULE]: original });
  try {
    const base = git(root, ["rev-parse", "HEAD"]).trim();
    const updated = source(
      "pub fn traced() -> u8 {",
      '    let _span = operation_span("x", trace);',
      "    1",
      "}",
      "pub fn plain() -> u8 {",
      "    2",
      "}",
    );
    writeFileSync(join(root, MODULE), updated);
    git(root, ["add", "."]);
    git(root, ["-c", "user.name=Test", "-c", "user.email=test@example.com", "commit", "-qm", "edit"]);
    const report = checkChanges(root, base);
    assert.equal(report.problems.length, 1);
    const [problem] = report.problems;
    assert.ok(problem);
    assert.equal(problem.name, "plain");
    assert.equal(problem.line, TRACE_LINE + SECOND_LINE);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

void test("full scan reports warnings without failing", () => {
  const root = initRepo({ [MODULE]: source("pub fn untraced() -> u8 {", "    1", "}") });
  try {
    const report = checkAll(root);
    assert.equal(report.problems.length, 0);
    assert.equal(report.warnings.length, 1);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

void test("wires the gate into pnpm check and the Guardrails job", () => {
  const pkg = JSON.parse(readFileSync(WIRING_FILES.package, "utf8")) as {
    readonly scripts: Readonly<Record<string, string>>;
  };
  assert.match(pkg.scripts.check ?? "", /pnpm instrumentation:check/);
  assert.equal(pkg.scripts["instrumentation:check"], "node scripts/check-instrumentation.ts");
  const workflow = readFileSync(WIRING_FILES.workflow, "utf8");
  assert.match(workflow, /INSTRUMENTATION_CHECKER_BLOB: [0-9a-f]{40}/);
  assert.match(workflow, /REDACTION_CHECKER_BLOB: [0-9a-f]{40}/);
  assert.match(workflow, /git cat-file blob "\$INSTRUMENTATION_CHECKER_BLOB"/);
  assert.match(workflow, /node "\$RUNNER_TEMP\/gates\/check-instrumentation\.ts"/);
  assert.match(workflow, /node "\$RUNNER_TEMP\/gates\/check-redaction\.ts"/);
  assert.doesNotMatch(workflow, /run: pnpm (?:instrumentation|redaction|dependency):check/);
});

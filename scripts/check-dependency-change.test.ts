// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import {
  checkDependencyChange,
  dependencySection,
  type DependencyInput,
} from "./check-dependency-change.ts";

const CHECKER = fileURLToPath(new URL("./check-dependency-change.ts", import.meta.url));
const EVALUATED =
  "## Dependency change\n\nEvaluation: Reviewed the changelog; no API change for our callers.\n";
const EMPTY_INPUT: DependencyInput = { body: "", files: [], added: [] };

function input(overrides: Partial<DependencyInput>): DependencyInput {
  return { ...EMPTY_INPUT, ...overrides };
}

function line(text: string): { readonly file: string; readonly line: number; readonly text: string } {
  return { file: "backend/core/src/lib.rs", line: 1, text };
}

void test("extracts the dependency change section case-insensitively", () => {
  const section = dependencySection(
    "## Summary\n\nWork.\n\n## dependency Change\n\n<!-- note -->\nBumped `toki`.\n\n## Testing\n\nRan checks.\n",
  );
  assert.equal(section, "Bumped `toki`.");
  assert.equal(dependencySection("## Summary\n\nNo section here.\n"), null);
});

void test("passes when no dependency file or policy marker changes", () => {
  const report = checkDependencyChange(input({ files: ["backend/core/src/lib.rs"], body: "" }));
  assert.deepEqual(report.problems, []);
  assert.deepEqual(report.dependencyFiles, []);
});

void test("requires a dependency change section when manifests change", () => {
  for (const file of [
    "Cargo.toml",
    "Cargo.lock",
    "backend/core/Cargo.toml",
    "package.json",
    "pnpm-lock.yaml",
  ]) {
    const missing = checkDependencyChange(input({ files: [file] }));
    assert.equal(missing.problems.length, 1, file);
    assert.match(missing.problems[0] ?? "", /## Dependency change/);
    const present = checkDependencyChange(input({ files: [file], body: EVALUATED }));
    assert.deepEqual(present.problems, [], file);
  }
});

void test("waives the body evaluation requirement for Dependabot-authored pull requests", () => {
  const report = checkDependencyChange(
    input({ files: ["Cargo.lock"], author: "dependabot[bot]", body: "Bumps tokio from 1.55.0 to 1.55.1." }),
  );
  assert.deepEqual(report.problems, []);
});

void test("still requires policy reasons on Dependabot-authored pull requests", () => {
  const report = checkDependencyChange(
    input({
      files: ["Cargo.toml"],
      added: [line("#" + "[allow(deprecated)]")],
      author: "dependabot[bot]",
    }),
  );
  assert.equal(report.problems.length, 1);
  assert.match(report.problems[0] ?? "", /allow\(deprecated\)/);
});

void test("treats a comment-only section as missing", () => {
  const report = checkDependencyChange(
    input({ files: ["package.json"], body: "## Dependency change\n\n<!-- placeholder -->\n" }),
  );
  assert.equal(report.problems.length, 1);
});

void test("rejects placeholder dependency notes and accepts CRLF bodies", () => {
  for (const note of ["Updated.", "Evaluation: x", "Evaluation: <reason>", "Evaluation: bumped."]) {
    const report = checkDependencyChange(
      input({ files: ["package.json"], body: `## Dependency change\n\n${note}\n` }),
    );
    assert.equal(report.problems.length, 1, note);
  }
  const crlf = checkDependencyChange(
    input({ files: ["package.json"], body: EVALUATED.replace(/\n/g, "\r\n") }),
  );
  assert.deepEqual(crlf.problems, []);
});

void test("binds each policy reason to its own entry", () => {
  const allow = [line("#[allow(deprecated)]")];
  const unrelated = checkDependencyChange(
    input({
      added: allow,
      body: "## Dependency change\n\n- patch: pinned a fork while upstream releases the fix.\n",
    }),
  );
  assert.equal(unrelated.problems.length, 1);
  const placeholder = checkDependencyChange(
    input({ added: allow, body: "## Dependency change\n\n- allow(deprecated): x\n" }),
  );
  assert.equal(placeholder.problems.length, 1);
});

void test("requires the allow(deprecated) keyword and a reason", () => {
  const added = [line("#[allow(deprecated)]")];
  const missing = checkDependencyChange(input({ added }));
  assert.equal(missing.allowDeprecated, true);
  assert.equal(missing.problems.length, 1);
  const keywordOnly = checkDependencyChange(
    input({ added, body: "## Dependency change\n\nallow(deprecated)\n" }),
  );
  assert.equal(keywordOnly.problems.length, 1);
  const explained = checkDependencyChange(
    input({
      added,
      body: "## Dependency change\n\nallow(deprecated): upstream keeps the old name until 2.0.\n",
    }),
  );
  assert.deepEqual(explained.problems, []);
});

void test("requires the patch keyword for patch overrides and patch files", () => {
  const override = checkDependencyChange(
    input({
      added: [line("[patch.crates-io]")],
      files: ["Cargo.toml"],
      body: "## Dependency change\n\nEvaluation: Checked the fork against the current API.\n\nPinned a fork while upstream releases the fix.\n",
    }),
  );
  assert.equal(override.patchOverrides, true);
  assert.equal(override.problems.length, 1);
  const explained = checkDependencyChange(
    input({
      added: [line("[patch.crates-io]")],
      files: ["Cargo.toml"],
      body: "## Dependency change\n\nEvaluation: Checked the fork against the current API.\n\npatch: pinned the fork while upstream releases the fix.\n",
    }),
  );
  assert.deepEqual(explained.problems, []);
  const patchFile = checkDependencyChange(
    input({ files: ["scripts/vendor.patch"], body: EVALUATED }),
  );
  assert.deepEqual(patchFile.patchFiles, ["scripts/vendor.patch"]);
  assert.equal(patchFile.problems.length, 1);
});

void test("reads the pull request body from the CLI argument", () => {
  const root = mkdtempSync(join(tmpdir(), "dependency-change-"));
  try {
    writeFileSync(join(root, "package.json"), '{"name":"demo"}\n');
    writeFileSync(join(root, "README.md"), "root\n");
    execFileSync("git", ["init", "-q"], { cwd: root });
    execFileSync("git", ["add", "."], { cwd: root });
    execFileSync(
      "git",
      ["-c", "user.name=Test", "-c", "user.email=test@example.com", "commit", "-qm", "init"],
      { cwd: root },
    );
    writeFileSync(join(root, "package.json"), '{"name":"demo","private":true}\n');
    const failed = spawnSync(process.execPath, [CHECKER, "--root", root], { encoding: "utf8" });
    assert.equal(failed.status, 1);
    assert.match(failed.stderr, /## Dependency change/);
    const passed = spawnSync(process.execPath, [CHECKER, "--root", root, "--body", EVALUATED], {
      encoding: "utf8",
    });
    assert.equal(passed.status, 0, passed.stderr);
    assert.match(passed.stdout, /Dependency change check passed/);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

void test("Markdown examples cannot supply a dependency evaluation or patch reason", () => {
  const example = "~~~md\n" + EVALUATED + "patch: Required by local callers.\n~~~";
  const section = "## Dependency change\n\n~~~md\nEvaluation: Reviewed the API changes.\npatch: Required by local callers.\n~~~";
  for (const body of [example, section]) {
    const report = checkDependencyChange(input({ files: ["Cargo.toml", "fix.patch"], body }));
    assert.match(report.problems.join("\n"), /Evaluation:/);
    assert.match(report.problems.join("\n"), /patch:/);
  }
});

void test("a heading inside a code example does not end a dependency evaluation", () => {
  const body = "## Dependency change\n\n~~~sh\n## Test commands\n~~~\nEvaluation: All callers use the unchanged API.\n";
  assert.deepEqual(checkDependencyChange(input({ files: ["Cargo.toml"], body })).problems, []);
});

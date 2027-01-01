// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { check, hasProblem } from "./check-development-standard.fixtures.ts";
import {
  AGENTS_PATH,
  LIFECYCLE_PATH,
  PR_TEMPLATE_PATH,
  STANDARD_PATH,
} from "./check-development-standard.ts";

const MIN_ITEMS = 5;
const LIFECYCLE_GATE = /^- .* in the Lifecycle checklist .*$/m;
const STANDARD_DOC = readFileSync(new URL("../" + STANDARD_PATH, import.meta.url), "utf8");
const TEMPLATE = readFileSync(new URL("../" + PR_TEMPLATE_PATH, import.meta.url), "utf8");

function baseFiles(): Record<string, string> {
  return {
    [STANDARD_PATH]: STANDARD_DOC,
    [PR_TEMPLATE_PATH]: TEMPLATE,
    [AGENTS_PATH]: "[standard](.agents/docs/development-standard.md)",
    [LIFECYCLE_PATH]: "[standard](development-standard.md)",
  };
}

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
  files[PR_TEMPLATE_PATH] = TEMPLATE
    .replace(LIFECYCLE_GATE, (line) => `${line}\n<!--\n${line}\n-->`)
    .replaceAll("\n", "\r\n");
  const expected = check(baseFiles());
  assert.deepEqual(expected.problems, []);
  assert.deepEqual(check(files), expected);
});

void test("hidden requirements and example gates cannot satisfy the standard", () => {
  const files = baseFiles();
  files[STANDARD_PATH] = STANDARD_DOC.replaceAll("TraceContext", "Context") + "\n<!--TraceContext-->"
    + "\n## Example checklist\n~~~md\n" + "- [ ] Example\n".repeat(MIN_ITEMS) + "~~~";
  files[PR_TEMPLATE_PATH] = TEMPLATE.replace(LIFECYCLE_GATE, (line) => `~~~md\n${line}\n~~~`);
  const report = check(files);
  assert.ok(hasProblem(report, "missing required term `TraceContext`"));
  assert.ok(hasProblem(report, "`## Example checklist` needs at least 5"));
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

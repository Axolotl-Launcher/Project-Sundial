// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only
import assert from "node:assert/strict";
import { test } from "node:test";
import { changedLinesByFile, parseUnifiedDiff } from "./diff-lines.ts";

const SECOND_LINE = 2;

void test("decodes git-quoted paths and header-like hunk lines", () => {
  const diff = [
    'diff --git "a/backend/core/src/\\303\\251.rs" "b/backend/core/src/\\303\\251.rs"',
    '--- "a/backend/core/src/\\303\\251.rs"',
    '+++ "b/backend/core/src/\\303\\251.rs"',
    "@@ -0,0 +1,2 @@",
    "+++ b/not-a-header",
    "+real",
  ].join("\n");
  const summary = parseUnifiedDiff(diff);
  assert.deepEqual(summary.files, ["backend/core/src/é.rs"]);
  assert.deepEqual(summary.added, [
    { file: "backend/core/src/é.rs", line: 1, text: "++ b/not-a-header" },
    { file: "backend/core/src/é.rs", line: 2, text: "real" },
  ]);
  assert.deepEqual(summary.removed, []);
});

void test("keeps deletion-only edits in changed lines", () => {
  const diff = [
    "diff --git a/backend/core/src/a.rs b/backend/core/src/a.rs",
    "--- a/backend/core/src/a.rs",
    "+++ b/backend/core/src/a.rs",
    "@@ -3,1 +2,0 @@",
    "-    let _span = operation_span(\"work\", trace);",
  ].join("\n");
  const summary = parseUnifiedDiff(diff);
  assert.deepEqual(summary.added, []);
  assert.deepEqual(summary.removed, [
    {
      file: "backend/core/src/a.rs",
      line: SECOND_LINE,
      text: "    let _span = operation_span(\"work\", trace);",
    },
  ]);
  const changed = changedLinesByFile(summary);
  assert.deepEqual(
    changed.get("backend/core/src/a.rs")?.map((line) => line.line),
    [SECOND_LINE],
  );
});

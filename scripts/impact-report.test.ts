// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { test } from "node:test";

import { TRAVERSAL_DEPTH } from "./impact-analysis.ts";
import {
  REPORT_MARKER,
  renderComment,
  summaryLine,
  type ImpactReport,
  type TestGroup,
} from "./impact-report.ts";

const SHA_LENGTH = 40;
const NODE_COUNT = 5929;
const INDEXED_FILES = 326;
const SHA_PREFIX_LENGTH = 12;
const MANY_TESTS = 12;
const MANY_FILES = 41;
const EXPECTED_DETAILS = 4;

const group: TestGroup = {
  module: "state",
  mirrored: true,
  directory: "tests/backend/owners/state/",
  tests: ["tests/backend/owners/state/src/profile.rs"],
};

function report(overrides: Partial<ImpactReport> = {}): ImpactReport {
  return {
    repository: "Axolotl-Launcher/Axolotl-2.0",
    pullRequest: 34,
    headSha: "a".repeat(SHA_LENGTH),
    baseSha: "b".repeat(SHA_LENGTH),
    analyzedAt: "2026-11-27T00:00:00.000Z",
    analyzer: "codegraph@1.6.4",
    traversalDepth: TRAVERSAL_DEPTH,
    changedFileCount: 1,
    sourceFiles: 1,
    testFiles: 0,
    otherFiles: 0,
    changedFiles: [{ path: "backend/owners/state/src/profile.rs", kind: "source" }],
    affectedTestCount: 1,
    affectedLookupOmitted: 0,
    testGroups: [group],
    touchedCycleCount: 0,
    touchedCycleFileCount: 0,
    cycleListingLimit: 5,
    cycles: [],
    truncatedCycles: false,
    index: {
      fileCount: INDEXED_FILES,
      nodeCount: NODE_COUNT,
      languages: ["rust", "typescript"],
      filesWithParseErrors: 0,
    },
    note: null,
    ...overrides,
  };
}

void test("the comment always starts with its update marker", () => {
  assert.ok(renderComment(report()).startsWith(REPORT_MARKER));
});

void test("the summary counts source, test and affected files", () => {
  assert.equal(
    summaryLine(report({ changedFileCount: 3, sourceFiles: 2, testFiles: 1 })),
    "3 changed files · 2 source · 1 test · 1 affected test file",
  );
});

void test("the summary names an empty change instead of showing zeros", () => {
  assert.match(
    summaryLine(report({ changedFileCount: 0, sourceFiles: 0 })),
    /no changed files/,
  );
});

void test("the comment always says the result is advisory", () => {
  assert.match(renderComment(report()), /Advisory only/);
});

void test("the analysis range is shown as short commits", () => {
  assert.match(
    renderComment(report()),
    new RegExp(`\`${"b".slice(0, SHA_PREFIX_LENGTH)}.*\`\\.\\.\``),
  );
});

void test("a mirrored group is labelled as such in a collapsed block", () => {
  const markdown = renderComment(report());
  assert.match(markdown, /<summary>Mirrors \(<code>tests\/backend\/owners\/state\/<\/code>\) · 1 test<\/summary>/);
  assert.match(markdown, /<details>\n<summary>Mirrors/);
  assert.doesNotMatch(markdown, /<details open/);
});

void test("a dependent group explains why it is listed", () => {
  const dependent: TestGroup = {
    module: "install",
    mirrored: false,
    directory: "tests/backend/owners/installation/install/",
    tests: ["tests/backend/owners/installation/install/src/runtime.rs"],
  };
  const markdown = renderComment(report({ testGroups: [dependent], affectedTestCount: 1 }));
  assert.match(markdown, /<summary>Dependent tests \(<code>tests\/backend\/owners\/installation\/install\/<\/code>\)/);
  assert.match(markdown, /Reached through dependencies/);
});

void test("a long group lists every test inside its collapsed block", () => {
  const tests = Array.from(
    { length: MANY_TESTS },
    (_value, index) => `tests/backend/owners/state/src/file${String(index)}.rs`,
  );
  const markdown = renderComment(
    report({ testGroups: [{ ...group, tests }], affectedTestCount: tests.length }),
  );
  assert.match(markdown, /<summary>Mirrors \(<code>tests\/backend\/owners\/state\/<\/code>\) · 12 tests<\/summary>/);
  assert.equal(markdown.match(/^- `tests\/backend\/owners\/state\/src\/file/gm)?.length, MANY_TESTS);
  assert.doesNotMatch(markdown, /more in this group/);
});

void test("no affected tests is stated rather than left blank", () => {
  const markdown = renderComment(report({ testGroups: [], affectedTestCount: 0 }));
  assert.match(markdown, /CodeGraph found no affected tests for the paths it could query/);
});

void test("when every path was omitted the comment does not claim a clean lookup", () => {
  const markdown = renderComment(report({
    affectedTestCount: 0,
    affectedLookupOmitted: 1,
    testGroups: [],
  }));
  assert.match(markdown, /Skipped 1 changed path for test lookup/);
  assert.match(markdown, /No changed path could be queried/);
  assert.doesNotMatch(markdown, /0 affected test files|found no affected tests/);
});

void test("a touched cycle group lists its members and the distinct file count", () => {
  const cycles = [["backend/owners/state/src/javas.rs", "backend/owners/state/src/profile.rs"]];
  const markdown = renderComment(
    report({
      touchedCycleCount: 1,
      touchedCycleFileCount: cycles.flat().length,
      cycles,
    }),
  );
  assert.match(markdown, /Touched 1 import cycle group containing 2 distinct files/);
  assert.match(
    markdown,
    /`backend\/owners\/state\/src\/javas\.rs`, `backend\/owners\/state\/src\/profile\.rs`/,
  );
});

void test("no touched cycle does not claim the change is cycle-free", () => {
  assert.match(renderComment(report()), /not a proof the change is cycle-free/);
});

void test("the advisory note says a missing index fails instead of publishing", () => {
  assert.match(renderComment(report()), /A missing index fails the job/);
});

void test("every path stays inside one literal span even with Markdown punctuation", () => {
  const path = "tests/notes/`draft`` | [reference] @example.rs";
  const literal = "```" + path + "```";
  const markdown = renderComment(report({
    changedFileCount: 1,
    sourceFiles: 0,
    testFiles: 1,
    changedFiles: [{ path, kind: "test" }],
    testGroups: [{ ...group, directory: path, tests: [path] }],
    touchedCycleCount: 1,
    touchedCycleFileCount: [path, "src/other.rs"].length,
    cycles: [["src/other.rs", path]],
  }));
  assert.ok(markdown.includes(`<summary>Test files (1)</summary>\n\n- ${literal}\n`));
  assert.ok(markdown.includes(`<summary>Mirrors (<code>${path}</code>)`));
  assert.ok(markdown.includes(`- ${literal}\n`));
  assert.ok(markdown.includes("- `src/other.rs`, " + literal + "\n"));
});

void test("path line breaks are visible within a single Markdown line", () => {
  const path = " edge\r\nof path.rs`";
  const markdown = renderComment(report({
    changedFileCount: 1,
    sourceFiles: 0,
    otherFiles: 1,
    changedFiles: [{ path, kind: "other" }],
  }));
  assert.ok(markdown.includes("- ``  edge\\r\\nof path.rs` ``\n"));
});

void test("changed files are grouped by kind in collapsed blocks", () => {
  const markdown = renderComment(report({
    changedFileCount: 3,
    sourceFiles: 1,
    testFiles: 1,
    otherFiles: 1,
    changedFiles: [
      { path: "Cargo.lock", kind: "other" },
      { path: "backend/owners/state/src/profile.rs", kind: "source" },
      { path: "tests/backend/owners/state/src/profile.rs", kind: "test" },
    ],
  }));
  const source = markdown.indexOf("<summary>Source files (1)</summary>");
  const testFiles = markdown.indexOf("<summary>Test files (1)</summary>");
  const other = markdown.indexOf("<summary>Other files (1)</summary>");
  assert.ok(source >= 0 && testFiles > source && other > testFiles);
  assert.ok(markdown.includes("\n- `backend/owners/state/src/profile.rs`\n"));
  assert.ok(markdown.includes("\n- `tests/backend/owners/state/src/profile.rs`\n"));
  assert.ok(markdown.includes("\n- `Cargo.lock`\n"));
  assert.doesNotMatch(markdown, /- (source|test|other): /);
  assert.equal(markdown.match(/<details>/g)?.length, EXPECTED_DETAILS);
});

void test("changed file kinds without entries are left out", () => {
  const markdown = renderComment(report({
    changedFileCount: 1,
    sourceFiles: 0,
    otherFiles: 1,
    changedFiles: [{ path: "Cargo.lock", kind: "other" }],
  }));
  assert.match(markdown, /<summary>Other files \(1\)<\/summary>/);
  assert.doesNotMatch(markdown, /Source files|Test files/);
});

void test("a large change lists every changed file in its kind block", () => {
  const files = Array.from(
    { length: MANY_FILES },
    (_value, index) => `backend/owners/state/src/file${String(index)}.rs`,
  );
  const markdown = renderComment(report({
    changedFileCount: files.length,
    sourceFiles: files.length,
    changedFiles: files.map((path) => ({ path, kind: "source" as const })),
  }));
  assert.match(markdown, new RegExp(`<summary>Source files \\(${String(MANY_FILES)}\\)</summary>`));
  assert.equal(markdown.match(/^- `backend\/owners\/state\/src\/file/gm)?.length, MANY_FILES);
  assert.doesNotMatch(markdown, /not listed in this report/);
});

void test("kind summaries use the full totals and mark a partial listing", () => {
  const markdown = renderComment(report({
    changedFileCount: 45,
    sourceFiles: 44,
    testFiles: 1,
    changedFiles: [
      { path: "backend/owners/state/src/a.rs", kind: "source" },
      { path: "backend/owners/state/src/b.rs", kind: "source" },
    ],
  }));
  assert.match(markdown, /<summary>Source files \(44; 2 listed\)<\/summary>/);
  assert.match(markdown, /<summary>Test files \(1; 0 listed\)<\/summary>/);
  assert.match(markdown, /- … 42 more not listed in this report/);
  assert.match(markdown, /- … 1 more not listed in this report/);
});

void test("notes retain separate blockquoted paragraphs", () => {
  const markdown = renderComment(
    report({
      note: "line one\n\nline two",
    }),
  );
  assert.match(markdown, /^> line one$/m);
  assert.match(markdown, /^> line two$/m);
});

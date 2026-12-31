// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import type { SpawnSyncReturns } from "node:child_process";
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { commit, git, withRepository } from "./check-commit-message.fixtures.ts";

const CHECKER = fileURLToPath(new URL("./check-commit-subject.ts", import.meta.url));

function check(cwd: string, args: readonly string[]): SpawnSyncReturns<string> {
  return spawnSync(process.execPath, [CHECKER, ...args], { cwd, encoding: "utf8" });
}

void test("accepts Conventional Commit pull request titles", () => {
  for (const title of [
    "feat: Add a change",
    "fix(seed-map): Enlarge hovered container pins",
    "feat(seed-map)!: Replace the layout format",
    "build(deps-dev): Bump the npm group",
    "style(download): Flatten the timeout callback",
  ]) {
    const result = check(process.cwd(), ["--title", title]);
    assert.equal(result.status, 0, `${title}: ${result.stderr}`);
  }
});

void test("rejects pull request titles outside the repository convention", () => {
  const cases: readonly [string, RegExp][] = [
    ["Add a change", /type\(scope\): description/],
    ["feature: Add a change", /unsupported type/],
    ["Feat: Add a change", /type\(scope\): description/],
    ["feat(Seed): Add a change", /type\(scope\): description/],
    ["feat: Add a change.", /trailing punctuation/],
    ["feat: Add a change!", /trailing punctuation/],
    ["feat: Add a change?", /trailing punctuation/],
    ["feat: 添加更改", /English/],
    ["feat: Add a change (#229)", /squash-merge suffix/],
    ["feat: Add a change (#1) (#2)", /squash-merge suffix/],
    ["fixup! feat: Add a change", /type\(scope\): description/],
    ["feat: ", /type\(scope\): description/],
    ["feat: Add a change ", /type\(scope\): description/],
  ];
  for (const [title, expected] of cases) {
    const result = check(process.cwd(), ["--title", title]);
    assert.equal(result.status, 1, `${title} unexpectedly passed`);
    assert.match(result.stderr, expected, title);
  }
});

void test("checks non-merge commit subjects in a pull request range", () => {
  withRepository((cwd) => {
    const first = commit(cwd, "feat: add the first change");
    const second = commit(cwd, "fix(scope): correct the second change");
    const valid = check(cwd, ["--range", "main", "HEAD"]);
    assert.equal(valid.status, 0, valid.stderr);

    git(cwd, "reset", "--quiet", "--hard", first);
    commit(cwd, "Add a third change");
    const invalid = check(cwd, ["--range", "main", "HEAD"]);
    assert.equal(invalid.status, 1);
    assert.match(invalid.stderr, /Add a third change/);
    assert.match(invalid.stderr, /Conventional Commit format/);
    assert.doesNotMatch(invalid.stderr, new RegExp(second));
  });
});

void test("skips generated merge commits in a pull request range", () => {
  withRepository((cwd) => {
    git(cwd, "switch", "--quiet", "-c", "topic", "main");
    commit(cwd, "feat: add a topic change");
    git(cwd, "switch", "--quiet", "change");
    commit(cwd, "fix: add a branch change");
    git(cwd, "merge", "--quiet", "--no-ff", "--no-edit", "-m", "Merge branch 'topic'", "topic");

    const result = check(cwd, ["--range", "main", "HEAD"]);
    assert.equal(result.status, 0, result.stderr);
  });
});

void test("rejects a literal trailing carriage return in a stored commit subject", () => {
  withRepository((cwd) => {
    const head = execFileSync("git", ["commit-tree", git(cwd, "rev-parse", "HEAD^{tree}"), "-p", "HEAD"], {
      cwd, input: "feat: add a change\r\n\nBody\n", encoding: "utf8",
    }).trim();
    for (const mode of ["--range", "--main-range"]) {
      const result = check(cwd, [mode, "main", head]);
      assert.equal(result.status, 1);
      assert.match(result.stderr, /printable ASCII/);
    }
  });
});

void test("validates an edited commit message and allows a pending merge", () => {
  withRepository((cwd) => {
    const file = join(cwd, "COMMIT_EDITMSG");
    git(cwd, "config", "core.commentChar", ";");
    writeFileSync(file, "; instructions\r\n\r\nfix: correct a typo\r\n\r\nBody.\r\n");
    const valid = check(cwd, ["--message-file", file]);
    assert.equal(valid.status, 0, valid.stderr);

    writeFileSync(file, "Merge topic\n");
    const invalid = check(cwd, ["--message-file", file]);
    assert.equal(invalid.status, 1);
    assert.match(invalid.stderr, /Commit subject must match/);

    git(cwd, "switch", "--quiet", "-c", "topic", "main");
    commit(cwd, "feat: add a topic change");
    git(cwd, "switch", "--quiet", "change");
    git(cwd, "merge", "--quiet", "--no-ff", "--no-commit", "topic");
    const merge = check(cwd, ["--message-file", file]);
    assert.equal(merge.status, 0, merge.stderr);
  });
});

void test("rejects the squash suffix on pull request branch commits", () => {
  withRepository((cwd) => {
    commit(cwd, "feat: add a squash-style subject (#229)");
    const range = check(cwd, ["--range", "main", "HEAD"]);
    assert.equal(range.status, 1);
    assert.match(range.stderr, /squash-merge suffix/);

    const title = check(cwd, ["--title", "feat: add a squash-style subject (#229)"]);
    assert.equal(title.status, 1);
    assert.match(title.stderr, /squash-merge suffix/);
  });
});

void test("main push ranges allow one squash suffix after a valid subject", () => {
  withRepository((cwd) => {
    commit(cwd, "feat: add isolated development scripts (#229)");
    const result = check(cwd, ["--main-range", "main", "HEAD"]);
    assert.equal(result.status, 0, result.stderr);
  });

  withRepository((cwd) => {
    commit(cwd, "Add isolated development scripts (#229)");
    const result = check(cwd, ["--main-range", "main", "HEAD"]);
    assert.equal(result.status, 1);
    assert.match(result.stderr, /type\(scope\): description/);
  });

  withRepository((cwd) => {
    commit(cwd, "feat: add isolated scripts (#1) (#2)");
    const result = check(cwd, ["--main-range", "main", "HEAD"]);
    assert.equal(result.status, 1);
    assert.match(result.stderr, /at most one/);
  });
});

void test("reports support for its command modes", () => {
  for (const mode of ["title", "range", "main-range"]) {
    assert.equal(check(process.cwd(), ["--supports", mode]).status, 0);
  }
  assert.equal(check(process.cwd(), ["--supports", "unknown"]).status, 1);
});

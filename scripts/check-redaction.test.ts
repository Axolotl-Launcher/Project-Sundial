// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import {
  checkChanges,
  checkRedactionFile,
  isGatedFile,
  offendingNames,
} from "./check-redaction.ts";

const MODULE = "backend/core/src/widget.rs";
const SECOND_LINE = 2;
const THIRD_LINE = 3;
const FOURTH_LINE = 4;
const EIGHTH_LINE = 8;
const NINTH_LINE = 9;

function source(...lines: string[]): string {
  return `${lines.join("\n")}\n`;
}

void test("flags raw sensitive names in tracing fields and arguments", () => {
  for (const [line, expected] of [
    ["tracing::info!(url = %url);", "url"],
    ["tracing::info!(password = %password);", "password"],
    ["tracing::info!(access_token = %access_token);", "access_token"],
    ["tracing::info!(raw_url = %raw_url);", "raw_url"],
    ['tracing::info!("fetching {}", url);', "url"],
    ['operation_span("fetch", &authorization);', "authorization"],
    ["OperationGuard::new(\"fetch\", &secret);", "secret"],
    ["tracing::info!(?cookie);", "cookie"],
  ] as const) {
    assert.ok(offendingNames(line).includes(expected), line);
  }
});

void test("accepts redacted wrappers and unrelated fields", () => {
  for (const line of [
    "tracing::info!(url = %UrlSummary::from(&url));",
    "tracing::info!(endpoint = redact_url(&url));",
    "tracing::info!(token = Secret::new(token));",
    "tracing::info!(password = redact(&password));",
    "tracing::info!(url_count = count);",
    "tracing::info!(status = %code);",
    "tracing::debug!(operation_span = %span);",
    'tracing::info!("url is redacted");',
  ]) {
    assert.deepEqual(offendingNames(line), [], line);
  }
});

void test("does not shorten access_token into token", () => {
  assert.deepEqual(offendingNames("tracing::info!(access_token = %access_token);"), [
    "access_token",
    "access_token",
  ]);
});

void test("flags a raw url on a single added tracing line", () => {
  const text = source(
    "pub fn run(url: &str) {",
    "    tracing::info!(url = %url);",
    "}",
  );
  const report = checkRedactionFile(MODULE, text, [SECOND_LINE]);
  assert.equal(report.problems.length, 1);
  assert.equal(report.problems[0]?.line, SECOND_LINE);
  assert.match(report.problems[0].message, /`url` without redaction/);
});

void test("flags a raw url added on a continuation line of a tracing macro", () => {
  const text = source(
    "pub fn run(url: &str) {",
    "    tracing::info!(",
    "        url = %url,",
    "    );",
    "}",
  );
  const report = checkRedactionFile(MODULE, text, [THIRD_LINE]);
  assert.equal(report.problems.length, 1);
  assert.equal(report.problems[0]?.line, THIRD_LINE);
});

void test("accepts redacted values on added tracing lines", () => {
  const text = source(
    "pub fn run(url: &str, token: &str) {",
    "    tracing::info!(url = %UrlSummary::from(&url), token = Secret::new(token));",
    "}",
  );
  assert.equal(checkRedactionFile(MODULE, text, [SECOND_LINE]).problems.length, 0);
});

void test("ignores test modules, comments, and non-tracing lines", () => {
  const text = source(
    "pub fn run(url: &str) {",
    "    // tracing::info!(url = %url);",
    "    let copy = url;",
    "}",
    "#[cfg(test)]",
    "mod tests {",
    "    pub fn helper(url: &str) {",
    "        tracing::info!(url = %url);",
    "    }",
    "}",
  );
  const added = [SECOND_LINE, THIRD_LINE, EIGHTH_LINE, NINTH_LINE];
  assert.equal(checkRedactionFile(MODULE, text, added).problems.length, 0);
});

void test("flags format! building an http URL inside a tracing call", () => {
  const text = source(
    "pub fn run(host: &str) {",
    "    tracing::info!(",
    '        endpoint = format!("https://{}/x", host),',
    "    );",
    "}",
  );
  const report = checkRedactionFile(MODULE, text, [SECOND_LINE, THIRD_LINE, FOURTH_LINE]);
  assert.equal(report.problems.length, 1);
  assert.match(report.problems[0]?.message ?? "", /format! builds an http URL/);
});

void test("gates production Rust files outside observability", () => {
  assert.equal(isGatedFile(MODULE), true);
  assert.equal(isGatedFile("backend/owners/observability/src/spans.rs"), false);
  assert.equal(isGatedFile("backend/core/tests/widget.rs"), false);
  assert.equal(isGatedFile("backend/core/src/tests.rs"), false);
  assert.equal(isGatedFile("frontend/app.ts"), false);
});

void test("checks added lines of untracked files in the working tree", () => {
  const root = mkdtempSync(join(tmpdir(), "redaction-"));
  try {
    for (const [file, content] of Object.entries({
      [MODULE]: source(
        "pub fn run(url: &str) {",
        "    tracing::info!(url = %url);",
        "}",
      ),
      "backend/core/tests/widget.rs": source(
        "pub fn test_helper(url: &str) {",
        "    tracing::info!(url = %url);",
        "}",
      ),
      "backend/owners/observability/src/spans.rs": source(
        "pub fn span(url: &str) {",
        "    tracing::info!(url = %url);",
        "}",
      ),
    })) {
      const target = join(root, file);
      mkdirSync(dirname(target), { recursive: true });
      writeFileSync(target, content);
    }
    execFileSync("git", ["init", "-q"], { cwd: root });
    const report = checkChanges(root, undefined);
    assert.equal(report.problems.length, 1);
    assert.ok(report.problems.every((problem) => problem.file === MODULE));
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

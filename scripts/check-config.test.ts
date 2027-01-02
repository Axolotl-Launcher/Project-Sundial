// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import {
  checkRepository,
  checkSource,
  isProductionRust,
  parseRegistry,
} from "./check-config.ts";
import { classifyConstant, isParameterName, scanRust, stringContent } from "./config-rust.ts";

const TWO = 2;
const FOUR = 4;
const REGISTRY_OWNER = "src/lib.rs";

const DURATION_SOURCE = [
  "use std::time::Duration;",
  "/// Request timeout.",
  "const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);",
  "fn run() {",
  "    let _ = REQUEST_TIMEOUT;",
  "}",
].join("\n");

const MIXED_SOURCE = [
  "use std::time::Duration;",
  "const API_ROOT: &str = \"https://example.com/api\";",
  "const SCHEME: &str = \"https://\";",
  "fn fetch() {",
  "    let _ = Duration::from_secs(5);",
  "    let _ = tokio::sync::Semaphore::new(4);",
  "    let _ = \"http://example.org/path\";",
  "}",
].join("\n");

function parameterBlock(name: string, value: string, kind = "duration"): string {
  return [
    "[[parameter]]",
    `name = "${name}"`,
    `owner = "${REGISTRY_OWNER}"`,
    `kind = "${kind}"`,
    `value = "${value}"`,
    'summary = "A timeout."',
  ].join("\n");
}

function registryOf(text: string): ReturnType<typeof parseRegistry>["registry"] {
  const parsed = parseRegistry(`version = 1\n${text}\n`);
  assert.deepEqual(parsed.problems, []);
  return parsed.registry;
}

function problemsFor(source: string, registryText: string): string[] {
  const registry = registryOf(registryText);
  return checkSource(registry, [scanRust(REGISTRY_OWNER, source)]);
}

void test("scanRust skips cfg(test) items and reads production constants", () => {
  const source = [
    "use std::time::Duration;",
    "/// Request timeout.",
    "const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);",
    "#[cfg(test)]",
    "mod tests {",
    "    const TEST_TIMEOUT: Duration = Duration::from_secs(9);",
    "    fn probe() {",
    "        let _ = Duration::from_millis(7);",
    "        let _ = \"https://example.com/test\";",
    "    }",
    "}",
  ].join("\n");
  const scan = scanRust(REGISTRY_OWNER, source);
  assert.deepEqual(
    scan.constants.map((constant) => [constant.name, constant.value, constant.doc]),
    [["REQUEST_TIMEOUT", "Duration::from_secs(5)", "Request timeout."]],
  );
  assert.deepEqual(
    scan.durations.map((literal) => literal.text),
    ["Duration::from_secs(5)"],
  );
  assert.equal(scan.urls.length, 0);
  assert.equal(scan.semaphores.length, 0);
});

void test("classifyConstant follows type, value, and name", () => {
  const classify = (name: string, type: string, value: string): string | null =>
    classifyConstant({ name, type, value });
  assert.equal(classify("QUIET", "Duration", "Duration::from_secs(2)"), "duration");
  assert.equal(classify("STAGE_SHARES", "[f64; 3]", "[1.0, 0.5, 0.25]"), "array");
  assert.equal(classify("API_ROOT", "&str", '"https://example.com"'), "url");
  assert.equal(classify("USER_AGENT", "&str", '"Axolotl-2.0"'), "text");
  assert.equal(classify("MAX_RETRIES", "u32", "3"), "number");
  assert.equal(classify("SCHEME", "&str", '"https://"'), null);
  assert.equal(classify("MAX_RETRIES", "bool", "true"), null);
  assert.equal(classify("INITIAL", "usize", "8"), null);
  assert.equal(isParameterName("REQUEST_TIMEOUT"), true);
  assert.equal(isParameterName("INITIAL"), false);
  assert.equal(stringContent('"https://example.com"'), "https://example.com");
  assert.equal(stringContent("Duration::from_secs(5)"), null);
});

void test("scanRust reports inline durations, semaphores, and URLs", () => {
  const scan = scanRust(REGISTRY_OWNER, MIXED_SOURCE);
  assert.equal(scan.constants.length, TWO);
  assert.deepEqual(
    scan.durations.map((literal) => [literal.text, literal.constName]),
    [["Duration::from_secs(5)", null]],
  );
  assert.equal(scan.semaphores.length, 1);
  assert.equal(scan.semaphores[0]?.text, "Semaphore::new(4)");
  assert.equal(scan.urls.length, 1);
  assert.equal(scan.urls[0]?.text, '"http://example.org/path"');
});

void test("parseRegistry accepts sorted entries and rejects broken ones", () => {
  const sorted = registryOf(
    `${parameterBlock("ALPHA_TIMEOUT", "Duration::from_secs(5)")}\n${parameterBlock("BETA_TIMEOUT", "Duration::from_secs(6)")}`,
  );
  assert.equal(sorted.parameters.length, TWO);
  assert.equal(sorted.exclusions.length, 0);

  const unsorted = parseRegistry(
    `version = 1\n${parameterBlock("BETA_TIMEOUT", "Duration::from_secs(6)")}\n${parameterBlock("ALPHA_TIMEOUT", "Duration::from_secs(5)")}`,
  );
  assert.ok(unsorted.problems.some((problem) => problem.includes("must be sorted")));

  const duplicate = parseRegistry(
    `version = 1\n${parameterBlock("ALPHA_TIMEOUT", "Duration::from_secs(5)")}\n${parameterBlock("ALPHA_TIMEOUT", "Duration::from_secs(5)")}`,
  );
  assert.ok(duplicate.problems.some((problem) => problem.includes("duplicate")));

  const broken = parseRegistry(
    [
      "version = 2",
      "[[parameter]]",
      'name = "ALPHA_TIMEOUT"',
      `owner = "${REGISTRY_OWNER}"`,
      'kind = "colour"',
      'value = "Duration::from_secs(5)"',
      'summary = "A timeout."',
      'extra = "field"',
    ].join("\n"),
  );
  assert.ok(broken.problems.some((problem) => problem.includes("version must be")));
  assert.ok(broken.problems.some((problem) => problem.includes("unknown kind")));
  assert.ok(broken.problems.some((problem) => problem.includes("unknown field")));
});

void test("checkSource accepts a registered duration constant", () => {
  const problems = problemsFor(
    DURATION_SOURCE,
    parameterBlock("REQUEST_TIMEOUT", "Duration::from_secs(5)"),
  );
  assert.deepEqual(problems, []);
});

void test("checkSource rejects unregistered and stale parameters", () => {
  const unregistered = problemsFor(DURATION_SOURCE, "");
  assert.equal(unregistered.length, TWO);
  assert.ok(unregistered.some((problem) => problem.includes("REQUEST_TIMEOUT is a tunable constant")));
  assert.ok(unregistered.some((problem) => problem.includes("inline duration")));

  const stale = problemsFor(
    DURATION_SOURCE,
    parameterBlock("REQUEST_TIMEOUT", "Duration::from_secs(6)"),
  );
  assert.ok(stale.some((problem) => problem.includes("value must match the source")));

  const missing = problemsFor(
    DURATION_SOURCE,
    parameterBlock("OTHER_TIMEOUT", "Duration::from_secs(5)"),
  );
  assert.ok(missing.some((problem) => problem.includes("has no constant in that file")));
});

void test("checkSource validates exclusions against the source", () => {
  const source = "const INITIAL: usize = 8;\n";
  const registryText = [
    "[[excluded]]",
    'name = "INITIAL"',
    `owner = "${REGISTRY_OWNER}"`,
    'reason = "Not a tunable."',
  ].join("\n");
  const problems = problemsFor(source, registryText);
  assert.equal(problems.length, 1);
  assert.ok(problems[0]?.includes("does not name a tunable constant"));

  const ghostRegistry = [
    "[[excluded]]",
    'name = "GHOST"',
    `owner = "${REGISTRY_OWNER}"`,
    'reason = "Gone."',
    "[[excluded]]",
    'name = "INITIAL"',
    `owner = "${REGISTRY_OWNER}"`,
    'reason = "Not a tunable."',
  ].join("\n");
  const ghost = problemsFor(source, ghostRegistry);
  assert.ok(ghost.some((problem) => problem.includes("has no constant in that file")));
});

void test("checkSource reports inline tunable literals", () => {
  const problems = problemsFor(MIXED_SOURCE, "");
  assert.equal(problems.length, FOUR);
  assert.ok(problems.some((problem) => problem.includes("API_ROOT is a tunable constant")));
  assert.ok(problems.some((problem) => problem.includes("inline duration")));
  assert.ok(problems.some((problem) => problem.includes("inline semaphore limit")));
  assert.ok(problems.some((problem) => problem.includes("inline URL")));
});

void test("a duration literal is only allowed inside its registered constant", () => {
  const source = [
    "use std::time::Duration;",
    "const FIRST_TIMEOUT: Duration = Duration::from_secs(5);",
    "const SECOND_TIMEOUT: Duration = Duration::from_secs(5);",
  ].join("\n");
  const problems = problemsFor(source, parameterBlock("FIRST_TIMEOUT", "Duration::from_secs(5)"));
  assert.equal(problems.length, TWO);
  assert.ok(problems.some((problem) => problem.includes("SECOND_TIMEOUT is a tunable constant")));
  assert.ok(problems.some((problem) => problem.includes("inline duration")));
});

void test("isProductionRust ignores tests, vendor code, and test modules", () => {
  assert.equal(isProductionRust("backend/core/src/lib.rs"), true);
  assert.equal(isProductionRust("tests/backend/core/src/lib.rs"), false);
  assert.equal(isProductionRust("vendor/crate/src/lib.rs"), false);
  assert.equal(isProductionRust("shared/i18n/src/tests.rs"), false);
  assert.equal(isProductionRust("frontend/app/src/lib.ts"), false);
});

void test("checkRepository passes on a checkout with a registered constant", () => {
  const root = mkdtempSync(join(tmpdir(), "parameter-registry-"));
  try {
    mkdirSync(join(root, "src"));
    mkdirSync(join(root, "config"));
    writeFileSync(join(root, "src", "lib.rs"), `${DURATION_SOURCE}\n`);
    writeFileSync(
      join(root, "config", "parameters.toml"),
      `version = 1\n${parameterBlock("REQUEST_TIMEOUT", "Duration::from_secs(5)")}\n`,
    );
    execFileSync("git", ["init", "-q"], { cwd: root });
    execFileSync("git", ["add", "."], { cwd: root });
    const report = checkRepository(root);
    assert.deepEqual(report.problems, []);
    assert.equal(report.parameters, 1);
    assert.equal(report.exclusions, 0);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

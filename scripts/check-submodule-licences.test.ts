// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only
import assert from "node:assert/strict";
import { test } from "node:test";
import {
  annotationCovers,
  checkSubmodules,
  parseGitmodules,
  parseReuseAnnotations,
  submoduleAllowlist,
  type SubmoduleInput,
} from "./check-submodule-licences.ts";

const GITMODULES = [
  '[submodule "vendor/demo"]',
  "\tpath = vendor/demo",
  "\turl = https://example.invalid/demo.git",
].join("\n");

const REUSE = [
  "version = 1",
  "[[annotations]]",
  'path = "vendor/demo/**"',
  'SPDX-FileCopyrightText = "2024 Demo Authors"',
  'SPDX-License-Identifier = "MIT"',
].join("\n");

const PREK = [
  "[[repos]]",
  "hooks = [",
  '  { id = "forbid-new-submodules", exclude = "^vendor/demo$" },',
  "]",
].join("\n");

function input(overrides: Partial<SubmoduleInput> = {}): SubmoduleInput {
  return {
    gitmodules: GITMODULES,
    reuse: REUSE,
    prek: PREK,
    licences: ["MIT.txt", "GPL-3.0-only.txt"],
    ...overrides,
  };
}

void test("accepts a submodule with an annotation, licence text, and allowlist entry", () => {
  const report = checkSubmodules(input());
  assert.deepEqual(report.problems, []);
  assert.equal(report.submodules, 1);
});

void test("rejects a submodule path without a REUSE annotation", () => {
  const report = checkSubmodules(input({ reuse: "version = 1\n" }));
  assert.equal(report.problems.length, 1);
  assert.match(report.problems[0] ?? "", /has no \[\[annotations\]\] entry covering it/);
});

void test("rejects an annotation for a parent directory that does not cover the submodule", () => {
  const reuse = REUSE.replace('path = "vendor/demo/**"', 'path = "vendor/other/**"');
  const report = checkSubmodules(input({ reuse }));
  assert.equal(report.problems.length, 1);
  assert.match(report.problems[0] ?? "", /no \[\[annotations\]\] entry covering it/);
});

void test("accepts an annotation written as an array of paths", () => {
  const reuse = [
    "version = 1",
    "[[annotations]]",
    'path = ["docs/**", "vendor/demo/**"]',
    'SPDX-FileCopyrightText = "2024 Demo Authors"',
    'SPDX-License-Identifier = "MIT"',
  ].join("\n");
  const report = checkSubmodules(input({ reuse }));
  assert.deepEqual(report.problems, []);
});

void test("rejects an annotation without a copyright or a licence identifier", () => {
  const noCopyright = REUSE.replace('SPDX-FileCopyrightText = "2024 Demo Authors"\n', "");
  const copyrightReport = checkSubmodules(input({ reuse: noCopyright }));
  assert.match(copyrightReport.problems.join("\n"), /needs SPDX-FileCopyrightText/);
  const noLicence = REUSE.replace('SPDX-License-Identifier = "MIT"', "");
  const licenceReport = checkSubmodules(input({ reuse: noLicence }));
  assert.match(licenceReport.problems.join("\n"), /needs SPDX-License-Identifier/);
});

void test("rejects a licence identifier without a text in LICENSES", () => {
  const report = checkSubmodules(input({ licences: ["GPL-3.0-only.txt"] }));
  assert.equal(report.problems.length, 1);
  assert.match(report.problems[0] ?? "", /LICENSES\/MIT\.txt is missing/);
});

void test("rejects a submodule path missing from the forbid-new-submodules allowlist", () => {
  const prek = PREK.replace("^vendor/demo$", "^vendor/other$");
  const report = checkSubmodules(input({ prek }));
  assert.equal(report.problems.length, 1);
  assert.match(report.problems[0] ?? "", /does not allow submodule `vendor\/demo`/);
});

void test("rejects a missing forbid-new-submodules hook", () => {
  const prek = "[[repos]]\nhooks = []\n";
  const report = checkSubmodules(input({ prek }));
  assert.match(report.problems.join("\n"), /needs an exclude pattern/);
});

void test("parses submodule sections and ignores unrelated sections", () => {
  const text = [
    '[submodule "a"]',
    "\tpath = vendor/a",
    "\turl = https://example.invalid/a.git",
    '[submodule "b"]',
    '\tpath = "vendor/b"',
    "[other]",
    "\tpath = ignored",
  ].join("\n");
  assert.deepEqual(parseGitmodules(text), [
    { name: "a", path: "vendor/a" },
    { name: "b", path: "vendor/b" },
  ]);
  assert.deepEqual(parseGitmodules('  [submodule "c"]\n'), [{ name: "c", path: null }]);
});

void test("reports a submodule section without a path", () => {
  const gitmodules = '[submodule "vendor/empty"]\n\turl = https://example.invalid/empty.git\n';
  const report = checkSubmodules(input({ gitmodules }));
  assert.match(report.problems.join("\n"), /has no path/);
});

void test("parses string and array annotations and missing tables", () => {
  assert.deepEqual(parseReuseAnnotations("version = 1\n"), []);
  const [annotation] = parseReuseAnnotations(REUSE);
  assert.ok(annotation);
  assert.deepEqual(annotation.paths, ["vendor/demo/**"]);
  assert.deepEqual(annotation.licences, ["MIT"]);
  assert.equal(submoduleAllowlist("[[repos]]\nhooks = []\n"), null);
});

void test("matches exact paths and glob patterns", () => {
  assert.equal(annotationCovers("vendor/demo", "vendor/demo"), true);
  assert.equal(annotationCovers("vendor/demo/**", "vendor/demo"), true);
  assert.equal(annotationCovers("vendor/*", "vendor/demo"), false);
  assert.equal(annotationCovers("vendor/demo/*", "vendor/demo"), false);
  assert.equal(annotationCovers("vendor/demo/**", "vendor/demo-extra"), false);
  assert.equal(annotationCovers("vendor/demo?", "vendor/demo"), false);
  assert.equal(annotationCovers("vendor/a.b/**", "vendor/axb"), false);
});

// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { classifyChangedPaths, formatAreas, resolveChangedAreas } from "./changed-areas.ts";

const SCRIPT = fileURLToPath(new URL("./changed-areas.ts", import.meta.url));

void test("documentation and script changes skip every heavy area", () => {
  const areas = classifyChangedPaths([
    "README.md",
    ".agents/docs/development-standard.md",
    ".github/PULL_REQUEST_TEMPLATE.md",
    "scripts/check-config.ts",
    "tests/scripts/desktop.test.ts",
  ]);
  assert.deepEqual(areas, {
    rust: false,
    nix: false,
    nixLegacy: false,
    macos: false,
    verus: false,
    architecture: false,
  });
});

void test("a shared Rust source change runs Rust, Nix, architecture, and macOS", () => {
  const areas = classifyChangedPaths(["backend/owners/storage/src/lib.rs"]);
  assert.equal(areas.rust, true);
  assert.equal(areas.nix, true);
  assert.equal(areas.nixLegacy, false);
  assert.equal(areas.macos, true);
  assert.equal(areas.verus, false);
  assert.equal(areas.architecture, true);
});

void test("Windows and Linux host changes do not run the macOS job", () => {
  for (const path of ["host/windows/src/lib.rs", "host/linux/src/lib.rs"]) {
    const areas = classifyChangedPaths([path]);
    assert.equal(areas.rust, true, path);
    assert.equal(areas.macos, false, path);
  }
});

void test("documents embedded by Rust tests and CI runner scripts stay Rust-relevant", () => {
  for (const path of [
    ".agents/docs/crates.md",
    ".agents/docs/filesystem-paths.md",
    "backend/event/README.md",
    "tests/backend/event/tests/signatures.md",
    "scripts/desktop.ts",
    "scripts/desktop-verify.ts",
    "scripts/architecture.ts",
    "scripts/deslop-please-0.1.4.patch",
    ".deslop-please.allow",
  ]) {
    const areas = classifyChangedPaths([path]);
    assert.equal(areas.rust, true, path);
  }
});

void test("a change to the classifier itself runs the full matrix", () => {
  const areas = classifyChangedPaths(["scripts/changed-areas.ts"]);
  assert.deepEqual(areas, {
    rust: true,
    nix: true,
    nixLegacy: true,
    macos: true,
    verus: true,
    architecture: true,
  });
});

void test("a Verus contract change runs the proof job", () => {
  const areas = classifyChangedPaths(["backend/contracts/domain/src/lib.rs"]);
  assert.equal(areas.verus, true);
  assert.equal(areas.rust, true);
});

void test("a macOS host change enables the macOS job on pull requests", () => {
  const areas = classifyChangedPaths(["host/macos/src/lib.rs"]);
  assert.equal(areas.macos, true);
  assert.equal(areas.rust, true);
});

void test("a lockfile change enables every platform and build area", () => {
  const areas = classifyChangedPaths(["Cargo.lock"]);
  assert.equal(areas.nixLegacy, true);
  assert.equal(areas.macos, true);
  assert.equal(areas.verus, true);
  assert.equal(areas.architecture, true);
});

void test("a workflow change runs every area to validate the workflow", () => {
  const areas = classifyChangedPaths([".github/workflows/ci.yml"]);
  assert.deepEqual(areas, {
    rust: true,
    nix: true,
    nixLegacy: true,
    macos: true,
    verus: true,
    architecture: true,
  });
});

void test("a draft pull request skips every heavy area", () => {
  const areas = classifyChangedPaths(["backend/owners/storage/src/lib.rs"], { draft: true });
  assert.equal(areas.rust, false);
  assert.equal(areas.nix, false);
  assert.equal(areas.verus, false);
});

void test("a manual dispatch and an unavailable base run every area", () => {
  assert.equal(resolveChangedAreas("workflow_dispatch", "", "", false).rust, true);
  assert.equal(resolveChangedAreas("push", "0000000000000000000000000000000000000000", "abc", false).rust, true);
  assert.equal(resolveChangedAreas("push", "", "", true).rust, false);
});

void test("a failed git diff logs the revision range and falls back to every area", () => {
  const result = spawnSync(process.execPath, [
    SCRIPT,
    "--event", "push",
    "--base", "deadbeefdeadbeefdeadbeefdeadbeefdeadbeef",
    "--head", "feedfacefeedfacefeedfacefeedfacefeedface",
  ], {
    encoding: "utf8",
    env: { ...process.env, GITHUB_OUTPUT: "" },
  });
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /rust=true/u);
  assert.match(result.stderr, /git diff deadbeefdeadbeefdeadbeefdeadbeefdeadbeef feedfacefeedfacefeedfacefeedfacefeedface failed/u);
});

void test("the formatted output exposes every workflow output key", () => {
  assert.equal(
    formatAreas({
      rust: true,
      nix: false,
      nixLegacy: false,
      macos: true,
      verus: false,
      architecture: true,
    }),
    [
      "rust=true",
      "nix=false",
      "nixLegacy=false",
      "macos=true",
      "verus=false",
      "architecture=true",
      "",
    ].join("\n"),
  );
});

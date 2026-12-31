// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { test } from "node:test";

import { classifyChangedPaths, formatAreas, resolveChangedAreas } from "./changed-areas.ts";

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

void test("a Rust source change runs the Rust, Nix, and architecture areas", () => {
  const areas = classifyChangedPaths(["backend/owners/storage/src/lib.rs"]);
  assert.equal(areas.rust, true);
  assert.equal(areas.nix, true);
  assert.equal(areas.nixLegacy, false);
  assert.equal(areas.macos, false);
  assert.equal(areas.verus, false);
  assert.equal(areas.architecture, true);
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

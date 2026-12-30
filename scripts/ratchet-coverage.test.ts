// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { join } from "node:path";
import { test } from "node:test";

import { readFixture, removeRepository, runRatchet, updatedRepository, writeFixture } from "./ratchet-fixtures.ts";

const ROOTS = [
  "backend/event", "backend/owners/storage", "backend/owners/storage/layout", "backend/owners/state",
  "backend/core", "backend/workers/host", "backend/owners/observability", "backend/owners/installation/install",
  "backend/owners/launch", "backend/owners/minecraft/accounts", "backend/owners/download_engine",
  "backend/owners/installation/install_runtime", "backend/owners/network", "backend/owners/content/catalog",
  "frontend/app", "frontend/ui",
];
const FILES = ROOTS.map((root) => root + "/src/lib.rs");
const CORE = "backend/core/src/lib.rs";
const STORAGE = "backend/owners/storage/src/lib.rs";
const BASELINE = "tests/ci-ratchet.toml";
const CHECK = ["check", "--lcov=report.info"];

function fixture(): string {
  return updatedRepository(Object.fromEntries(FILES.map((path) => [path, "fn a() {}\nfn b() {}\nfn c() {}\n"])));
}

function record(file: string, lines = "DA:1,1"): string {
  return ["SF:" + file, lines, "end_of_record", ""].join("\n");
}

function report(): string {
  return FILES.map((file) => record(file, file === STORAGE ? "DA:1,0" : "DA:1,1")).join("");
}

void test("LCOV merges repeated lines, weights by lines and separates nested crates", () => {
  const root = fixture();
  try {
    const data = report() + record(join(root, CORE), "DA:1,0\nDA:2,0\nDA:3,0")
      + record(CORE, "DA:2,4") + record("tests/test.rs") + record("target/generated.rs");
    writeFixture(root, "report.info", data);
    const result = runRatchet(root, CHECK);
    assert.equal(result.status, 0, result.stderr);
    assert.match(result.stdout, /coverage_core \| 0 \| 66 /);
    assert.match(result.stdout, /coverage_overall \| 0 \| 88 /);
    assert.match(result.stdout, /coverage_storage \| 0 \| 0 /);
    assert.match(result.stdout, /coverage_storage_layout \| 0 \| 100 /);
  } finally {
    removeRepository(root);
  }
});

void test("LCOV rejects truncated, malformed and incomplete workspace data", () => {
  const root = fixture();
  try {
    for (const [data, message] of [
      [report() + "SF:" + CORE, /unterminated/],
      [report() + record(CORE, "DA:0,1"), /invalid DA/],
      [record(CORE), /coverage_event/],
    ] as const) {
      writeFixture(root, "report.info", data);
      const result = runRatchet(root, CHECK);
      assert.notEqual(result.status, 0);
      assert.match(result.stderr, message);
    }
  } finally {
    removeRepository(root);
  }
});

void test("a measured coverage floor rejects a drop and allows a gain", () => {
  const root = fixture();
  try {
    writeFixture(root, BASELINE, readFixture(root, BASELINE)
      .replace("coverage_measured = false", "coverage_measured = true")
      .replace("coverage_storage = 0", "coverage_storage = 50"));
    writeFixture(root, "report.info", report());
    const result = runRatchet(root, CHECK);
    assert.equal(result.status, 1);
    assert.match(result.stderr, /FAIL coverage_storage: baseline 50, actual 0/);
    writeFixture(root, "report.info", report() + record(STORAGE));
    assert.equal(runRatchet(root, CHECK).status, 0);
  } finally {
    removeRepository(root);
  }
});

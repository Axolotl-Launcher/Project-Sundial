// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { join } from "node:path";
import { test } from "node:test";

import { coverage } from "./ratchet-coverage.ts";
import {
  createRepository,
  readFixture,
  removeRepository,
  runRatchet,
  updatedRepository,
  writeFixture,
} from "./ratchet-fixtures.ts";
import { RepositorySnapshot } from "./ratchet-snapshot.ts";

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
const EXTRA = "backend/owners/storage/src/extra.rs";
const BASELINE = "tests/ci-ratchet.toml";
const CHECK = ["check", "--lcov=report.info"];
const ZERO_HITS = "LF:1\nLH:0";
const HALF = "LF:2\nLH:1";
const HALF_PERCENT = 50;
const FULL_PERCENT = 100;

function sources(): Record<string, string> {
  const source = "fn a() {}\nfn b() {}\nfn c() {}\n";
  return Object.fromEntries([...FILES, EXTRA].map((path) => [path, source]));
}

function record(file: string, lines = "DA:1,1", totals = "LF:1\nLH:1"): string {
  return ["SF:" + file, lines, totals, "end_of_record", ""].join("\n");
}

function report(storage = record(STORAGE, "DA:1,0", ZERO_HITS)): string {
  return FILES.map((file) => file === STORAGE ? storage : record(file)).join("");
}

function pair(root: string, data: string, expected = data): void {
  writeFixture(root, "report.info", data);
  writeFixture(root, "report.info.expected", expected);
}

void test("LCOV merges repeated lines, weights by lines and separates nested crates", () => {
  const root = updatedRepository(sources());
  try {
    const data = report() + record(join(root, CORE), "DA:1,0\nDA:2,0\nDA:3,0", "LF:3\nLH:0")
      + record(CORE, "DA:2,4") + record("tests/test.rs") + record("target/generated.rs");
    pair(root, data, data.replace(join(root, CORE), CORE).replaceAll("\n", "\r\n"));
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
  const root = updatedRepository(sources());
  try {
    for (const [data, message] of [
      [report() + "SF:" + CORE, /unterminated/],
      [report() + record(CORE, "DA:0,1"), /invalid DA/],
      [record(CORE), /coverage_event/],
    ] as const) {
      pair(root, data);
      const result = runRatchet(root, CHECK);
      assert.notEqual(result.status, 0);
      assert.match(result.stderr, message);
    }
  } finally {
    removeRepository(root);
  }
});

void test("a measured coverage floor rejects a drop and allows a gain", () => {
  const root = updatedRepository(sources());
  try {
    writeFixture(root, BASELINE, readFixture(root, BASELINE)
      .replace("coverage_measured = false", "coverage_measured = true")
      .replace("coverage_storage = 0", "coverage_storage = 50"));
    pair(root, report());
    const result = runRatchet(root, CHECK);
    assert.equal(result.status, 1);
    assert.match(result.stderr, /FAIL coverage_storage: baseline 50, actual 0/);
    pair(root, report() + record(STORAGE));
    assert.equal(runRatchet(root, CHECK).status, 0);
  } finally {
    removeRepository(root);
  }
});

void test("a closed record cannot hide an uncovered line or forge its totals", () => {
  const root = createRepository(sources());
  try {
    const snapshot = new RepositorySnapshot(root);
    const lines = "DA:1,1\nDA:2,0";
    const expected = report(record(STORAGE, lines, HALF));
    for (const entry of [
      record(STORAGE, "DA:1,1", HALF),
      record(STORAGE),
      record(STORAGE, lines, "LF:3\nLH:1"),
      record(STORAGE, lines, "LF:2\nLH:2"),
      record(STORAGE, "DA:1,1\nDA:3,0", HALF),
      record(STORAGE, "DA:1,0\nDA:2,1", HALF),
    ]) {
      pair(root, report(entry), expected);
      assert.throws(() => coverage(snapshot, "report.info"), /storage\/src\/lib.rs/, entry);
    }
  } finally {
    removeRepository(root);
  }
});

void test("an omitted source fails even when every crate has a hit and floors are disabled", () => {
  const root = updatedRepository(sources());
  try {
    const data = report(record(STORAGE));
    pair(root, data, data + record(EXTRA, "DA:1,0", ZERO_HITS));
    const result = runRatchet(root, CHECK);
    assert.equal(result.status, 1);
    assert.match(result.stderr, /missing.*storage\/src\/extra.rs/i);
    assert.doesNotMatch(result.stdout, /coverage_storage \|/);
  } finally {
    removeRepository(root);
  }
});

void test("LCOV needs a separate complete line inventory from the same run", () => {
  const root = createRepository(sources());
  try {
    const snapshot = new RepositorySnapshot(root);
    writeFixture(root, "report.info", report());
    assert.throws(() => coverage(snapshot, "report.info"), /report.info.expected/);
    pair(root, report() + record(EXTRA), report());
    assert.throws(() => coverage(snapshot, "report.info"), /unexpected.*storage\/src\/extra.rs/i);
    pair(root, report(), report() + "SF:" + EXTRA);
    assert.throws(() => coverage(snapshot, "report.info"), /unterminated/);
  } finally {
    removeRepository(root);
  }
});

void test("missing, repeated, invalid or impossible LCOV summaries fail closed", () => {
  const root = createRepository(sources());
  try {
    const snapshot = new RepositorySnapshot(root);
    for (const totals of [
      "LF:1", "LH:0", ZERO_HITS + "\nLF:1", ZERO_HITS + "\nLH:0",
      "LF:1x\nLH:0", "LF:1\nLH:-1", "LF:1\nLH:2", "LF:0\nLH:0", "LF:2\nLH:0", "LF:1\nLH:1",
    ]) {
      pair(root, report(record(STORAGE, "DA:1,0", totals)));
      assert.throws(() => coverage(snapshot, "report.info"), /LF|LH/, totals);
    }
  } finally {
    removeRepository(root);
  }
});

void test("LLVM summaries may count overlapping regions while coverage counts physical lines", () => {
  const root = createRepository(sources());
  try {
    const lines = "DA:1,1\nDA:2,0";
    const totals = "FNF:2\nLF:3\nLH:2";
    const expected = report(record(STORAGE, lines, totals));
    pair(root, report(record(STORAGE, "FN:1,outer\nFN:1,inner\n" + lines, totals)), expected);
    assert.equal(coverage(new RepositorySnapshot(root), "report.info").get("coverage_storage"), HALF_PERCENT);
    const hits = "DA:1,1\nDA:2,1";
    const fewerFunctionHits = "FNF:2\nLF:3\nLH:1";
    pair(root, report(record(STORAGE, hits, fewerFunctionHits)));
    assert.equal(coverage(new RepositorySnapshot(root), "report.info").get("coverage_storage"), FULL_PERCENT);
    pair(root, report(record(STORAGE, "DA:1,1", totals)), expected);
    assert.throws(() => coverage(new RepositorySnapshot(root), "report.info"), /storage\/src\/lib.rs/);
  } finally {
    removeRepository(root);
  }
});

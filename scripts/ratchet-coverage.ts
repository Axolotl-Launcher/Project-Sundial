// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import { readFileSync } from "node:fs";
import { relative, resolve } from "node:path";
import { isDeepStrictEqual } from "node:util";

import { COVERAGE_METRICS } from "./ratchet-metrics.ts";
import type { RepositorySnapshot } from "./ratchet-snapshot.ts";
import { normalizePath } from "./ratchet-snapshot.ts";

type CoverageMetric = typeof COVERAGE_METRICS[number];
type Lines = Map<number, boolean>;
const PERCENT = 100;
const SOURCE = "SF:";
const ROOTS: Record<CoverageMetric, string> = {
  coverage_overall: "",
  coverage_event: "backend/event/src/",
  coverage_storage: "backend/owners/storage/src/",
  coverage_storage_layout: "backend/owners/storage/layout/src/",
  coverage_state: "backend/owners/state/src/",
  coverage_core: "backend/core/src/",
  coverage_worker: "backend/workers/host/src/",
  coverage_observability: "backend/owners/observability/src/",
  coverage_install: "backend/owners/installation/install/src/",
  coverage_launch: "backend/owners/launch/src/",
  coverage_accounts: "backend/owners/minecraft/accounts/src/",
  coverage_download_engine: "backend/owners/download_engine/src/",
  coverage_install_runtime: "backend/owners/installation/install_runtime/src/",
  coverage_network: "backend/owners/network/src/",
  coverage_content_catalog: "backend/owners/content/catalog/src/",
  coverage_frontend: "frontend/app/src/",
  coverage_ui: "frontend/ui/src/",
};

function source(snapshot: RepositorySnapshot, name: string): string {
  return normalizePath(relative(snapshot.root, resolve(snapshot.root, normalizePath(name))));
}

interface SourceRecord {
  readonly file: string;
  readonly lines: Lines;
  FNF?: number;
  LF?: number;
  LH?: number;
}

function addLine(record: SourceRecord, row: string): void {
  const match = /^DA:([1-9]\d*),(\d+)(?:,[^,]+)?$/.exec(row);
  const line = Number(match?.[1]);
  const hits = Number(match?.[2]);
  if (!Number.isSafeInteger(line) || !Number.isSafeInteger(hits)) {
    throw new Error("invalid DA line in LCOV for " + record.file);
  }
  record.lines.set(line, record.lines.get(line) === true || hits > 0);
}

function addTotal(record: SourceRecord, key: "FNF" | "LF" | "LH", row: string): void {
  const value = row.slice(key.length + 1);
  if (record[key] !== undefined || !/^\d+$/.test(value) || !Number.isSafeInteger(Number(value))) {
    throw new Error("invalid or repeated " + key + " in LCOV for " + record.file);
  }
  record[key] = Number(value);
}

function validateTotals({ file, lines, FNF, LF, LH }: SourceRecord): void {
  if (LF === undefined || LH === undefined || LH > LF || (LF === 0) !== (lines.size === 0)) {
    throw new Error("missing or inconsistent LCOV LF/LH for " + file);
  }
  if (FNF) return;
  let hits = 0;
  for (const hit of lines.values()) hits += Number(hit);
  if (LF !== lines.size || LH !== hits) {
    throw new Error("LCOV LF/LH cannot account for DA lines in " + file);
  }
}

function* records(snapshot: RepositorySnapshot, path: string): Generator<SourceRecord> {
  let record: SourceRecord | undefined;
  const report = readFileSync(resolve(snapshot.root, path), "utf8");
  for (const row of report.split(/\r?\n/)) {
    if (row.startsWith(SOURCE)) {
      if (record) throw new Error("unterminated LCOV record for " + record.file);
      const file = source(snapshot, row.slice(SOURCE.length));
      if (!file) throw new Error("LCOV record without a source");
      record = { file, lines: new Map() };
    } else if (row === "end_of_record") {
      if (!record) throw new Error("LCOV record without a source");
      const { file } = record;
      if (file.endsWith(".rs") && !file.startsWith("tests/") && file !== "shared/i18n/src/tests.rs"
        && snapshot.has(file)) {
        validateTotals(record);
        yield record;
      }
      record = undefined;
    } else if (/^(?:DA|FNF|LF|LH):/.test(row)) {
      if (!record) throw new Error("LCOV line outside a source record");
      if (row.startsWith("DA:")) {
        addLine(record, row);
      } else if (row.startsWith("FNF:")) {
        addTotal(record, "FNF", row);
      } else {
        addTotal(record, row.startsWith("LF:") ? "LF" : "LH", row);
      }
    }
  }
  if (record) throw new Error("unterminated LCOV record for " + record.file);
}

function readLines(snapshot: RepositorySnapshot, path: string): Map<string, Lines> {
  const expected = new Map<string, SourceRecord[]>();
  for (const record of records(snapshot, path + ".expected")) {
    const entries = expected.get(record.file) ?? [];
    entries.push(record);
    expected.set(record.file, entries);
  }
  const files = new Map<string, Lines>();
  for (const record of records(snapshot, path)) {
    const { file, lines } = record;
    const entries = expected.get(file);
    if (!entries) throw new Error("unexpected LCOV source record for " + file);
    const index = entries.findIndex((other) => isDeepStrictEqual(other, record));
    if (index < 0) throw new Error("LCOV DA lines or LF/LH totals differ from the inventory for " + file);
    entries.splice(index, 1);
    if (entries.length === 0) expected.delete(file);
    const merged = files.get(file) ?? new Map<number, boolean>();
    for (const [line, hit] of lines) merged.set(line, merged.get(line) === true || hit);
    files.set(file, merged);
  }
  for (const file of expected.keys()) throw new Error("missing LCOV source record for " + file);
  return files;
}

export function coverage(snapshot: RepositorySnapshot, path: string): ReadonlyMap<CoverageMetric, number> {
  const files = readLines(snapshot, path);
  return new Map(COVERAGE_METRICS.map((metric) => {
    let covered = 0;
    let total = 0;
    for (const [file, lines] of files) {
      if (!file.startsWith(ROOTS[metric])) continue;
      total += lines.size;
      for (const hit of lines.values()) covered += Number(hit);
    }
    if (!total) throw new Error("No executable lines in LCOV for " + metric);
    return [metric, Math.floor(covered * PERCENT / total)];
  }));
}

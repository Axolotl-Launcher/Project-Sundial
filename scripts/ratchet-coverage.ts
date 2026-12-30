// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import { readFileSync } from "node:fs";
import { relative, resolve } from "node:path";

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

function readLines(snapshot: RepositorySnapshot, report: string): Map<string, Lines> {
  const files = new Map<string, Lines>();
  let file: string | undefined;
  for (const row of report.split(/\r?\n/)) {
    if (row.startsWith(SOURCE)) {
      if (file !== undefined) throw new Error("unterminated LCOV record");
      file = source(snapshot, row.slice(SOURCE.length));
    } else if (row === "end_of_record") {
      if (!file) throw new Error("LCOV record without a source");
      file = undefined;
    } else if (row.startsWith("DA:")) {
      const match = /^DA:([1-9]\d*),(\d+)(?:,[^,]+)?$/.exec(row);
      const line = Number(match?.[1]);
      if (!file || !match || !Number.isSafeInteger(line)) throw new Error("invalid DA line in LCOV");
      if (!file.endsWith(".rs") || file.startsWith("tests/") || file === "shared/i18n/src/tests.rs"
        || !snapshot.has(file)) continue;
      const lines = files.get(file) ?? new Map<number, boolean>();
      lines.set(line, lines.get(line) === true || Number(match[2]) > 0);
      files.set(file, lines);
    }
  }
  if (file !== undefined) throw new Error("unterminated LCOV record");
  return files;
}

export function coverage(snapshot: RepositorySnapshot, path: string): ReadonlyMap<CoverageMetric, number> {
  const files = readLines(snapshot, readFileSync(resolve(snapshot.root, path), "utf8"));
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

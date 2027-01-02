// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import { parseBaseline } from "./ratchet-baseline.ts";
import type { Baseline } from "./ratchet-baseline.ts";
import { coverage } from "./ratchet-coverage.ts";
import {
  COUNTER_VERSION, COVERAGE_METRICS, METRIC_DEFINITIONS, SCHEMA_VERSION, computeMetrics,
} from "./ratchet-metrics.ts";
import type { RepositorySnapshot } from "./ratchet-snapshot.ts";
import type { Offender } from "./ratchet-types.ts";

export const BASELINE_PATH = "tests/ci-ratchet.toml";
export const REVISION = /^[a-f0-9]{40}$/;

type MetricStatus = "pass" | "regression" | "improvement" | "unmeasured";

export interface MetricResult {
  readonly metric: string;
  readonly baseline: number;
  readonly actual: number | null;
  readonly delta: number | null;
  readonly status: MetricStatus;
  readonly offenders: readonly Offender[];
}

export function measurements(rows: readonly MetricResult[]): Map<string, number> {
  const values = new Map<string, number>();
  for (const { metric, actual } of rows) {
    if (actual !== null) values.set(metric, actual);
  }
  return values;
}

function validateSchemaVersion(baseline: Baseline): void {
  if (baseline.schemaVersion !== SCHEMA_VERSION) {
    throw new Error(
      `${BASELINE_PATH}: schema_version is ${String(baseline.schemaVersion)}, expected ${String(SCHEMA_VERSION)}`,
    );
  }
}

function validateCounterVersion(baseline: Baseline): void {
  if (baseline.counterVersion !== COUNTER_VERSION) {
    throw new Error(
      `${BASELINE_PATH}: counter_version is ${String(baseline.counterVersion)}, expected ${String(COUNTER_VERSION)}; run \`pnpm ratchet:update\``,
    );
  }
}

function validateMetricKeys(baseline: Baseline): void {
  for (const definition of METRIC_DEFINITIONS) {
    if (!baseline.numbers.has(definition.name)) {
      throw new Error(`metric ${definition.name} is missing from ${BASELINE_PATH}`);
    }
  }
  for (const metric of COVERAGE_METRICS) {
    if (!baseline.numbers.has(metric)) {
      throw new Error(`coverage metric ${metric} is missing from ${BASELINE_PATH}`);
    }
  }
}

function classify(
  direction: "ceiling" | "floor",
  baseline: number,
  actual: number,
): MetricStatus {
  if (actual === baseline) {
    return "pass";
  }
  const growth = direction === "ceiling" ? actual > baseline : actual < baseline;
  return growth ? "regression" : "improvement";
}

export function readBaseline(snapshot: RepositorySnapshot, upgrade = false): Baseline {
  const baseline = parseBaseline(snapshot.readText(BASELINE_PATH));
  validateSchemaVersion(baseline);
  if (!upgrade) validateCounterVersion(baseline);
  validateMetricKeys(baseline);
  return baseline;
}

export function reference(snapshot: RepositorySnapshot, baseline = readBaseline(snapshot)): Baseline {
  const metrics = computeMetrics(snapshot);
  const numbers = new Map(baseline.numbers);
  for (const { name, direction } of METRIC_DEFINITIONS) {
    const value = metrics.get(name)?.actual;
    const bound = numbers.get(name);
    if (value === undefined || bound === undefined) throw new Error(`Missing metric ${name}`);
    numbers.set(name, direction === "ceiling" ? Math.min(bound, value) : Math.max(bound, value));
  }
  return { ...baseline, numbers };
}

export function evaluate(
  snapshot: RepositorySnapshot,
  baseline: Baseline,
  lcov?: string,
): MetricResult[] {
  const metrics = computeMetrics(snapshot);
  const rows: MetricResult[] = [];
  for (const definition of METRIC_DEFINITIONS) {
    const base = baseline.numbers.get(definition.name);
    const measured = metrics.get(definition.name);
    if (base === undefined || measured === undefined) {
      throw new Error(`metric ${definition.name} is missing from ${BASELINE_PATH}`);
    }
    rows.push({
      metric: definition.name,
      baseline: base,
      actual: measured.actual,
      delta: measured.actual - base,
      status: classify(definition.direction, base, measured.actual),
      offenders: measured.offenders,
    });
  }
  const report = lcov === undefined ? undefined : coverage(snapshot, lcov);
  for (const metric of COVERAGE_METRICS) {
    const base = baseline.numbers.get(metric);
    if (base === undefined) throw new Error(`coverage metric ${metric} is missing from ${BASELINE_PATH}`);
    const actual = report?.get(metric) ?? null;
    const below = actual !== null && baseline.coverageMeasured && actual < base;
    rows.push({
      metric, baseline: base, actual, offenders: [],
      delta: actual === null ? null : actual - base,
      status: actual === null ? "unmeasured" : below ? "regression" : "pass",
    });
  }
  return rows;
}

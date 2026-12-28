// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

// Aggregates required CI job results and tolerates one missing Desktop Rust OS
// once the other two operating systems pass.

import { appendFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

export interface DesktopRustResult {
  readonly label: string;
  readonly result: string;
}

export interface CiResultInputs {
  readonly repository: string;
  readonly dco: string;
  readonly expectedDco: string;
  readonly trailers: string;
  readonly expectedTrailers: string;
  readonly subjects: string;
  readonly expectedSubjects: string;
  readonly desktopRust: readonly DesktopRustResult[];
  readonly verus: string;
  readonly architecture: string;
  readonly nixNewest: string;
  readonly nixLegacy: string;
  readonly nixOutputs: string;
}

export interface CiResultEvaluation {
  readonly ok: boolean;
  readonly tolerated: boolean;
  readonly failures: readonly string[];
  readonly warning: string | undefined;
  readonly summary: string;
}

export const DESKTOP_RUST_CHECKS = [
  { env: "RUST_UBUNTU_RESULT", label: "Desktop Rust (ubuntu-24.04)" },
  { env: "RUST_WINDOWS_RESULT", label: "Desktop Rust (windows-2025)" },
  { env: "RUST_MACOS_RESULT", label: "Desktop Rust (macos-15)" },
] as const;

const DESKTOP_RUST_PASS_FLOOR = 2;
const VALID_RESULTS = new Set([
  "success",
  "failure",
  "cancelled",
  "skipped",
  "timed_out",
  "action_required",
  "neutral",
  "stale",
  "abandoned",
  "startup_failure",
]);

function resultOrMissing(value: string | undefined): string {
  return value !== undefined && value.length > 0 ? value : "missing";
}

export function readCiResultInputs(
  env: Readonly<Record<string, string | undefined>> = process.env,
): CiResultInputs {
  return {
    repository: resultOrMissing(env.REPOSITORY_RESULT),
    dco: resultOrMissing(env.DCO_RESULT),
    expectedDco: resultOrMissing(env.EXPECTED_DCO_RESULT),
    trailers: resultOrMissing(env.TRAILERS_RESULT),
    expectedTrailers: resultOrMissing(env.EXPECTED_TRAILERS_RESULT),
    subjects: resultOrMissing(env.SUBJECTS_RESULT),
    expectedSubjects: resultOrMissing(env.EXPECTED_SUBJECTS_RESULT),
    desktopRust: DESKTOP_RUST_CHECKS.map(({ env: name, label }) => ({
      label,
      result: resultOrMissing(env[name]),
    })),
    verus: resultOrMissing(env.VERUS_RESULT),
    architecture: resultOrMissing(env.ARCHITECTURE_RESULT),
    nixNewest: resultOrMissing(env.NEWEST_RESULT),
    nixLegacy: resultOrMissing(env.LEGACY_RESULT),
    nixOutputs: resultOrMissing(env.OUTPUTS_RESULT),
  };
}

function tableRow(label: string, result: string, required: string): string {
  return `| ${label} | ${result} | ${required} |`;
}

function formatSummary(
  inputs: CiResultInputs,
  desktopRustPassed: number,
  tolerated: boolean,
): string {
  const total = inputs.desktopRust.length;
  const aggregate = `${String(desktopRustPassed)}/${String(total)} passed${tolerated ? " (neutral)" : ""}`;
  const lines = [
    "| Checks | Result | Required |",
    "| --- | --- | --- |",
    tableRow("Repository", inputs.repository, "success"),
    tableRow("DCO sign-off", inputs.dco, inputs.expectedDco),
    tableRow("Commit trailer identities", inputs.trailers, inputs.expectedTrailers),
    tableRow("Commit subjects", inputs.subjects, inputs.expectedSubjects),
    ...inputs.desktopRust.map(({ label, result }) => tableRow(label, result, "success")),
    tableRow(
      "Desktop Rust",
      aggregate,
      `at least ${String(DESKTOP_RUST_PASS_FLOOR)} of ${String(total)}`,
    ),
    tableRow("Verus proof", inputs.verus, "success"),
    tableRow("Architecture", inputs.architecture, "success"),
    tableRow("Nix newest", inputs.nixNewest, "success"),
    tableRow("Nix legacy", inputs.nixLegacy, "success"),
    tableRow("Nix outputs", inputs.nixOutputs, "success"),
  ];
  return `${lines.join("\n")}\n`;
}

export function evaluateCiResult(inputs: CiResultInputs): CiResultEvaluation {
  const failures: string[] = [];
  const required: readonly (readonly [string, string, string])[] = [
    ["Repository", inputs.repository, "success"],
    ["DCO sign-off", inputs.dco, inputs.expectedDco],
    ["Commit trailer identities", inputs.trailers, inputs.expectedTrailers],
    ["Commit subjects", inputs.subjects, inputs.expectedSubjects],
    ["Verus proof", inputs.verus, "success"],
    ["Architecture", inputs.architecture, "success"],
    ["Nix newest", inputs.nixNewest, "success"],
    ["Nix legacy", inputs.nixLegacy, "success"],
    ["Nix outputs", inputs.nixOutputs, "success"],
  ];
  for (const [label, actual, expected] of required) {
    if (actual !== expected) failures.push(`${label}: expected ${expected}, got ${actual}`);
  }

  let desktopRustPassed = 0;
  for (const { label, result } of inputs.desktopRust) {
    if (!VALID_RESULTS.has(result)) failures.push(`${label}: unknown result ${result}`);
    if (result === "success") desktopRustPassed += 1;
  }
  if (desktopRustPassed < DESKTOP_RUST_PASS_FLOOR) {
    failures.push(
      `Desktop Rust: ${String(desktopRustPassed)}/${String(inputs.desktopRust.length)} OS checks passed; ` +
        `at least ${String(DESKTOP_RUST_PASS_FLOOR)} are required`,
    );
  }

  const tolerated = failures.length === 0 && desktopRustPassed < inputs.desktopRust.length;
  const missing = inputs.desktopRust
    .filter(({ result }) => result !== "success")
    .map(({ label, result }) => `${label} (${result})`)
    .join(", ");
  const warning = tolerated
    ? `Desktop Rust neutral: ${String(desktopRustPassed)}/${String(inputs.desktopRust.length)} OS checks passed; tolerated ${missing}`
    : undefined;
  return {
    ok: failures.length === 0,
    tolerated,
    failures,
    warning,
    summary: formatSummary(inputs, desktopRustPassed, tolerated),
  };
}

export function runCiResult(
  env: Readonly<Record<string, string | undefined>> = process.env,
): number {
  const evaluation = evaluateCiResult(readCiResultInputs(env));
  const summaryPath = env.GITHUB_STEP_SUMMARY;
  if (summaryPath !== undefined && summaryPath.length > 0) {
    appendFileSync(summaryPath, evaluation.summary);
  } else {
    process.stdout.write(evaluation.summary);
  }
  if (evaluation.warning !== undefined) console.log(`::warning::${evaluation.warning}`);
  if (!evaluation.ok) {
    console.error("CI checks failed:");
    for (const failure of evaluation.failures) console.error(`  ${failure}`);
    return 1;
  }
  return 0;
}

function isDirectInvocation(path: string | undefined): boolean {
  if (path === undefined) return false;
  try {
    return pathToFileURL(resolve(path)).href === import.meta.url;
  } catch {
    return false;
  }
}

if (isDirectInvocation(process.argv[1])) {
  process.exitCode = runCiResult();
}

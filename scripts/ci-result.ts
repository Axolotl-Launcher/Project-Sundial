// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import { appendFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

export interface DesktopRustResult {
  readonly label: string;
  readonly result: string;
  readonly expected: string;
}

export interface CiResultInputs {
  readonly changes: string;
  readonly repository: string;
  readonly commits: string;
  readonly expectedCommits: string;
  readonly desktopRust: readonly DesktopRustResult[];
  readonly verus: string;
  readonly expectedVerus: string;
  readonly architecture: string;
  readonly expectedArchitecture: string;
  readonly nixNewest: string;
  readonly expectedNixNewest: string;
  readonly nixLegacy: string;
  readonly expectedNixLegacy: string;
  readonly nixOutputs: string;
  readonly expectedNixOutputs: string;
}

export interface CiResultEvaluation {
  readonly ok: boolean;
  readonly tolerated: boolean;
  readonly failures: readonly string[];
  readonly warning: string | undefined;
  readonly summary: string;
}

export const DESKTOP_RUST_CHECKS = [
  {
    env: "RUST_UBUNTU_RESULT",
    expectedEnv: "EXPECTED_RUST_UBUNTU_RESULT",
    label: "Desktop Rust (ubuntu-24.04)",
  },
  {
    env: "RUST_WINDOWS_RESULT",
    expectedEnv: "EXPECTED_RUST_WINDOWS_RESULT",
    label: "Desktop Rust (windows-2025)",
  },
  {
    env: "RUST_MACOS_RESULT",
    expectedEnv: "EXPECTED_RUST_MACOS_RESULT",
    label: "Desktop Rust (macos-15)",
  },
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
const EXPECTED_RESULTS = new Set(["success", "skipped"]);

function resultOrMissing(value: string | undefined): string {
  return value !== undefined && value.length > 0 ? value : "missing";
}

export function readCiResultInputs(
  env: Readonly<Record<string, string | undefined>> = process.env,
): CiResultInputs {
  return {
    changes: resultOrMissing(env.CHANGES_RESULT),
    repository: resultOrMissing(env.REPOSITORY_RESULT),
    commits: resultOrMissing(env.COMMITS_RESULT),
    expectedCommits: resultOrMissing(env.EXPECTED_COMMITS_RESULT),
    desktopRust: DESKTOP_RUST_CHECKS.map(({ env: name, expectedEnv, label }) => ({
      label,
      result: resultOrMissing(env[name]),
      expected: resultOrMissing(env[expectedEnv]),
    })),
    verus: resultOrMissing(env.VERUS_RESULT),
    expectedVerus: resultOrMissing(env.EXPECTED_VERUS_RESULT),
    architecture: resultOrMissing(env.ARCHITECTURE_RESULT),
    expectedArchitecture: resultOrMissing(env.EXPECTED_ARCHITECTURE_RESULT),
    nixNewest: resultOrMissing(env.NEWEST_RESULT),
    expectedNixNewest: resultOrMissing(env.EXPECTED_NEWEST_RESULT),
    nixLegacy: resultOrMissing(env.LEGACY_RESULT),
    expectedNixLegacy: resultOrMissing(env.EXPECTED_LEGACY_RESULT),
    nixOutputs: resultOrMissing(env.OUTPUTS_RESULT),
    expectedNixOutputs: resultOrMissing(env.EXPECTED_OUTPUTS_RESULT),
  };
}

function tableRow(label: string, result: string, required: string): string {
  return `| ${label} | ${result} | ${required} |`;
}

function formatSummary(
  inputs: CiResultInputs,
  desktopRustPassed: number,
  desktopRustRequired: number,
  desktopRustFloor: number,
  tolerated: boolean,
  failures: readonly string[],
): string {
  const aggregate = `${String(desktopRustPassed)}/${String(desktopRustRequired)} passed${tolerated ? " (neutral)" : ""}`;
  const requiredDesktop = desktopRustRequired === 0
    ? "skipped"
    : `at least ${String(desktopRustFloor)} of ${String(desktopRustRequired)}`;
  const status = tolerated ? "Passed with a desktop exception" : "Passed";
  const lines = [
    failures.length > 0 ? "## CI result · Failed" : `## CI result · ${status}`,
    "",
    ...failures.map((failure) => `- ${failure}`),
    "",
    "| Checks | Result | Required |",
    "| --- | --- | --- |",
    tableRow("Changed areas", inputs.changes, "success"),
    tableRow("Repository", inputs.repository, "success"),
    tableRow("Commit policy", inputs.commits, inputs.expectedCommits),
    ...inputs.desktopRust.map(({ label, result, expected }) => tableRow(label, result, expected)),
    tableRow("Desktop Rust", aggregate, requiredDesktop),
    tableRow("Verus proof", inputs.verus, inputs.expectedVerus),
    tableRow("Architecture", inputs.architecture, inputs.expectedArchitecture),
    tableRow("Nix newest", inputs.nixNewest, inputs.expectedNixNewest),
    tableRow("Nix legacy", inputs.nixLegacy, inputs.expectedNixLegacy),
    tableRow("Nix outputs", inputs.nixOutputs, inputs.expectedNixOutputs),
  ];
  return `${lines.join("\n")}\n`;
}

export function evaluateCiResult(inputs: CiResultInputs): CiResultEvaluation {
  const failures: string[] = [];
  const expectedChecks: readonly (readonly [string, string])[] = [
    ["Commit policy", inputs.expectedCommits],
    ...inputs.desktopRust.map(({ label, expected }) => [label, expected] as const),
    ["Verus proof", inputs.expectedVerus],
    ["Architecture", inputs.expectedArchitecture],
    ["Nix newest", inputs.expectedNixNewest],
    ["Nix legacy", inputs.expectedNixLegacy],
    ["Nix outputs", inputs.expectedNixOutputs],
  ];
  for (const [label, expected] of expectedChecks) {
    if (!EXPECTED_RESULTS.has(expected)) failures.push(`${label}: invalid expected result`);
  }
  const required: readonly (readonly [string, string, string])[] = [
    ["Changed areas", inputs.changes, "success"],
    ["Repository", inputs.repository, "success"],
    ["Commit policy", inputs.commits, inputs.expectedCommits],
    ["Verus proof", inputs.verus, inputs.expectedVerus],
    ["Architecture", inputs.architecture, inputs.expectedArchitecture],
    ["Nix newest", inputs.nixNewest, inputs.expectedNixNewest],
    ["Nix legacy", inputs.nixLegacy, inputs.expectedNixLegacy],
    ["Nix outputs", inputs.nixOutputs, inputs.expectedNixOutputs],
  ];
  for (const [label, actual, expected] of required) {
    if (actual !== expected) failures.push(`${label}: expected ${expected}, got ${actual}`);
  }

  const requiredDesktop = inputs.desktopRust.filter(({ expected }) => expected === "success").length;
  const desktopFloor = Math.min(DESKTOP_RUST_PASS_FLOOR, requiredDesktop);
  let desktopRustPassed = 0;
  for (const { label, result, expected } of inputs.desktopRust) {
    if (!VALID_RESULTS.has(result)) failures.push(`${label}: unknown result ${result}`);
    if (expected !== "success") {
      if (result !== expected) failures.push(`${label}: expected ${expected}, got ${result}`);
      continue;
    }
    if (result === "success") desktopRustPassed += 1;
  }
  if (requiredDesktop > 0 && desktopRustPassed < desktopFloor) {
    failures.push(
      `Desktop Rust: ${String(desktopRustPassed)}/${String(requiredDesktop)} OS checks passed; ` +
        `at least ${String(desktopFloor)} are required`,
    );
  }

  const tolerated = failures.length === 0 && desktopRustPassed < requiredDesktop;
  const missing = inputs.desktopRust
    .filter(({ expected, result }) => expected === "success" && result !== "success")
    .map(({ label, result }) => `${label} (${result})`)
    .join(", ");
  const warning = tolerated
    ? `Desktop Rust neutral: ${String(desktopRustPassed)}/${String(requiredDesktop)} OS checks passed; tolerated ${missing}`
    : undefined;
  return {
    ok: failures.length === 0,
    tolerated,
    failures,
    warning,
    summary: formatSummary(inputs, desktopRustPassed, requiredDesktop, desktopFloor, tolerated, failures),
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
    for (const failure of evaluation.failures) console.error(`::error title=CI result::${failure}`);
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

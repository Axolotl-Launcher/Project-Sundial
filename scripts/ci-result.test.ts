// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { parse } from "yaml";

import {
  DESKTOP_RUST_CHECKS,
  evaluateCiResult,
  readCiResultInputs,
  runCiResult,
} from "./ci-result.ts";
import type { CiResultInputs } from "./ci-result.ts";

const CI_WORKFLOW = new URL("../.github/workflows/ci.yml", import.meta.url);
const NOT_FOUND = -1;

function inputs(overrides: Partial<CiResultInputs> = {}): CiResultInputs {
  return {
    changes: "success",
    repository: "success",
    commits: "success",
    expectedCommits: "success",
    desktopRust: [
      { label: "Desktop Rust (ubuntu-24.04)", result: "success", expected: "success" },
      { label: "Desktop Rust (windows-2025)", result: "success", expected: "success" },
      { label: "Desktop Rust (macos-15)", result: "success", expected: "success" },
    ],
    verus: "success",
    expectedVerus: "success",
    architecture: "success",
    expectedArchitecture: "success",
    nixNewest: "success",
    expectedNixNewest: "success",
    nixLegacy: "success",
    expectedNixLegacy: "success",
    nixOutputs: "success",
    expectedNixOutputs: "success",
    ...overrides,
  };
}

function envFrom(input: CiResultInputs): Record<string, string> {
  return {
    CHANGES_RESULT: input.changes,
    REPOSITORY_RESULT: input.repository,
    COMMITS_RESULT: input.commits,
    EXPECTED_COMMITS_RESULT: input.expectedCommits,
    RUST_UBUNTU_RESULT: input.desktopRust[0]?.result ?? "missing",
    EXPECTED_RUST_UBUNTU_RESULT: input.desktopRust[0]?.expected ?? "missing",
    RUST_WINDOWS_RESULT: input.desktopRust[1]?.result ?? "missing",
    EXPECTED_RUST_WINDOWS_RESULT: input.desktopRust[1]?.expected ?? "missing",
    RUST_MACOS_RESULT: input.desktopRust[2]?.result ?? "missing",
    EXPECTED_RUST_MACOS_RESULT: input.desktopRust[2]?.expected ?? "missing",
    VERUS_RESULT: input.verus,
    EXPECTED_VERUS_RESULT: input.expectedVerus,
    ARCHITECTURE_RESULT: input.architecture,
    EXPECTED_ARCHITECTURE_RESULT: input.expectedArchitecture,
    NEWEST_RESULT: input.nixNewest,
    EXPECTED_NEWEST_RESULT: input.expectedNixNewest,
    LEGACY_RESULT: input.nixLegacy,
    EXPECTED_LEGACY_RESULT: input.expectedNixLegacy,
    OUTPUTS_RESULT: input.nixOutputs,
    EXPECTED_OUTPUTS_RESULT: input.expectedNixOutputs,
  };
}

void test("all three Desktop Rust operating systems passing is a success", () => {
  const result = evaluateCiResult(inputs());
  assert.equal(result.ok, true);
  assert.equal(result.tolerated, false);
  assert.equal(result.warning, undefined);
  assert.match(result.summary, /\| Desktop Rust \| 3\/3 passed \| at least 2 of 3 \|/u);
  assert.match(result.summary, /\| Desktop Rust \(macos-15\) \| success \| success \|/u);
});

for (const thirdResult of ["failure", "cancelled", "skipped", "abandoned"]) {
  void test(`two Desktop Rust operating systems passing tolerates when the third is ${thirdResult}`, () => {
    const result = evaluateCiResult(
      inputs({
        desktopRust: [
          { label: "Desktop Rust (ubuntu-24.04)", result: "success", expected: "success" },
          { label: "Desktop Rust (windows-2025)", result: "success", expected: "success" },
          { label: "Desktop Rust (macos-15)", result: thirdResult, expected: "success" },
        ],
      }),
    );
    assert.equal(result.ok, true);
    assert.equal(result.tolerated, true);
    assert.match(result.warning ?? "", /Desktop Rust neutral: 2\/3 OS checks passed/u);
    assert.match(result.warning ?? "", new RegExp(`Desktop Rust \\(macos-15\\) \\(${thirdResult}\\)`, "u"));
    assert.match(result.summary, /\| Desktop Rust \| 2\/3 passed \(neutral\) \| at least 2 of 3 \|/u);
  });
}

void test("fewer than two Desktop Rust operating systems passing fails CI result", () => {
  const result = evaluateCiResult(
    inputs({
      desktopRust: [
        { label: "Desktop Rust (ubuntu-24.04)", result: "success", expected: "success" },
        { label: "Desktop Rust (windows-2025)", result: "failure", expected: "success" },
        { label: "Desktop Rust (macos-15)", result: "cancelled", expected: "success" },
      ],
    }),
  );
  assert.equal(result.ok, false);
  assert.equal(result.tolerated, false);
  assert.ok(result.failures.some((failure) => failure.startsWith("Desktop Rust: 1/3")));
  assert.match(result.summary, /\| Desktop Rust \| 1\/3 passed \| at least 2 of 3 \|/u);
});

void test("other required checks remain strict even when two Desktop Rust operating systems pass", () => {
  const result = evaluateCiResult(
    inputs({
      repository: "failure",
      desktopRust: [
        { label: "Desktop Rust (ubuntu-24.04)", result: "success", expected: "success" },
        { label: "Desktop Rust (windows-2025)", result: "success", expected: "success" },
        { label: "Desktop Rust (macos-15)", result: "cancelled", expected: "success" },
      ],
    }),
  );
  assert.equal(result.ok, false);
  assert.equal(result.tolerated, false);
  assert.equal(result.warning, undefined);
  assert.ok(result.failures.includes("Repository: expected success, got failure"));
});

void test("skipped PR-only checks match their expected skipped result", () => {
  const result = evaluateCiResult(
    inputs({
      commits: "skipped",
      expectedCommits: "skipped",
    }),
  );
  assert.equal(result.ok, true);
});

void test("a skipped macOS check on a pull request requires both remaining platforms", () => {
  const result = evaluateCiResult(
    inputs({
      desktopRust: [
        { label: "Desktop Rust (ubuntu-24.04)", result: "success", expected: "success" },
        { label: "Desktop Rust (windows-2025)", result: "success", expected: "success" },
        { label: "Desktop Rust (macos-15)", result: "skipped", expected: "skipped" },
      ],
    }),
  );
  assert.equal(result.ok, true);
  assert.equal(result.tolerated, false);
  assert.equal(result.warning, undefined);
  assert.match(result.summary, /\| Desktop Rust \(macos-15\) \| skipped \| skipped \|/u);
  assert.match(result.summary, /\| Desktop Rust \| 2\/2 passed \| at least 2 of 2 \|/u);
});

void test("a skipped macOS check on a pull request does not tolerate a Windows failure", () => {
  const result = evaluateCiResult(
    inputs({
      desktopRust: [
        { label: "Desktop Rust (ubuntu-24.04)", result: "success", expected: "success" },
        { label: "Desktop Rust (windows-2025)", result: "failure", expected: "success" },
        { label: "Desktop Rust (macos-15)", result: "skipped", expected: "skipped" },
      ],
    }),
  );
  assert.equal(result.ok, false);
  assert.ok(result.failures.some((failure) => failure.startsWith("Desktop Rust: 1/2")));
});

void test("skipped path-filtered areas match their expected skipped result", () => {
  const result = evaluateCiResult(
    inputs({
      desktopRust: [
        { label: "Desktop Rust (ubuntu-24.04)", result: "skipped", expected: "skipped" },
        { label: "Desktop Rust (windows-2025)", result: "skipped", expected: "skipped" },
        { label: "Desktop Rust (macos-15)", result: "skipped", expected: "skipped" },
      ],
      verus: "skipped",
      expectedVerus: "skipped",
      architecture: "skipped",
      expectedArchitecture: "skipped",
      nixNewest: "skipped",
      expectedNixNewest: "skipped",
      nixLegacy: "skipped",
      expectedNixLegacy: "skipped",
      nixOutputs: "skipped",
      expectedNixOutputs: "skipped",
    }),
  );
  assert.equal(result.ok, true);
  assert.equal(result.tolerated, false);
  assert.match(result.summary, /\| Desktop Rust \| 0\/0 passed \| skipped \|/u);
});

void test("an expected skipped area that ran or failed fails CI result", () => {
  const result = evaluateCiResult(
    inputs({
      verus: "success",
      expectedVerus: "skipped",
      nixLegacy: "failure",
      expectedNixLegacy: "skipped",
    }),
  );
  assert.equal(result.ok, false);
  assert.ok(result.failures.includes("Verus proof: expected skipped, got success"));
  assert.ok(result.failures.includes("Nix legacy: expected skipped, got failure"));
});

void test("a changed-areas failure fails CI result even when every conditional check is skipped", () => {
  const result = evaluateCiResult(
    inputs({
      changes: "failure",
      desktopRust: [
        { label: "Desktop Rust (ubuntu-24.04)", result: "skipped", expected: "skipped" },
        { label: "Desktop Rust (windows-2025)", result: "skipped", expected: "skipped" },
        { label: "Desktop Rust (macos-15)", result: "skipped", expected: "skipped" },
      ],
      verus: "skipped",
      expectedVerus: "skipped",
      architecture: "skipped",
      expectedArchitecture: "skipped",
      nixNewest: "skipped",
      expectedNixNewest: "skipped",
      nixLegacy: "skipped",
      expectedNixLegacy: "skipped",
      nixOutputs: "skipped",
      expectedNixOutputs: "skipped",
    }),
  );
  assert.equal(result.ok, false);
  assert.ok(result.failures.includes("Changed areas: expected success, got failure"));
});

void test("missing Desktop Rust result variables fail CI result", () => {
  const env = envFrom(inputs());
  delete env.RUST_MACOS_RESULT;
  const parsed = readCiResultInputs(env);
  const result = evaluateCiResult(parsed);
  assert.equal(result.ok, false);
  assert.ok(result.failures.some((failure) => failure.includes("unknown result missing")));
});

void test("runCiResult writes the summary and warning and returns zero when tolerated", (t) => {
  const directory = mkdtempSync(join(tmpdir(), "ci-result-"));
  try {
    const summaryPath = join(directory, "summary.md");
    const env = envFrom(
      inputs({
        desktopRust: [
          { label: "Desktop Rust (ubuntu-24.04)", result: "success", expected: "success" },
          { label: "Desktop Rust (windows-2025)", result: "success", expected: "success" },
          { label: "Desktop Rust (macos-15)", result: "cancelled", expected: "success" },
        ],
      }),
    );
    const log = t.mock.method(console, "log", () => undefined);
    assert.equal(runCiResult({ ...env, GITHUB_STEP_SUMMARY: summaryPath }), 0);
    assert.deepEqual(log.mock.calls.map((call) => call.arguments), [
      ["::warning::Desktop Rust neutral: 2/3 OS checks passed; tolerated Desktop Rust (macos-15) (cancelled)"],
    ]);
    const summary = readFileSync(summaryPath, "utf8");
    assert.match(summary, /\| Desktop Rust \| 2\/3 passed \(neutral\)/u);
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
});

void test("commit policy failures appear above the table and missing expectations fail closed", () => {
  const result = evaluateCiResult(inputs({ commits: "failure" }));
  assert.equal(result.ok, false);
  assert.match(result.summary, /^## CI result · Failed\n\n- Commit policy: expected success, got failure/u);
  const env = envFrom(inputs());
  delete env.COMMITS_RESULT;
  delete env.EXPECTED_COMMITS_RESULT;
  assert.equal(evaluateCiResult(readCiResultInputs(env)).ok, false);
});

interface WorkflowStep {
  readonly id?: string;
  readonly name?: string;
  readonly uses?: string;
  readonly with?: Record<string, string | number | boolean>;
  readonly env?: Record<string, string>;
  readonly run?: string;
}

interface WorkflowJob {
  readonly name?: string;
  readonly needs?: string | readonly string[];
  readonly if?: string;
  readonly "runs-on"?: string;
  readonly steps?: readonly WorkflowStep[];
}

function ciWorkflow(): Readonly<Record<string, WorkflowJob>> {
  const parsed = parse(readFileSync(CI_WORKFLOW, "utf8")) as {
    readonly jobs: Readonly<Record<string, WorkflowJob>>;
  };
  return parsed.jobs;
}

void test("ci.yml exposes every result variable and setup step to the CI result job", () => {
  const job = ciWorkflow()["ci-result"];
  assert.ok(job);
  for (const id of [
    "changes",
    "repository",
    "commits",
    "rust-ubuntu",
    "rust-windows",
    "rust-macos",
    "verus",
    "architecture",
    "nix-newest",
    "nix-legacy",
    "nix-outputs",
  ]) {
    assert.ok(job.needs?.includes(id), `ci-result must need ${id}`);
  }
  const steps = job.steps ?? [];
  const scriptIndex = steps.findIndex(({ run }) => run === "node scripts/ci-result.ts");
  const checkoutIndex = steps.findIndex(({ uses }) => uses?.startsWith("actions/checkout@"));
  const nodeIndex = steps.findIndex(({ uses }) => uses?.startsWith("actions/setup-node@"));
  assert.notEqual(scriptIndex, NOT_FOUND);
  assert.notEqual(checkoutIndex, NOT_FOUND);
  assert.notEqual(nodeIndex, NOT_FOUND);
  assert.ok(checkoutIndex < scriptIndex && nodeIndex < scriptIndex);
  assert.equal(steps[checkoutIndex]?.with?.["persist-credentials"], false);
  assert.equal(steps[nodeIndex]?.with?.["node-version-file"], "package.json");
  const env = steps[scriptIndex]?.env;
  assert.ok(env);
  assert.equal(env.CHANGES_RESULT, "${{ needs.changes.result }}");
  const resultJobs = new Map([
    ["RUST_UBUNTU_RESULT", "rust-ubuntu"],
    ["RUST_WINDOWS_RESULT", "rust-windows"],
    ["RUST_MACOS_RESULT", "rust-macos"],
  ] as const);
  for (const { env: name } of DESKTOP_RUST_CHECKS) {
    assert.equal(env[name], `\${{ needs.${resultJobs.get(name) ?? ""}.result }}`);
  }
});

void test("ci.yml names the Desktop Rust jobs and keeps their step ids", () => {
  const jobs = ciWorkflow();
  assert.equal(jobs["rust-ubuntu"]?.name, "Desktop Rust (ubuntu-24.04)");
  assert.equal(jobs["rust-windows"]?.name, "Desktop Rust (windows-2025)");
  assert.equal(jobs["rust-macos"]?.name, "Desktop Rust (macos-15)");
  for (const id of ["rust-ubuntu", "rust-windows", "rust-macos"]) {
    const checks = jobs[id]?.steps?.flatMap((step) => step.id ? [step.id] : []);
    assert.deepEqual(checks, ["clippy", "workspace", "gpu", "tools", "probe", "smoke"]);
  }
});

void test("CI runs the changed-area classifier from the trusted base commit with an all-areas fallback", () => {
  const step = ciWorkflow().changes?.steps?.find(({ id }) => id === "areas");
  assert.ok(step?.run);
  assert.match(step.run, /git show "\$BASE_SHA:scripts\/changed-areas\.ts" > "\$trusted"/u);
  assert.match(step.run, /Trusted changed-areas classifier unavailable/u);
});

void test("CI limits fan-out and uses changed-area gates on conditional jobs", () => {
  const jobs = ciWorkflow();
  const repository = parse(readFileSync(new URL("./repo-check.yml", CI_WORKFLOW), "utf8")) as {
    readonly jobs: Readonly<Record<string, WorkflowJob>>;
  };
  assert.deepEqual(Object.keys(repository.jobs).sort(), ["dependencies", "guardrails"]);
  assert.deepEqual(Object.keys(jobs).filter((id) => jobs[id]?.needs === undefined).sort(), [
    "changes",
    "commits",
    "repository",
  ]);
  const expectedNeeds: Readonly<Record<string, readonly string[]>> = {
    architecture: ["changes"],
    verus: ["changes", "repository", "architecture"],
    "rust-ubuntu": ["changes", "repository", "verus"],
    "rust-windows": ["changes", "repository"],
    "rust-macos": ["changes", "repository"],
    "nix-newest": ["changes", "repository", "commits"],
    "nix-legacy": ["changes", "repository", "nix-newest"],
    "nix-outputs": ["changes", "repository", "nix-newest", "nix-legacy"],
  };
  for (const [id, needs] of Object.entries(expectedNeeds)) {
    const job = jobs[id];
    assert.ok(job, id);
    const actual = typeof job.needs === "string" ? [job.needs] : job.needs;
    assert.deepEqual(actual, needs, id);
  }
  for (const id of ["verus", "rust-ubuntu", "rust-windows", "rust-macos", "nix-newest", "nix-legacy"]) {
    assert.match(jobs[id]?.if ?? "", /needs\.changes\.outputs\./u, id);
  }
});

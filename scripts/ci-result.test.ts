// SPDX-FileCopyrightText: 2026 Axolotl Team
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
    repository: "success",
    commits: "success",
    expectedCommits: "success",
    desktopRust: [
      { label: "Desktop Rust (ubuntu-24.04)", result: "success" },
      { label: "Desktop Rust (windows-2025)", result: "success" },
      { label: "Desktop Rust (macos-15)", result: "success" },
    ],
    verus: "success",
    architecture: "success",
    nixNewest: "success",
    nixLegacy: "success",
    nixOutputs: "success",
    ...overrides,
  };
}

function envFrom(input: CiResultInputs): Record<string, string> {
  const env: Record<string, string> = {
    REPOSITORY_RESULT: input.repository,
    COMMITS_RESULT: input.commits,
    EXPECTED_COMMITS_RESULT: input.expectedCommits,
    RUST_UBUNTU_RESULT: input.desktopRust[0]?.result ?? "missing",
    RUST_WINDOWS_RESULT: input.desktopRust[1]?.result ?? "missing",
    RUST_MACOS_RESULT: input.desktopRust[2]?.result ?? "missing",
    VERUS_RESULT: input.verus,
    ARCHITECTURE_RESULT: input.architecture,
    NEWEST_RESULT: input.nixNewest,
    LEGACY_RESULT: input.nixLegacy,
    OUTPUTS_RESULT: input.nixOutputs,
  };
  return env;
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
          { label: "Desktop Rust (ubuntu-24.04)", result: "success" },
          { label: "Desktop Rust (windows-2025)", result: "success" },
          { label: "Desktop Rust (macos-15)", result: thirdResult },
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
        { label: "Desktop Rust (ubuntu-24.04)", result: "success" },
        { label: "Desktop Rust (windows-2025)", result: "failure" },
        { label: "Desktop Rust (macos-15)", result: "cancelled" },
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
        { label: "Desktop Rust (ubuntu-24.04)", result: "success" },
        { label: "Desktop Rust (windows-2025)", result: "success" },
        { label: "Desktop Rust (macos-15)", result: "cancelled" },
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

void test("missing Desktop Rust result variables fail CI result", () => {
  const input = inputs();
  const env = envFrom(input);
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
          { label: "Desktop Rust (ubuntu-24.04)", result: "success" },
          { label: "Desktop Rust (windows-2025)", result: "success" },
          { label: "Desktop Rust (macos-15)", result: "cancelled" },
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

void test("ci.yml exposes each Desktop Rust OS result to the CI result job", () => {
  const workflow = parse(readFileSync(CI_WORKFLOW, "utf8")) as {
    readonly jobs: Readonly<
      Record<
        string,
        {
          readonly name?: string;
          readonly needs?: readonly string[];
          readonly "runs-on"?: string;
          readonly steps?: readonly {
            readonly id?: string;
            readonly uses?: string;
            readonly with?: Record<string, string | number | boolean>;
            readonly env?: Record<string, string>;
            readonly run?: string;
          }[];
        }
      >
    >;
  };
  const job = workflow.jobs["ci-result"];
  assert.ok(job);
  for (const id of ["rust-ubuntu", "rust-windows", "rust-macos"]) {
    assert.ok(job.needs?.includes(id), `ci-result must need ${id}`);
  }
  assert.equal(job.needs?.includes("rust"), false);
  const steps = job.steps ?? [];
  const scriptIndex = steps.findIndex(({ run }) => run === "node scripts/ci-result.ts");
  assert.notEqual(scriptIndex, NOT_FOUND);
  const checkoutIndex = steps.findIndex(({ uses }) => uses?.startsWith("actions/checkout@"));
  assert.notEqual(checkoutIndex, NOT_FOUND);
  assert.ok(checkoutIndex < scriptIndex, "ci-result must check out the workspace before running its script");
  const nodeIndex = steps.findIndex(({ uses }) => uses?.startsWith("actions/setup-node@"));
  assert.notEqual(nodeIndex, NOT_FOUND);
  assert.ok(nodeIndex < scriptIndex, "ci-result must set up Node.js before running its script");
  assert.equal(steps[checkoutIndex]?.with?.["persist-credentials"], false);
  assert.equal(steps[nodeIndex]?.with?.["node-version-file"], "package.json");
  const step = steps[scriptIndex];
  assert.ok(step?.env);
  for (const { env } of DESKTOP_RUST_CHECKS) {
    assert.equal(step.env[env], `\${{ needs.${env.replace("_RESULT", "").replace("RUST_", "rust-").toLowerCase()}.result }}`);
  }
  assert.equal(workflow.jobs["rust-ubuntu"]?.name, "Desktop Rust (ubuntu-24.04)");
  assert.equal(workflow.jobs["rust-windows"]?.name, "Desktop Rust (windows-2025)");
  assert.equal(workflow.jobs["rust-macos"]?.name, "Desktop Rust (macos-15)");
  for (const id of ["rust-ubuntu", "rust-windows", "rust-macos"]) {
    const checks = workflow.jobs[id]?.steps?.flatMap((step) => step.id ? [step.id] : []);
    assert.deepEqual(checks, ["clippy", "workspace", "gpu", "tools", "probe", "smoke"]);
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

void test("CI limits fan-out without gating independent checks on earlier results", () => {
  interface Workflow {
    readonly jobs: Record<string, { readonly needs?: string | string[]; readonly if?: string }>;
  }
  const { jobs } = parse(readFileSync(CI_WORKFLOW, "utf8")) as Workflow;
  const repository = parse(readFileSync(new URL("./repo-check.yml", CI_WORKFLOW), "utf8")) as Workflow;
  assert.deepEqual(Object.keys(repository.jobs).sort(), ["dependencies", "guardrails"]);
  assert.deepEqual(Object.keys(jobs).filter((id) => !jobs[id]?.needs).sort(), ["architecture", "commits", "repository"]);
  for (const [id, predecessor] of Object.entries({
    verus: "architecture",
    "rust-ubuntu": "verus",
    "nix-newest": "commits",
    "nix-legacy": "nix-newest",
  })) {
    assert.deepEqual(jobs[id]?.needs, ["repository", predecessor]);
    assert.equal(jobs[id].if, "${{ !cancelled() && needs.repository.result == 'success' }}");
  }
  assert.deepEqual(jobs["nix-outputs"]?.needs, ["repository", "nix-newest", "nix-legacy"]);
  for (const id of ["rust-windows", "rust-macos"]) assert.equal(jobs[id]?.needs, "repository");
});

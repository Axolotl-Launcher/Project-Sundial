// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { parse } from "yaml";
import { taskChecks } from "./publish-task-checks.ts";

const REPO = "owner/project";
const SHA_LENGTH = 40;
const HEAD = "a".repeat(SHA_LENGTH);
const RUN = { id: 42, run_attempt: 1, path: ".github/workflows/ci.yml", event: "pull_request", head_sha: HEAD };
const STEP = { name: "Check pull request commits", number: 7, conclusion: "success" };
const JOB = { id: 19, name: "Commit policy", steps: [STEP] };

void test("commit tasks keep their own results, log links and attempt identity", () => {
  const jobs = [{ ...JOB, steps: [
    STEP,
    { ...STEP, name: "Check pushed commits", conclusion: "skipped" },
    { name: "Check pull request co-authors", number: 9, conclusion: "failure" },
    { name: "Check pull request commit subjects", number: 11, conclusion: "success" },
  ] }];
  const checks = taskChecks(REPO, RUN, jobs);
  assert.deepEqual(checks.map(({ conclusion }) => conclusion), ["success", "failure", "success"]);
  const [dco, trailers] = checks;
  assert.equal(dco?.name, "Task / CI / Commit policy / DCO sign-off");
  assert.equal(trailers?.head_sha, HEAD);
  assert.equal(trailers.details_url, "https://github.com/owner/project/actions/runs/42/job/19#step:9:1");
  assert.deepEqual(taskChecks(REPO, RUN, jobs), checks);
  const [retry] = taskChecks(REPO, { ...RUN, run_attempt: 2 }, jobs);
  assert.notEqual(retry?.external_id, dco.external_id);
});

void test("unrecognized jobs, steps and workflows cannot mint checks", () => {
  assert.deepEqual(taskChecks(REPO, RUN, [
    { ...JOB, name: "CI result" },
    { ...JOB, steps: [{ ...STEP, name: "Pull request title" }] },
    { ...JOB, steps: [{ ...STEP, conclusion: null }] },
  ]), []);
  assert.deepEqual(taskChecks(REPO, { ...RUN, path: ".github/workflows/other.yml" }, [JOB]), []);
  assert.throws(() => taskChecks(REPO, { ...RUN, head_sha: "main" }, [JOB]), /Invalid workflow run/u);
});

void test("only trusted impact reports can select the PR head from matrix job metadata", () => {
  const run = { ...RUN, path: ".github/workflows/pr-impact-publish.yml", event: "workflow_run" };
  const head = "b".repeat(SHA_LENGTH);
  const job = { ...JOB, name: `report (123) / Analyze impact @ ${head}`, steps: [{ ...STEP, name: "Build the code graph" }] };
  const [check] = taskChecks(REPO, run, [job]);
  assert.equal(check?.head_sha, head);
  assert.deepEqual(taskChecks(REPO, { ...run, event: "pull_request" }, [job]), []);
  assert.deepEqual(taskChecks(REPO, run, [{ ...job, name: "Analyze impact @ main" }]), []);
});

interface Workflow {
  readonly jobs: Record<string, { readonly name?: string; readonly steps: { name?: string; id?: string }[] }>;
}

function workflow(file: string): Workflow {
  return parse(readFileSync(new URL(`../.github/workflows/${file}.yml`, import.meta.url), "utf8")) as Workflow;
}

void test("the publisher recognizes the individual checks in multi-task workflows", () => {
  for (const [source, file, id, name] of [
    ["ci", "ci", "rust-ubuntu", "Desktop Rust (ubuntu-24.04)"],
    ["ci", "ci", "rust-windows", "Desktop Rust (windows-2025)"],
    ["ci", "ci", "rust-macos", "Desktop Rust (macos-15)"],
    ["ci", "repo-check", "guardrails", "Repository checks / Guardrails and hooks"],
    ["ci", "repo-check", "dependencies", "Repository checks / Rust dependency policy"],
    ["ci", "nix-cache", "build", "Nix newest / Newest binary"],
    ["ci", "nix-cache", "build", "Nix legacy / Legacy binary"],
    ["canary", "linux-release", "packages", "Linux x86_64 / Packages"],
    ["release", "windows-release", "portable", "Windows x86_64 / Portable package"],
    ["release", "release", "publish", "Publish"],
    ["coverage", "coverage", "coverage", "coverage"],
    ["pr-standard", "pr-standard", "standard", "Pull request standard"],
  ] as const) {
    const job = workflow(file).jobs[id];
    assert.ok(job);
    const steps = job.steps.map((step, index) => ({ ...STEP, name: step.name ?? "", number: index + 1 }));
    const checks = taskChecks(REPO, { ...RUN, path: `.github/workflows/${source}.yml` }, [{ ...JOB, name, steps }]);
    assert.ok(checks.length > 1, name);
    assert.equal(new Set(checks.map((check) => check.name)).size, checks.length);
  }
});

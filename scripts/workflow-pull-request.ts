// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import { execFileSync } from "node:child_process";
import { appendFileSync, readFileSync } from "node:fs";

interface Association {
  readonly number: number;
}

interface WorkflowRun {
  readonly id: number;
  readonly head_branch: string;
  readonly head_sha: string;
  readonly head_repository: { readonly id: number; readonly owner: { readonly login: string } } | null;
  readonly pull_requests: readonly Association[];
}

interface WorkflowJob {
  readonly name: string;
  readonly conclusion: string | null;
}

interface WorkflowJobPage {
  readonly jobs: readonly WorkflowJob[];
}

interface OpenPullRequest extends Association {
  readonly base: { readonly sha: string };
  readonly head: {
    readonly ref: string;
    readonly sha: string;
    readonly repo: { readonly id: number } | null;
  };
}

const COMMIT_SHA = /^[a-f0-9]{40}$/;

export function matchingPullRequests(
  run: WorkflowRun,
  candidates: readonly OpenPullRequest[],
  mode: "triage" | "impact",
): OpenPullRequest[] {
  return candidates.filter((pr) =>
    Number.isSafeInteger(pr.number) && pr.number > 0 &&
    COMMIT_SHA.test(pr.base.sha) &&
    pr.head.repo !== null && pr.head.repo.id === run.head_repository?.id &&
    COMMIT_SHA.test(pr.head.sha) && (mode === "triage" || pr.head.sha === run.head_sha) &&
    (run.pull_requests.length === 0 ? pr.head.ref === run.head_branch :
      run.pull_requests.some(({ number }) => number === pr.number)));
}

export type ImpactSignalMode = "analyze" | "invalidate";

export function impactSignalMode(jobs: readonly WorkflowJob[]): ImpactSignalMode | undefined {
  if (jobs.some(({ name, conclusion }) => name === "signal" && conclusion === "success")) return "analyze";
  if (jobs.some(({ name, conclusion }) => name === "invalidate" && conclusion === "success")) return "invalidate";
  return undefined;
}

function workflowRunJobs(repository: string, runId: number): readonly WorkflowJob[] {
  const response = execFileSync("gh", [
    "api", "--method", "GET", `repos/${repository}/actions/runs/${String(runId)}/jobs`, "--paginate", "--slurp",
  ], { encoding: "utf8" });
  const pages = JSON.parse(response) as WorkflowJobPage[];
  return pages.flatMap(({ jobs }) => jobs);
}

function openPullRequests(repository: string, run: WorkflowRun, mode: "triage" | "impact"): OpenPullRequest[] {
  if (run.head_repository === null || !COMMIT_SHA.test(run.head_sha)) {
    return [];
  }
  const owner = run.head_repository.owner.login;
  const filter = run.pull_requests.length === 0 ? ["-f", `head=${owner}:${run.head_branch}`] : [];
  const response = execFileSync("gh", [
    "api", "--method", "GET", `repos/${repository}/pulls`, "--paginate", "--slurp",
    "-f", "state=open", ...filter,
  ], { encoding: "utf8" });
  const pages = JSON.parse(response) as OpenPullRequest[][];
  return matchingPullRequests(run, pages.flat(), mode);
}

function resolvePullRequest(): void {
  const { GITHUB_EVENT_PATH, GITHUB_OUTPUT, GITHUB_REPOSITORY } = process.env;
  const mode = process.argv[2];
  if (!GITHUB_EVENT_PATH || !GITHUB_OUTPUT || !GITHUB_REPOSITORY) {
    throw new Error("The workflow event, output path and repository are required");
  }
  if (mode !== "triage" && mode !== "impact") {
    throw new Error("Expected triage or impact resolution mode");
  }
  const event = JSON.parse(readFileSync(GITHUB_EVENT_PATH, "utf8")) as { workflow_run: WorkflowRun };
  const signalMode = mode === "impact"
    ? impactSignalMode(workflowRunJobs(GITHUB_REPOSITORY, event.workflow_run.id)) ?? "none"
    : "analyze";
  const targets = signalMode === "none"
    ? []
    : openPullRequests(GITHUB_REPOSITORY, event.workflow_run, mode)
      .map((pr) => ({ number: pr.number, head: pr.head.sha, base: pr.base.sha }));
  appendFileSync(GITHUB_OUTPUT, `mode=${signalMode}\ntargets=${JSON.stringify(targets)}\n`);
}

if (import.meta.main) {
  resolvePullRequest();
}

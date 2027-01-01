// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { parse } from "yaml";

const PR_META = new URL("../.github/workflows/pr-meta.yml", import.meta.url);
const PR_IMPACT = new URL("../.github/workflows/pr-impact-analysis.yml", import.meta.url);
const PUBLISH = new URL("../.github/workflows/pr-impact-publish.yml", import.meta.url);

interface Job {
  readonly if?: string;
  readonly permissions?: Readonly<Record<string, string>>;
  readonly outputs?: Readonly<Record<string, string>>;
}

interface Workflow {
  readonly name?: string;
  readonly on?: {
    readonly pull_request?: { readonly types?: readonly string[] };
    readonly pull_request_review?: { readonly types?: readonly string[] };
    readonly workflow_run?: { readonly workflows?: readonly string[] };
  };
  readonly jobs: Readonly<Record<string, Job>>;
}

function workflow(url: URL): Workflow {
  return parse(readFileSync(url, "utf8")) as Workflow;
}

void test("PR metadata merges the lightweight pull request checks into one workflow", () => {
  const parsed = workflow(PR_META);
  assert.equal(parsed.name, "PR metadata");
  for (const type of ["opened", "edited", "reopened", "synchronize", "ready_for_review"]) {
    assert.ok(parsed.on?.pull_request?.types?.includes(type), type);
  }
  for (const id of ["standard", "title", "triage"]) {
    const job = parsed.jobs[id];
    assert.ok(job, id);
    assert.doesNotMatch(job.if ?? "", /github\.event_name == 'pull_request'/u, id);
  }
  assert.equal(parsed.jobs.signal, undefined);
});

void test("PR impact analyzes on ready events and invalidates stale reports on pushes", () => {
  const parsed = workflow(PR_IMPACT);
  assert.equal(parsed.name, "PR impact");
  assert.deepEqual(parsed.on?.pull_request?.types, ["opened", "ready_for_review", "synchronize"]);
  assert.match(parsed.jobs.signal?.if ?? "", /github\.event\.pull_request\.draft == false/u);
  assert.match(parsed.jobs.signal?.if ?? "", /github\.event\.action != 'synchronize'/u);
  assert.match(parsed.jobs.invalidate?.if ?? "", /github\.event\.action == 'synchronize'/u);
});

void test("PR impact publication separates analysis from invalidation with action read access", () => {
  const parsed = workflow(PUBLISH);
  assert.deepEqual(parsed.on?.workflow_run?.workflows, ["PR impact"]);
  const resolve = parsed.jobs.resolve;
  assert.ok(resolve);
  assert.equal(resolve.permissions?.actions, "read");
  assert.match(resolve.outputs?.mode ?? "", /steps\.pr\.outputs\.mode/u);
  assert.ok(parsed.jobs.invalidate);
});

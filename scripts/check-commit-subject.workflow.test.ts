// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import type { SpawnSyncReturns } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { parse } from "yaml";

import { commit, git, withRepository } from "./check-commit-message.fixtures.ts";

const CHECKER = fileURLToPath(new URL("./check-commit-subject.ts", import.meta.url));
const CI_WORKFLOW = new URL("../.github/workflows/ci.yml", import.meta.url);
const TITLE_WORKFLOW = new URL("../.github/workflows/pr-meta.yml", import.meta.url);

interface Step {
  readonly name?: string;
  readonly id?: string;
  readonly if?: string;
  readonly env?: Readonly<Record<string, string>>;
  readonly run?: string;
  readonly with?: Readonly<Record<string, string | number>>;
}

interface Job {
  readonly name?: string;
  readonly if?: string;
  readonly needs?: readonly string[];
  readonly permissions?: Readonly<Record<string, string>>;
  readonly steps?: readonly Step[];
}

interface Workflow {
  readonly on?: unknown;
  readonly env?: Readonly<Record<string, string>>;
  readonly jobs: Readonly<Record<string, Job>>;
}

function workflow(url: URL): Workflow {
  return parse(readFileSync(url, "utf8")) as Workflow;
}

function stepNamed(job: Job | undefined, name: string): Step & { readonly run: string } {
  const step = job?.steps?.find((candidate) => candidate.name === name);
  assert.ok(step?.run !== undefined, `missing step ${name}`);
  return { ...step, run: step.run };
}

function eventStep(job: Job | undefined, event: "pull_request" | "push"): Step & { readonly run: string } {
  const step = job?.steps?.find(({ if: condition, id }) => id?.startsWith("subjects_") && condition?.includes(`github.event_name == '${event}'`));
  assert.ok(step?.run !== undefined, `missing command for ${event}`);
  return { ...step, run: step.run };
}

function gitBash(cwd: string): string {
  if (process.platform !== "win32") return "bash";
  return join(git(cwd, "--exec-path"), "..", "..", "..", "bin", "bash.exe");
}

function runStep(cwd: string, run: string, env: Readonly<Record<string, string>>): SpawnSyncReturns<string> {
  writeFileSync(join(cwd, "check-commit-subject.mts"), readFileSync(CHECKER));
  return spawnSync(gitBash(cwd), ["-e", "-o", "pipefail", "-c", run], {
    cwd,
    encoding: "utf8",
    env: { ...process.env, RUNNER_TEMP: cwd, ...env },
  });
}

void test("ci.yml pins and runs the subject checker for both events", () => {
  const parsed = workflow(CI_WORKFLOW);
  assert.match(parsed.env?.SUBJECT_CHECKER_BLOB ?? "", /^[0-9a-f]{40,64}$/u);
  const subjects = parsed.jobs.commits;
  assert.ok(subjects);
  assert.equal(subjects.name, "Commit policy");
  assert.ok(parsed.jobs["ci-result"]?.needs?.includes("commits"));

  const prepare = subjects.steps?.find(({ name }) => name === "Prepare the pinned subject checker");
  assert.ok(prepare?.run?.includes('git cat-file blob "$SUBJECT_CHECKER_BLOB"'));
  assert.ok(prepare?.run?.includes('"$RUNNER_TEMP/check-commit-subject.mts"'));
  const pullRequest = eventStep(subjects, "pull_request");
  assert.match(pullRequest.run, /--range "\$base" HEAD/);
  assert.doesNotMatch(pullRequest.run, /--main-range/);
  const push = eventStep(subjects, "push");
  assert.match(push.run, /--main-range "\$BEFORE" "\$AFTER"/);
  assert.ok(push.env);
  assert.equal(push.env.BEFORE, "${{ github.event.before }}");
  assert.equal(push.env.AFTER, "${{ github.event.after }}");
  assert.equal([pullRequest, push].some(({ env }) => env?.BOT_EVENT !== undefined), false);

  const check = parsed.jobs["ci-result"]?.steps?.find(
    ({ name }) => name === "Require checks and summarize results",
  );
  assert.ok(check);
  assert.equal(check.env?.COMMITS_RESULT, "${{ needs.commits.result }}");
  assert.equal(check.run, "node scripts/ci-result.ts");
  const script = readFileSync(new URL("./ci-result.ts", import.meta.url), "utf8");
  assert.match(script, /Commit policy/);
});

void test("pr-title.yml checks edited titles from the trusted base history", () => {
  const parsed = workflow(TITLE_WORKFLOW);
  const triggers = parsed.on as { readonly pull_request?: {
    readonly types?: readonly string[];
    readonly branches?: readonly string[];
  } } | undefined;
  for (const type of ["opened", "edited", "reopened", "synchronize", "ready_for_review"]) {
    assert.ok(triggers?.pull_request?.types?.includes(type), type);
  }
  assert.deepEqual(triggers?.pull_request?.branches, ["main"]);
  assert.equal(
    parsed.env?.SUBJECT_CHECKER_BLOB,
    workflow(CI_WORKFLOW).env?.SUBJECT_CHECKER_BLOB,
  );

  const title = parsed.jobs.title;
  assert.ok(title);
  assert.equal(title.name, "Pull request title");
  assert.deepEqual(title.permissions, { contents: "read" });
  const checkout = title.steps?.find(({ name }) => name === "Check out the base history");
  assert.ok(checkout?.with);
  assert.equal(checkout.with.ref, "${{ github.event.pull_request.base.sha }}");
  assert.equal(checkout.with["fetch-depth"], 0);
  const prepare = title.steps?.find(({ name }) => name === "Prepare the pinned subject checker");
  assert.ok(prepare?.run?.includes('git cat-file blob "$SUBJECT_CHECKER_BLOB"'));

  const check = stepNamed(title, "Check pull request title");
  assert.equal(check.env?.PR_TITLE, "${{ github.event.pull_request.title }}");
  assert.match(check.run, /--title "\$PR_TITLE"/);
  assert.doesNotMatch(check.run, /github\.event/);
});

void test("the PR title workflow accepts and rejects titles through its shell step", () => {
  const check = stepNamed(workflow(TITLE_WORKFLOW).jobs.title, "Check pull request title");
  const cwd = mkdtempSync(join(tmpdir(), "pr-title-check-"));
  try {
    const valid = runStep(cwd, check.run, { PR_TITLE: "feat(seed-map): Add a structure preview" });
    assert.equal(valid.status, 0, valid.stderr);
    const invalid = runStep(cwd, check.run, { PR_TITLE: "Add a structure preview" });
    assert.equal(invalid.status, 1);
    assert.match(invalid.stderr, /Conventional Commit/);
  } finally {
    rmSync(cwd, { recursive: true, force: true });
  }
});

void test("ci.yml subject steps run against a temporary repository", () => {
  withRepository((cwd) => {
    commit(cwd, "feat: add a pull request change");
    const pullRequest = eventStep(workflow(CI_WORKFLOW).jobs.commits, "pull_request");
    const checked = runStep(cwd, pullRequest.run, {});
    assert.equal(checked.status, 0, checked.stderr);
  });

  withRepository((cwd) => {
    commit(cwd, "feat: add a pushed change (#232)");
    const push = eventStep(workflow(CI_WORKFLOW).jobs.commits, "push");
    const checked = runStep(cwd, push.run, {
      BEFORE: git(cwd, "rev-parse", "main"),
      AFTER: git(cwd, "rev-parse", "HEAD"),
    });
    assert.equal(checked.status, 0, checked.stderr);
  });
});

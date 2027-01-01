// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import type { SpawnSyncReturns } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";

import { parse } from "yaml";

import { CHECKER, SIGN_OFF, commit, commitMessage, git, withRepository } from "./check-commit-message.fixtures.ts";

const WORKFLOW = new URL("../.github/workflows/ci.yml", import.meta.url);

interface Step {
  readonly name?: string;
  readonly id?: string;
  readonly if?: string;
  readonly env?: Readonly<Record<string, string>>;
  readonly run?: string;
}

interface Job {
  readonly if?: string;
  readonly needs?: readonly string[];
  readonly steps?: readonly Step[];
}

interface Workflow {
  readonly env?: Readonly<Record<string, string>>;
  readonly jobs: Readonly<Record<string, Job>>;
}

function workflow(): Workflow {
  return parse(readFileSync(WORKFLOW, "utf8")) as Workflow;
}

function markerStep(event: "pull_request" | "push"): Step & { readonly run: string } {
  const step = workflow().jobs.commits?.steps?.find(
    ({ if: condition, id }) => id?.startsWith("trailers_") && condition?.includes(`github.event_name == '${event}'`),
  );
  assert.ok(step?.run !== undefined, `missing trailer command for ${event}`);
  return { ...step, run: step.run };
}

function gitBash(cwd: string): string {
  if (process.platform !== "win32") return "bash";
  return join(git(cwd, "--exec-path"), "..", "..", "..", "bin", "bash.exe");
}

function checkMarkerEvent(
  cwd: string,
  event: "pull_request" | "push",
  botEvent: boolean,
): SpawnSyncReturns<string> {
  writeFileSync(join(cwd, "check-commit-message.mts"), readFileSync(CHECKER));
  return spawnSync(gitBash(cwd), ["-e", "-o", "pipefail", "-c", markerStep(event).run], {
    cwd,
    encoding: "utf8",
    env: {
      ...process.env,
      BOT_EVENT: String(botEvent),
      BEFORE: git(cwd, "rev-parse", "main"),
      AFTER: git(cwd, "rev-parse", "HEAD"),
      RUNNER_TEMP: cwd,
    },
  });
}

void test("a bot pull request still runs the co-author check", () => {
  withRepository((cwd) => {
    const sha = commitMessage(cwd, [
      "feat: agent from a bot pull request",
      "",
      "Co-authored-by: Claude Code <noreply@anthropic.com>",
      SIGN_OFF,
      "",
    ].join("\n"));
    const result = checkMarkerEvent(cwd, "pull_request", true);
    assert.equal(result.status, 1, result.stderr);
    assert.ok(result.stderr.includes(sha), result.stderr);
  });

  withRepository((cwd) => {
    commit(cwd, "feat: human from a bot pull request", "-s");
    const result = checkMarkerEvent(cwd, "pull_request", true);
    assert.equal(result.status, 0, result.stderr);
  });
});

void test("a bot main push still checks merge commits", () => {
  withRepository((cwd) => {
    git(cwd, "switch", "--quiet", "-c", "topic", "main");
    commit(cwd, "feat: signed topic", "-s");
    git(cwd, "switch", "--quiet", "change");
    git(cwd, "merge", "--quiet", "--no-ff", "--no-edit", "-m", [
      "Merge topic",
      "",
      "Co-authored-by: Claude Opus 4.6 <noreply@anthropic.com>",
    ].join("\n"), "topic");
    const merge = git(cwd, "rev-parse", "--short", "HEAD");

    const result = checkMarkerEvent(cwd, "push", true);
    assert.equal(result.status, 1, result.stderr);
    assert.ok(result.stderr.includes(merge), result.stderr);
  });
});

void test("keeps the DCO bot exemptions and the trailer checks independent", () => {
  const parsed = workflow();
  assert.ok(parsed.jobs.commits);
  assert.ok(parsed.jobs["ci-result"]?.needs?.includes("commits"));

  const steps = parsed.jobs.commits.steps ?? [];
  assert.ok(steps.some(({ env }) => env?.BOT_EVENT?.includes("github.event.sender.type == 'Bot'")));

  const trailerSteps = steps.filter(({ id }) => id?.startsWith("trailers_"));
  assert.ok(trailerSteps.every(({ run }) => !run?.includes("--supports co-author-range")));
  assert.ok(trailerSteps.every(({ env }) => env?.BOT_EVENT === undefined));
  for (const event of ["pull_request", "push"] as const) {
    const step = markerStep(event);
    assert.match(step.run, /--co-author-range/);
    assert.doesNotMatch(step.if ?? "", /steps\.checker/);
  }

  const prepare = steps.find(({ name }) => name === "Prepare the pinned commit checker");
  assert.ok(prepare?.run?.includes('git cat-file blob "$CHECKER_BLOB"'));
  assert.ok(prepare?.run?.includes('"$RUNNER_TEMP/check-commit-message.mts"'));
  assert.ok(parsed.env?.CHECKER_BLOB !== undefined);
  assert.deepEqual(trailerSteps.map(({ id }) => id), ["trailers_pr", "trailers_push"]);
});

void test("commit policy reports each outcome and rejects incomplete or failed checks", () => {
  const steps = workflow().jobs.commits?.steps ?? [];
  const summary = steps.find(({ name }) => name === "Summarize and require all commit checks");
  assert.ok(summary?.run);
  const command = summary.run;
  for (const check of ["dco", "trailers", "subjects"]) {
    for (const event of ["pr", "push"]) {
      const id = `${check}_${event}`;
      const step = steps.find((candidate) => candidate.id === id);
      assert.ok(step?.if?.includes("!cancelled()"));
      assert.ok(summary.env?.[check.toUpperCase()]?.includes(`steps.${id}.outcome`));
    }
  }
  withRepository((cwd) => {
    const path = join(cwd, "summary.md");
    function report(overrides: Record<string, string>): SpawnSyncReturns<string> {
      writeFileSync(path, "");
      return spawnSync(gitBash(cwd), ["-e", "-c", command], {
        cwd,
        encoding: "utf8",
        env: {
          ...process.env,
          GITHUB_STEP_SUMMARY: path,
          EXEMPT: "true",
          DCO: "success",
          TRAILERS: "success",
          SUBJECTS: "success",
          ...overrides,
        },
      });
    }
    assert.equal(report({}).status, 0);
    assert.match(readFileSync(path, "utf8"), /exempt \(bot\)/u);
    for (const check of ["DCO", "TRAILERS", "SUBJECTS"]) {
      for (const result of ["failure", "skipped", ""]) {
        const failed = report({ [check]: result });
        assert.equal(failed.status, 1);
        assert.ok(failed.stdout.includes(`::error title=Commit policy::${check}`));
        assert.match(readFileSync(path, "utf8"), /Commit subjects/u);
      }
    }
  });
});

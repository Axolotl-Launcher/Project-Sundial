// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import { execFileSync } from "node:child_process";
import { appendFileSync, readFileSync } from "node:fs";
import { REVISION } from "./ratchet-compare.ts";
import { planRefresh, prepareUpdate, RatchetStop } from "./ratchet-merge.ts";
import type { Plan } from "./ratchet-merge.ts";

interface Request {
  number: number;
  author: string;
  update: boolean;
  repo: string;
}

interface Pull {
  state: string;
  base: { sha: string; ref: string };
  head: { sha: string; ref: string; repo: { full_name: string } | null };
}

interface CommentEvent {
  action: string;
  issue: { number: number; pull_request?: object };
  comment: { body: string; user: { type: string; login: string } };
  repository: { full_name: string };
}

const WRITE_PERMISSIONS = new Set(["admin", "maintain", "write"]);

export function command(event: CommentEvent): Request | undefined {
  const { issue, comment, repository } = event;
  if (event.action !== "created" || !issue.pull_request || comment.user.type !== "User") return undefined;
  if (comment.body !== "/ratchet" && comment.body !== "/ratchet check") return undefined;
  return {
    number: issue.number,
    author: comment.user.login,
    update: comment.body === "/ratchet",
    repo: repository.full_name,
  };
}

export function validateTarget(request: Request, pull: Pull, base: string, head?: string): void {
  if (pull.state !== "open" || pull.base.ref !== "main" || (request.update && pull.head.ref === "main")) {
    throw new RatchetStop("Use an open pull request into main from a feature branch.");
  }
  if (request.update && pull.head.repo?.full_name !== request.repo) {
    throw new RatchetStop("Forks are read-only. Use `/ratchet check` to preview the metrics.");
  }
  if (!REVISION.test(pull.head.sha) || pull.base.sha !== base || (head && pull.head.sha !== head)) {
    throw new RatchetStop("The PR or main changed. Run the command again on the latest revision.");
  }
}

function api(path: string, input?: string): string {
  const args = input ? ["-F", "body=@-"] : [];
  return execFileSync("gh", ["api", path, ...args], { encoding: "utf8", input }).trim();
}

export function requireWrite(permission: string): void {
  if (!WRITE_PERMISSIONS.has(permission)) throw new RatchetStop("Write access is required.");
}

function current(request: Request, expected?: string): Pull {
  const repo = `repos/${request.repo}`;
  const access = JSON.parse(api(`${repo}/collaborators/${request.author}/permission`)) as { permission: string };
  requireWrite(access.permission);
  const pull = JSON.parse(api(`${repo}/pulls/${String(request.number)}`)) as Pull;
  validateTarget(request, pull, process.env.GITHUB_SHA ?? "", expected);
  return pull;
}

function reply(request: Request, message: string): void {
  const run = `https://github.com/${request.repo}/actions/runs/${process.env.GITHUB_RUN_ID ?? ""}`;
  api(`repos/${request.repo}/issues/${String(request.number)}/comments`,
    `### CI ratchet\n\n${message}\n\n[Workflow run](${run})`);
}

export function report(plan: Plan): string {
  const changed = plan.rows.filter((row) => row.status === "regression" || row.status === "improvement");
  const lines = [`Compared \`${plan.head}\` merged into \`${plan.base}\` with the main limits.`];
  if (!changed.length) return lines.concat("", "All measured metrics match.").join("\n");
  lines.push("", "| Metric | Limit | Merged | Result |", "| --- | ---: | ---: | --- |");
  for (const row of changed) {
    lines.push(`| \`${row.metric}\` | ${String(row.baseline)} | ${String(row.actual)} | ${row.status} |`);
  }
  return lines.join("\n");
}

function fetchHead(request: Request, sha: string): void {
  execFileSync("git", [
    "-c", "credential.helper=!gh auth git-credential", "fetch", "--no-tags", "origin",
    `refs/pull/${String(request.number)}/head`,
  ]);
  const fetched = execFileSync("git", ["rev-parse", "FETCH_HEAD"], { encoding: "utf8" }).trim();
  if (fetched !== sha) throw new RatchetStop("PR changed during fetch. Run the command again.");
}

export function pushUpdate(root: string, branch: string, head: string, next: string): void {
  if (branch === "main" || !REVISION.test(head) || !REVISION.test(next)) throw new RatchetStop("Invalid update target.");
  const ref = `refs/heads/${branch}`;
  const opts = { cwd: root, env: { ...process.env, GH_TOKEN: process.env.RATCHET_TOKEN } };
  execFileSync("git", ["check-ref-format", ref], opts);
  execFileSync("git", ["merge-base", "--is-ancestor", head, next], opts);
  try {
    execFileSync("git", [
      "-c", "credential.helper=!gh auth git-credential", "push", "--porcelain",
      `--force-with-lease=${ref}:${head}`, "origin", `${next}:${ref}`,
    ], opts);
  } catch {
    throw new RatchetStop("Push failed. Check the PR revision and branch permissions before retrying.");
  }
}

function run(request: Request): void {
  const expected = process.env.RATCHET_HEAD;
  if (expected !== undefined && !REVISION.test(expected)) throw new RatchetStop("Missing the preview revision.");
  const pull = current(request, expected);
  if (expected && process.env.RATCHET_BRANCH !== pull.head.ref) throw new RatchetStop("The feature branch changed.");
  fetchHead(request, pull.head.sha);
  const root = process.cwd();
  const plan = planRefresh(root, pull.head.sha, pull.base.sha);
  const table = report(plan);
  if (plan.rows.some((row) => row.status === "regression")) {
    throw new RatchetStop(`Resolve the regressions first.\n\n${table}`);
  }
  if (!request.update || (!plan.refresh && !plan.merge)) {
    reply(request, `${request.update ? "Already current." : "Preview only."}\n\n${table}`);
    return;
  }
  if (!expected) {
    execFileSync("git", ["check-ref-format", `refs/heads/${pull.head.ref}`]);
    appendFileSync(process.env.GITHUB_OUTPUT ?? "", `head=${plan.head}\nbranch=${pull.head.ref}\n`);
    return;
  }
  if (!process.env.RATCHET_TOKEN || process.env.APP_SLUG !== "axl-bot") {
    throw new RatchetStop("Configure the axl-bot private key in the ratchet environment.");
  }
  const next = prepareUpdate(root, plan);
  const latest = current(request, plan.head);
  if (pull.head.ref !== latest.head.ref) throw new RatchetStop("The feature branch changed.");
  pushUpdate(root, latest.head.ref, plan.head, next);
  reply(request, `Updated the PR in ${next}.\n\n${table}`);
}

if (import.meta.main) {
  const event = JSON.parse(readFileSync(process.env.GITHUB_EVENT_PATH ?? "", "utf8")) as CommentEvent;
  const request = command(event);
  if (request) {
    try {
      run(request);
    } catch (error) {
      process.exitCode = 1;
      const message = error instanceof RatchetStop ? error.message : "The operation failed. Check the workflow run.";
      reply(request, message);
      process.stderr.write(message + "\n");
    }
  }
}

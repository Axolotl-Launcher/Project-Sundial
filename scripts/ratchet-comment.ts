// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import { execFileSync } from "node:child_process";
import { appendFileSync, readFileSync } from "node:fs";
import { planRefresh, prepareUpdate, RatchetStop, REVISION } from "./ratchet-merge.ts";
import type { Plan } from "./ratchet-merge.ts";

interface Request {
  number: number;
  author: string;
  update: boolean;
  repo: string;
}

interface Pull {
  state: string;
  base: { ref: string };
  head: { sha: string; ref: string; repo: { full_name: string } | null };
}

interface CommentEvent {
  action: string;
  issue: { number: number; pull_request?: object };
  comment: { body: string; user: { type: string; login: string } };
  repository: { full_name: string };
}

const WRITE_PERMISSIONS = new Set(["admin", "maintain", "write"]);
const GIT_AUTH = ["-c", "credential.helper=!gh auth git-credential"];

class AccessDenied extends RatchetStop {}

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

export function validateTarget(request: Request, pull: Pull, head?: string): void {
  if (pull.state !== "open" || pull.base.ref !== "main" || (request.update && pull.head.ref === "main")) {
    throw new RatchetStop("Use an open pull request into main from a feature branch.");
  }
  if (request.update && pull.head.repo?.full_name !== request.repo) {
    throw new RatchetStop("Forks are read-only. Use `/ratchet check` to preview the metrics.");
  }
  if (!REVISION.test(pull.head.sha)) throw new RatchetStop("GitHub returned an invalid PR revision.");
  if (head !== undefined && pull.head.sha !== head) {
    throw new RatchetStop("The PR branch changed. Run the command again on the latest revision.");
  }
}

function api(path: string, input?: string): string {
  const args = input ? ["-F", "body=@-"] : [];
  return execFileSync("gh", ["api", path, ...args], { encoding: "utf8", input, stdio: "pipe" }).trim();
}

export function requireWrite(permission: string): void {
  if (!WRITE_PERMISSIONS.has(permission)) throw new AccessDenied("Write access is required.");
}

function current(request: Request, expected?: string): Pull {
  const repo = `repos/${request.repo}`;
  const access = JSON.parse(api(`${repo}/collaborators/${request.author}/permission`)) as { permission: string };
  requireWrite(access.permission);
  const pull = JSON.parse(api(`${repo}/pulls/${String(request.number)}`)) as Pull;
  validateTarget(request, pull, expected);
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
    ...GIT_AUTH, "fetch", "--no-tags", "origin",
    `refs/pull/${String(request.number)}/head`,
  ], { stdio: "pipe" });
  const fetched = execFileSync("git", ["rev-parse", "FETCH_HEAD"], { encoding: "utf8" }).trim();
  if (fetched !== sha) throw new RatchetStop("PR changed during fetch. Run the command again.");
}

function diagnostic(stage: string, error: unknown): void {
  const kind = error instanceof Error ? error.name : typeof error;
  const frames = error instanceof Error ? error.stack?.match(/ratchet[\w-]*\.ts:\d+:\d+/g) : undefined;
  const status = error instanceof Error && "status" in error && typeof error.status === "number"
    ? `exit ${String(error.status)}` : "";
  const code = error instanceof Error && "code" in error && typeof error.code === "string" && /^[A-Z_]+$/.test(error.code)
    ? error.code : "";
  const detail = [stage, kind, status, code, ...frames ?? []].filter(Boolean).join(" ");
  process.stderr.write(`ratchet: ${detail}\n`);
}

function pushFailure(error: unknown): RatchetStop {
  const failure = error as { stdout?: Buffer; stderr?: Buffer };
  const output = [failure.stdout, failure.stderr].join("\n");
  if (/stale info|non-fast-forward|fetch first|cannot lock ref/i.test(output)) {
    diagnostic("push rejected by lease", error);
    return new RatchetStop("The PR branch changed. Run the command again on the latest revision.");
  }
  if (/permission|denied|403|protected branch|repository rule|authentication failed/i.test(output)) {
    diagnostic("push rejected by permissions or branch rules", error);
    return new RatchetStop("Git rejected the push. Check axl-bot write access and the PR branch rules.");
  }
  diagnostic("push failed", error);
  return new RatchetStop("Git could not push the update. Check the workflow run and the PR branch.");
}

function verifyMain(root: string, base: string, env = process.env): void {
  if (!REVISION.test(base)) throw new RatchetStop("Missing the workflow's main revision.");
  const main = execFileSync("git", [...GIT_AUTH, "ls-remote", "--refs", "origin", "refs/heads/main"], {
    cwd: root, env, stdio: "pipe", encoding: "utf8",
  });
  if (main.trim() !== `${base}\trefs/heads/main`) {
    throw new RatchetStop("The main branch changed. Run the command again against the latest main.");
  }
}

export function pushUpdate(root: string, branch: string, head: string, next: string, base: string): void {
  if (branch === "main" || !REVISION.test(head) || !REVISION.test(next)) throw new RatchetStop("Invalid update target.");
  const ref = `refs/heads/${branch}`;
  const opts = { cwd: root, stdio: "pipe" as const, env: { ...process.env, GH_TOKEN: process.env.RATCHET_TOKEN } };
  execFileSync("git", ["check-ref-format", ref], opts);
  execFileSync("git", ["merge-base", "--is-ancestor", head, next], opts);
  verifyMain(root, base, opts.env);
  try {
    execFileSync("git", [
      ...GIT_AUTH, "push", "--porcelain",
      `--force-with-lease=${ref}:${head}`, "origin", `${next}:${ref}`,
    ], opts);
  } catch (error) {
    throw pushFailure(error);
  }
}

function run(request: Request): string | undefined {
  const expected = process.env.RATCHET_HEAD;
  if (expected !== undefined && !REVISION.test(expected)) throw new RatchetStop("Missing the preview revision.");
  const pull = current(request, expected);
  if (expected && process.env.RATCHET_BRANCH !== pull.head.ref) throw new RatchetStop("The feature branch changed.");
  const root = process.cwd();
  const base = process.env.GITHUB_SHA ?? "";
  verifyMain(root, base);
  fetchHead(request, pull.head.sha);
  const plan = planRefresh(root, pull.head.sha, base);
  const table = report(plan);
  if (plan.rows.some((row) => row.status === "regression")) {
    throw new RatchetStop(`Resolve the regressions first.\n\n${table}`);
  }
  if (!request.update || (!plan.refresh && !plan.merge)) {
    return `${request.update ? "Already current." : "Preview only."}\n\n${table}`;
  }
  if (!expected) {
    execFileSync("git", ["check-ref-format", `refs/heads/${pull.head.ref}`]);
    appendFileSync(process.env.GITHUB_OUTPUT ?? "", `head=${plan.head}\nbranch=${pull.head.ref}\n`);
    return undefined;
  }
  if (!process.env.RATCHET_TOKEN || process.env.APP_SLUG !== "axl-bot") {
    throw new RatchetStop("Configure the axl-bot private key in the ratchet environment.");
  }
  const next = prepareUpdate(root, plan);
  const latest = current(request, plan.head);
  if (pull.head.ref !== latest.head.ref) throw new RatchetStop("The feature branch changed.");
  pushUpdate(root, latest.head.ref, plan.head, next, plan.base);
  return `Updated the PR in ${next}.\n\n${table}`;
}

function main(): void {
  let request: Request | undefined;
  let message: string | undefined;
  try {
    const event = JSON.parse(readFileSync(process.env.GITHUB_EVENT_PATH ?? "", "utf8")) as CommentEvent;
    request = command(event);
    if (!request) return;
    message = run(request);
  } catch (error) {
    process.exitCode = 1;
    if (error instanceof RatchetStop) {
      message = error.message;
      process.stderr.write(message + "\n");
      if (error instanceof AccessDenied) return;
    } else {
      diagnostic("command failed", error);
      message = "The operation failed. Check the workflow run.";
    }
  }
  if (!request || !message) return;
  try {
    reply(request, message);
  } catch (error) {
    process.exitCode = 1;
    diagnostic("reply failed", error);
  }
}

if (import.meta.main) main();

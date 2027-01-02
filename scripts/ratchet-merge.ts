// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { isBaselineCurrent, rewriteBaseline } from "./ratchet-baseline.ts";
import { BASELINE_PATH, evaluate, readBaseline, reference } from "./ratchet-compare.ts";
import type { MetricResult } from "./ratchet-compare.ts";
import { COUNTER_VERSION, METRIC_DEFINITIONS } from "./ratchet-metrics.ts";
import { RepositorySnapshot } from "./ratchet-snapshot.ts";

const SHA = /^[a-f0-9]{40}$/;
const ACTOR = "axl-bot[bot]";
const EMAIL = "320374640+axl-bot[bot]@users.noreply.github.com";

export class RatchetStop extends Error {}

export interface Plan {
  base: string;
  head: string;
  tree: string;
  merge: boolean;
  rows: MetricResult[];
  refresh: boolean;
}

function git(root: string, args: string[], input?: string, env = process.env): string {
  return execFileSync("git", args, { cwd: root, input, env, encoding: "utf8" }).trim();
}

function mergeTree(root: string, head: string, base: string): string {
  const result = spawnSync("git", [
    "merge-tree", "--write-tree", "--name-only", "--no-messages", "-z", head, base,
  ], { cwd: root, encoding: "utf8" });
  if (result.error) throw result.error;
  const [tree, ...paths] = result.stdout.split("\0").filter(Boolean);
  if (!tree || !SHA.test(tree) || (result.status !== 0 && result.status !== 1)) {
    throw new RatchetStop("Git could not calculate the merge. Check the branch history.");
  }
  if (result.status === 1 && (paths.length !== 1 || paths[0] !== BASELINE_PATH)) {
    throw new RatchetStop("Resolve the conflicts outside the ratchet baseline first.");
  }
  return tree;
}

function withBaseline(root: string, tree: string, text: string): string {
  const directory = mkdtempSync(join(tmpdir(), "ratchet-index-"));
  const env = { ...process.env, GIT_INDEX_FILE: join(directory, "index") };
  try {
    const blob = git(root, ["hash-object", "-w", "--stdin"], text);
    git(root, ["read-tree", tree], undefined, env);
    git(root, ["update-index", "--add", "--cacheinfo", "100644", blob, BASELINE_PATH], undefined, env);
    return git(root, ["write-tree"], undefined, env);
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
}

function ensureGeneratedChanges(before: RepositorySnapshot, after: RepositorySnapshot): void {
  const original = before.readText(BASELINE_PATH);
  const text = after.readText(BASELINE_PATH);
  if (original === text) return;
  const current = readBaseline(after);
  const values = new Map<string, number>();
  for (const { name } of METRIC_DEFINITIONS) {
    const value = current.numbers.get(name);
    if (value !== undefined) values.set(name, value);
  }
  const generated = rewriteBaseline(original, values, current.measuredAt, current.counterVersion);
  if (generated.text !== text) {
    throw new RatchetStop("Review manual baseline edits or coverage policy changes before refreshing.");
  }
}

export function planRefresh(root: string, head: string, base: string): Plan {
  if (!SHA.test(head) || !SHA.test(base)) throw new RatchetStop("Invalid PR revision.");
  const tree = mergeTree(root, head, base);
  const ancestor = git(root, ["merge-base", head, base]);
  const main = new RepositorySnapshot(root, base).preload();
  const source = new RepositorySnapshot(root, head);
  ensureGeneratedChanges(new RepositorySnapshot(root, ancestor), source);
  const merge = ancestor !== base;
  const initial = merge ? withBaseline(root, tree, main.readText(BASELINE_PATH)) : tree;
  const candidate = new RepositorySnapshot(root, initial).preload();
  const rows = evaluate(candidate, reference(main));
  const refresh = !isBaselineCurrent(readBaseline(candidate), measurements(rows));
  return { base, head, tree: initial, merge, rows, refresh };
}

function measurements(rows: MetricResult[]): Map<string, number> {
  const values = new Map<string, number>();
  for (const { metric, actual } of rows) {
    if (actual !== null) values.set(metric, actual);
  }
  return values;
}

function commit(root: string, tree: string, parents: string[], subject: string, reason: string): string {
  const message = `${subject}\n\n${reason}\n\nSigned-off-by: ${ACTOR} <${EMAIL}>\n`;
  return git(root, ["commit-tree", tree, ...parents.flatMap((parent) => ["-p", parent])], message, {
    ...process.env,
    GIT_AUTHOR_NAME: ACTOR, GIT_AUTHOR_EMAIL: EMAIL,
    GIT_COMMITTER_NAME: ACTOR, GIT_COMMITTER_EMAIL: EMAIL,
  });
}

export function prepareUpdate(root: string, plan: Plan): string {
  if (plan.rows.some(({ status }) => status === "regression")) {
    throw new RatchetStop("Fix the regressions before refreshing the baseline.");
  }
  const parent = plan.merge
    ? commit(root, plan.tree, [plan.head, plan.base], "chore: sync main before measuring quality",
      "Use the main baseline to resolve concurrent measurements before recalculating the PR totals.")
    : plan.head;
  if (!plan.refresh) return parent;
  const text = new RepositorySnapshot(root, plan.base).readText(BASELINE_PATH);
  const next = rewriteBaseline(text, measurements(plan.rows), parent, COUNTER_VERSION);
  const tree = withBaseline(root, plan.tree, next.text);
  const snapshot = new RepositorySnapshot(root, tree).preload();
  const checked = evaluate(snapshot, readBaseline(snapshot));
  if (checked.some(({ status }) => status === "regression" || status === "improvement")) {
    throw new RatchetStop("Rechecking the generated baseline failed. No changes were pushed.");
  }
  return commit(root, tree, [parent], "test: refresh the pull request quality baseline",
    "Record the measured improvements separately so the new limits can be reviewed independently.");
}

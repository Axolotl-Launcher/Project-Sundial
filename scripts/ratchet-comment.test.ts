// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, truncateSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { parse } from "yaml";
import { command, pushUpdate, report, requireWrite, validateTarget } from "./ratchet-comment.ts";
import { BASELINE_PATH } from "./ratchet.ts";
import {
  git, removeRepository, runRatchet, updatedRepository, writeFixture,
} from "./ratchet-fixtures.ts";
import { planRefresh, prepareUpdate } from "./ratchet-merge.ts";

const SHA_LENGTH = 40;
const LARGE_ASSET_BYTES = 67_108_865;
const MAIN = "a".repeat(SHA_LENGTH);
const HEAD = "b".repeat(SHA_LENGTH);
const REPO = "org/launcher";
const SOURCE = "apps/example/src/lib.rs";
const TEST = "#[test]\nfn works() {}\n";
const EVENT = {
  action: "created", issue: { number: 1, pull_request: {} },
  comment: { body: "/ratchet", user: { type: "User", login: "writer" } },
  repository: { full_name: REPO },
};
const PULL = {
  state: "open", base: { ref: "main", sha: MAIN },
  head: { ref: "feature", sha: HEAD, repo: { full_name: REPO } },
};
const REQUEST = { repo: REPO, update: true, number: 1, author: "writer" };
const ENTRY = fileURLToPath(new URL("./ratchet-comment.ts", import.meta.url));

const GITHUB = `
  import child from 'node:child_process';
  import { syncBuiltinESMExports } from 'node:module';
  const execute = child.execFileSync;
  const pull = JSON.parse(process.env.FIXTURE_PULL);
  let reads = 0;
  child.execFileSync = (file, args, options) => {
    if (file === 'git') {
      if (args.includes('push') && options.env.GH_TOKEN !== 'app-token') throw new Error('Wrong push token');
      if (args.includes('push') && process.env.FIXTURE_DENIED) {
        throw Object.assign(new Error('sensitive input'), { status: 128, stderr: 'permission denied: app-token' });
      }
      return execute(file, args, options);
    }
    if (file !== 'gh' || args[0] !== 'api') throw new Error('Unexpected command');
    if (args[1] === 'repos/org/launcher/collaborators/writer/permission') {
      return JSON.stringify({permission: process.env.FIXTURE_PERMISSION || 'write'});
    }
    if (args[1] === 'repos/org/launcher/pulls/1') {
      if (process.env.FIXTURE_BAD_JSON) return 'sensitive input';
      if (++reads > 1 && process.env.FIXTURE_MOVED) pull.head.sha = process.env.FIXTURE_MOVED;
      return JSON.stringify(pull);
    }
    if (args[1] === 'repos/org/launcher/issues/1/comments' && args.includes('body=@-')) {
      if (process.env.FIXTURE_REPLY_FAILURE) throw new Error('sensitive input');
      process.stdout.write(options.input);
      return '{}';
    }
    throw new Error('Unexpected API request');
  };
  syncBuiltinESMExports();
`;

void test("only exact user slash commands on new PR comments are actionable", () => {
  const withText = (body: string): typeof EVENT => ({ ...EVENT, comment: { ...EVENT.comment, body } });
  assert.deepEqual(command(EVENT), REQUEST);
  assert.equal(command(withText("/ratchet check"))?.update, false);
  for (const text of ["@axl-bot ratchet", "/ratchet --allow-debt", "/ratchet\nother", "/RATCHET"]) {
    assert.equal(command(withText(text)), undefined);
  }
  assert.equal(command({ ...EVENT, action: "edited" }), undefined);
  assert.equal(command({ ...EVENT, issue: { number: 1 } }), undefined);
  assert.equal(command({ ...EVENT, comment: { ...EVENT.comment, user: { type: "Bot", login: "bot" } } }), undefined);
});

void test("permission, fork, target branch and the expected PR head are checked before writing", () => {
  for (const permission of ["write", "maintain", "admin"]) requireWrite(permission);
  for (const permission of ["read", "triage", "none", ""]) assert.throws(() => { requireWrite(permission); });
  validateTarget(REQUEST, PULL, HEAD);
  const fork = { ...PULL, head: { ...PULL.head, repo: { full_name: "fork/repo" } } };
  validateTarget({ ...REQUEST, update: false }, fork);
  validateTarget({ ...REQUEST, update: false }, { ...fork, head: { ...fork.head, ref: "main" } });
  for (const invalid of [
    fork, { ...PULL, state: "closed" }, { ...PULL, head: { ...PULL.head, ref: "main" } },
    { ...PULL, base: { ...PULL.base, ref: "other" } },
    { ...PULL, head: { ...PULL.head, sha: "invalid" } },
  ]) assert.throws(() => { validateTarget(REQUEST, invalid); });
  assert.throws(() => { validateTarget(REQUEST, PULL, MAIN); }, /PR branch changed/);
});

function fixture(run: (root: string) => void): void {
  const root = updatedRepository();
  try {
    git(root, "commit", "--allow-empty", "-qm", "test: record initial measurements", "--", BASELINE_PATH);
    git(root, "branch", "feature");
    run(root);
  } finally {
    removeRepository(root);
  }
}

function change(root: string, path: string, text: string): string {
  writeFixture(root, path, text);
  git(root, "add", "--", path);
  git(root, "commit", "-qm", "test: change fixture");
  return git(root, "rev-parse", "HEAD");
}

function measure(root: string): string {
  const update = runRatchet(root, ["update"]);
  assert.equal(update.status, 0, update.stderr);
  git(root, "commit", "-qm", "test: measure", "--", BASELINE_PATH);
  return git(root, "rev-parse", "HEAD");
}

void test("concurrent test gains resolve a baseline conflict in a separate signed-off commit", () => {
  fixture((root) => {
    change(root, "tests/tests/main.rs", TEST);
    const base = measure(root);
    git(root, "switch", "-q", "feature");
    change(root, "tests/tests/feature.rs", TEST + TEST);
    const head = measure(root);
    const plan = planRefresh(root, head, base);
    assert.match(report(plan), /rust_test_count. \| 1 \| 3 \| improvement/);
    assert.equal(plan.merge, true);
    assert.equal(plan.refresh, true);
    const next = prepareUpdate(root, plan);
    assert.equal(git(root, "show", "-s", "--format=%P", next + "^"), head + " " + base);
    assert.equal(git(root, "diff", "--name-only", next + "^", next), BASELINE_PATH);
    assert.match(git(root, "show", "-s", "--format=%B", next), /Signed-off-by: axl-bot/);
    assert.match(git(root, "show", next + ":" + BASELINE_PATH), /rust_test_count = 3/);
    assert.equal(git(root, "rev-parse", "HEAD"), head);
    assert.equal(git(root, "status", "--porcelain"), "");
    assert.equal(prepareUpdate(root, planRefresh(root, next, base)), next);
  });
});

void test("code conflicts are left for the author and the worktree stays clean", () => {
  fixture((root) => {
    const base = change(root, SOURCE, "fn main() {}\n");
    git(root, "switch", "-q", "feature");
    const head = change(root, SOURCE, "fn other() {}\n");
    assert.throws(() => planRefresh(root, head, base), /outside the ratchet/);
    assert.equal(git(root, "status", "--porcelain"), "");
  });
});

void test("slash commands use the committed main limits without remeasuring main", () => {
  fixture((root) => {
    const path = "tests/tests/unrecorded.rs";
    const base = change(root, path, TEST);
    const head = change(root, path, "");
    const plan = planRefresh(root, head, base);
    const count = plan.rows.find((row) => row.metric === "rust_test_count");
    assert.equal(count?.baseline, 0);
    assert.equal(count.status, "pass");
    assert.equal(prepareUpdate(root, plan), head);
  });
});

void test("a binary asset larger than a Git batch does not hide a source regression", () => {
  fixture((root) => {
    const base = git(root, "rev-parse", "HEAD");
    const asset = "assets/large.bin";
    writeFixture(root, asset, "\0");
    truncateSync(join(root, asset), LARGE_ASSET_BYTES);
    git(root, "add", "--", asset);
    const head = change(root, SOURCE, "fn f() { value.unwrap(); }\n");
    const plan = planRefresh(root, head, base);
    assert.match(report(plan), /prod_unwrap.*regression/);
    assert.throws(() => prepareUpdate(root, plan), /regressions/);
  });
});

void test("a PR's modified checker and relaxed baseline cannot hide a regression", () => {
  fixture((root) => {
    const base = git(root, "rev-parse", "HEAD");
    change(root, "scripts/ratchet.ts", "process.exit(0);");
    change(root, SOURCE, "fn f() { value.unwrap(); }\n");
    const head = change(root, BASELINE_PATH, git(root, "show", base + ":" + BASELINE_PATH)
      .replace("prod_unwrap = 0", "prod_unwrap = 1") + "\n");
    const plan = planRefresh(root, head, base);
    assert.match(report(plan), /prod_unwrap.*regression/);
    assert.throws(() => prepareUpdate(root, plan), /regressions/);
  });
});

void test("refresh leaves coverage policy and manual baseline edits for review", () => {
  fixture((root) => {
    const base = git(root, "rev-parse", "HEAD");
    const text = git(root, "show", base + ":" + BASELINE_PATH) + "\n";
    for (const edited of [
      text.replace("coverage_measured = false", "coverage_measured = true"),
      text.replace("coverage_core = 0", "coverage_core = 80"),
      text + "# keep this policy note\n",
    ]) {
      const head = change(root, BASELINE_PATH, edited);
      assert.throws(() => planRefresh(root, head, base), /manual baseline edits/);
      assert.equal(git(root, "rev-parse", "HEAD"), head);
    }
  });
});

void test("the write lease rejects a concurrent push and never touches main", () => {
  fixture((root) => {
    const base = git(root, "rev-parse", "HEAD");
    git(root, "init", "--bare", "-q", "remote.git");
    git(root, "remote", "add", "origin", join(root, "remote.git"));
    git(root, "push", "-q", "origin", "main", "feature");
    const first = change(root, "tests/tests/first.rs", TEST);
    const later = change(root, "tests/tests/later.rs", TEST);
    assert.throws(() => { pushUpdate(root, "main", base, first, base); }, /Invalid update target/);
    assert.throws(() => { pushUpdate(root, "feature", base, first, later); }, /main branch changed/);
    assert.equal(git(root, "--git-dir=remote.git", "rev-parse", "feature"), base);
    pushUpdate(root, "feature", base, later, base);
    assert.throws(() => { pushUpdate(root, "feature", base, first, base); }, /branch changed/);
    assert.equal(git(root, "--git-dir=remote.git", "rev-parse", "feature"), later);
    assert.equal(git(root, "--git-dir=remote.git", "rev-parse", "main"), base);
  });
});

void test("command diagnostics survive a second failure without publishing sensitive input", () => {
  fixture((root) => {
    writeFixture(root, "event", JSON.stringify(EVENT));
    for (const failReply of ["", "yes"]) {
      const result = spawnSync(process.execPath, ["--import", "data:text/javascript," + encodeURIComponent(GITHUB), ENTRY], {
        cwd: root, encoding: "utf8", env: {
          ...process.env, GITHUB_SHA: MAIN, GITHUB_EVENT_PATH: join(root, "event"),
          FIXTURE_PULL: JSON.stringify(PULL), FIXTURE_BAD_JSON: "yes", FIXTURE_REPLY_FAILURE: failReply,
        },
      });
      assert.equal(result.status, 1);
      assert.match(result.stderr, /command.*SyntaxError.*ratchet-comment\.ts/);
      assert.doesNotMatch(result.stderr + result.stdout, /sensitive input/);
      if (failReply) {
        assert.match(result.stderr, /command.*\n.*reply.*Error/);
        assert.equal(result.stdout, "");
      } else {
        assert.match(result.stdout, /Check the workflow run/);
        assert.doesNotMatch(result.stdout, /SyntaxError|ratchet-comment\.ts/);
      }
    }
  });
});

void test("both commands resolve baseline conflicts against live main even when PR metadata lags", () => {
  fixture((root) => {
    const stale = git(root, "rev-parse", "HEAD");
    change(root, "tests/tests/main.rs", TEST);
    const base = measure(root);
    git(root, "switch", "-q", "feature");
    change(root, "tests/tests/first.rs", TEST + TEST);
    const head = measure(root);
    git(root, "init", "--bare", "-q", "remote.git");
    git(root, "remote", "add", "origin", join(root, "remote.git"));
    git(root, "push", "-q", "origin", "main", "feature", "feature:refs/pull/1/head");
    git(root, "switch", "-q", "main");
    const output = join(root, "output");
    const pull = { ...PULL, base: { ...PULL.base, sha: stale }, head: { ...PULL.head, sha: head } };
    function invoke(body: string, expected: number, env: NodeJS.ProcessEnv = {}): string {
      writeFixture(root, "event", JSON.stringify({ ...EVENT, comment: { ...EVENT.comment, body } }));
      const result = spawnSync(process.execPath, ["--import", "data:text/javascript," + encodeURIComponent(GITHUB), ENTRY], {
        cwd: root, encoding: "utf8", env: {
          ...process.env, GITHUB_SHA: base, GITHUB_EVENT_PATH: join(root, "event"), GITHUB_OUTPUT: output,
          RATCHET_HEAD: undefined, RATCHET_TOKEN: undefined, FIXTURE_PULL: JSON.stringify(pull), ...env,
        },
      });
      assert.equal(result.status, expected, result.stderr);
      if (env.FIXTURE_DENIED) {
        assert.match(result.stderr, /push.*permission.*128/);
        assert.doesNotMatch(result.stdout + result.stderr, /sensitive input|app-token/);
      }
      return result.stdout;
    }
    assert.equal(invoke("/ratchet", 1, { FIXTURE_PERMISSION: "read" }), "");
    assert.equal(invoke("/ratchet check", 1, { FIXTURE_PERMISSION: "none" }), "");
    const report = invoke("/ratchet check", 0);
    assert.ok(report.includes(base));
    assert.match(report, /Preview only.*rust_test_count. \| 1 \| 3 \| improvement/s);
    assert.match(invoke("/ratchet", 1, { GITHUB_SHA: stale }), /main branch changed/);
    assert.equal(existsSync(output), false);
    assert.equal(invoke("/ratchet", 0), "");
    assert.equal(readFileSync(output, "utf8"), `head=${head}\nbranch=feature\n`);
    const preview = { RATCHET_HEAD: head, RATCHET_BRANCH: "feature" };
    assert.match(invoke("/ratchet", 1, preview), /private key/);
    const publish = { ...preview, RATCHET_TOKEN: "app-token", APP_SLUG: "axl-bot" };
    assert.equal(invoke("/ratchet", 1, { ...publish, FIXTURE_PERMISSION: "read" }), "");
    assert.match(invoke("/ratchet", 1, { ...publish, RATCHET_BRANCH: "renamed" }), /branch changed/);
    assert.match(invoke("/ratchet", 1, { ...publish, FIXTURE_MOVED: base }), /PR branch changed/);
    assert.match(invoke("/ratchet", 1, { ...publish, FIXTURE_DENIED: "yes" }), /write access/);
    assert.equal(git(root, "--git-dir=remote.git", "rev-parse", "feature"), head);
    const response = invoke("/ratchet", 0, publish);
    const next = git(root, "--git-dir=remote.git", "rev-parse", "feature");
    assert.notEqual(next, head);
    assert.ok(response.includes(next));
    assert.equal(git(root, "show", "-s", "--format=%P", next + "^"), head + " " + base);
    assert.equal(git(root, "diff", "--name-only", next + "^", next), BASELINE_PATH);
    assert.match(git(root, "show", next + ":" + BASELINE_PATH), /rust_test_count = 3/);
    assert.equal(git(root, "--git-dir=remote.git", "rev-parse", "main"), base);
  });
});

void test("only the refresh job uses the protected environment and the default branch code", () => {
  const workflow = parse(readFileSync(".github/workflows/ratchet.yml", "utf8")) as {
    on: object;
    jobs: Record<"measure" | "refresh", {
      environment?: string; steps: { uses?: string; with?: Record<string, string> }[];
    }>;
  };
  assert.deepEqual(workflow.on, { issue_comment: { types: ["created"] } });
  assert.equal(workflow.jobs.measure.environment, undefined);
  assert.equal(workflow.jobs.refresh.environment, "ratchet");
  for (const job of Object.values(workflow.jobs)) {
    const checkout = job.steps.find((step) => step.uses?.startsWith("actions/checkout@"));
    assert.equal(checkout?.with?.ref, "${{ github.sha }}");
    assert.equal(checkout.with["persist-credentials"], false);
  }
});

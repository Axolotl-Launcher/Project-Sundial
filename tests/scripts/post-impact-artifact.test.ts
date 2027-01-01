// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only
import assert from "node:assert/strict";
import { test } from "node:test";
import { ARTIFACT_NAME, invalidate, publish } from "../../scripts/post-impact-artifact.ts";
const SHA_LENGTH = 40;
const target = {
  repository: "owner/repo",
  pullRequest: 104,
  headSha: "a".repeat(SHA_LENGTH),
  baseSha: "b".repeat(SHA_LENGTH),
};
const currentRevision = `${target.headSha} ${target.baseSha}`;
const artifactEndpoint = `repos/owner/repo/pulls/104/artifacts/${ARTIFACT_NAME}`;
function methodOf(args: readonly string[]): string | undefined {
  const index = args.indexOf("--method");
  return index < 0 ? undefined : args[index + 1];
}
void test("publishes the report as an artifact associated with the analyzed head", () => {
  const writes: { args: readonly string[]; input?: string }[] = [];
  publish((args, input) => {
    if (input !== undefined) {
      writes.push({ args, input });
      return "{}";
    }
    return currentRevision;
  }, target, "## Impact analysis\n");
  assert.equal(writes.length, 1);
  const write = writes[0];
  assert.equal(methodOf(write?.args ?? []), "PUT");
  assert.ok(write?.args.includes(artifactEndpoint));
  assert.deepEqual(JSON.parse(write?.input ?? "{}") as Record<string, unknown>, {
    body: "## Impact analysis\n",
    commit_oid: target.headSha,
  });
});
void test("deletes the artifact if the pull request moves during the write", () => {
  const calls: string[][] = [];
  const revisions = [currentRevision, "new-head base"];
  publish((args, input) => {
    calls.push([...args]);
    if (input !== undefined) {
      return "{}";
    }
    return revisions.shift() ?? "";
  }, target, "old report");
  const methods = calls.map(methodOf);
  assert.deepEqual(methods, [undefined, "PUT", undefined, "DELETE"]);
  assert.ok(calls[3]?.includes(artifactEndpoint));
});
void test("skips publication when the base or head was already changed", () => {
  for (const revision of ["new-head base", "head new-base", ""]) {
    publish((args, input) => {
      assert.equal(input, undefined);
      assert.equal(methodOf(args), undefined);
      return revision;
    }, target, "old report");
  }
});
void test("invalidates the stale artifact only while the pulled head still matches", () => {
  const calls: string[][] = [];
  assert.equal(invalidate((args) => {
    calls.push([...args]);
    return currentRevision;
  }, target), true);
  assert.equal(methodOf(calls[1] ?? []), "DELETE");
  assert.ok(calls[1]?.includes(artifactEndpoint));
  assert.equal(invalidate(() => "new-head base", target), false);
});
void test("invalidation tolerates an absent artifact and propagates other failures", () => {
  const missing = new Error("HTTP 404: Not Found");
  assert.equal(invalidate((args) => {
    if (methodOf(args) === "DELETE") throw missing;
    return currentRevision;
  }, target), false);
  assert.throws(() => invalidate((args) => {
    if (methodOf(args) === "DELETE") throw new Error("HTTP 500");
    return currentRevision;
  }, target), /HTTP 500/u);
});

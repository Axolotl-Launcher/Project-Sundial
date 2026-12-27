// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
export const ARTIFACT_NAME = "impact-report";
const REPORT_HEADING = "## Impact analysis";
const COMMIT_SHA = /^[a-f0-9]{40}$/;
type GitHub = (args: readonly string[], input?: string) => string;
interface PullRequestTarget {
  readonly repository: string;
  readonly pullRequest: number;
  readonly headSha: string;
  readonly baseSha: string;
}
function required(name: string): string {
  const value = process.env[name];
  if (!value) {
    throw new Error(`${name} is not set`);
  }
  return value;
}
function artifactEndpoint(target: PullRequestTarget): string {
  return `repos/${target.repository}/pulls/${String(target.pullRequest)}/artifacts/${ARTIFACT_NAME}`;
}
function current(gh: GitHub, target: PullRequestTarget): boolean {
  const sha = gh([
    "api", `repos/${target.repository}/pulls/${String(target.pullRequest)}`, "--jq",
    'select(.state == "open") | [.head.sha, .base.sha] | join(" ")',
  ]).trim();
  return sha === `${target.headSha} ${target.baseSha}`;
}
/// Writes the report as the caller's artifact on the pull request, associated
/// with the analyzed head commit. Rechecks the pull request after writing
/// because GitHub cannot condition the write on its head; jobs publishing to
/// the same pull request are serialized. A report that became stale is deleted
/// instead of remaining attached to the moved pull request.
export function publish(gh: GitHub, target: PullRequestTarget, body: string): void {
  if (!current(gh, target)) {
    console.log("Skipping impact publication because the pull request changed.");
    return;
  }
  const endpoint = artifactEndpoint(target);
  gh(["api", "--method", "PUT", endpoint, "--input", "-"], JSON.stringify({
    body,
    commit_oid: target.headSha,
  }));
  if (!current(gh, target)) {
    gh(["api", "--method", "DELETE", endpoint]);
  }
}
function main(): void {
  const repository = required("GITHUB_REPOSITORY");
  const pullRequest = Number(required("PR_NUMBER"));
  const headSha = required("EXPECTED_HEAD_SHA");
  const baseSha = required("EXPECTED_BASE_SHA");
  if (!Number.isSafeInteger(pullRequest) || pullRequest <= 0 || !COMMIT_SHA.test(headSha) || !COMMIT_SHA.test(baseSha)) {
    throw new Error("Expected a pull request number and its base and head commit SHAs");
  }
  required("GH_TOKEN");
  const markdown = readFileSync(required("IMPACT_REPORT"), "utf8");
  if (!markdown.startsWith(REPORT_HEADING)) {
    throw new Error("The impact report is missing its heading");
  }
  const gh: GitHub = (args, input) => execFileSync("gh", args, { encoding: "utf8", input, windowsHide: true });
  publish(gh, { repository, pullRequest, headSha, baseSha }, markdown.trimEnd());
}
if (import.meta.main) {
  main();
}

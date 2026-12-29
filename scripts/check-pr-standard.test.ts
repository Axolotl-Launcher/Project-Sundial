// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { parse } from "yaml";
import {
  checkPullRequestBody,
  loadHeadings,
  readChecklistHeadings,
  stripHtmlComments,
  type PrStandardReport,
} from "./check-pr-standard.ts";

const HEADINGS = ["Lifecycle", "Observability"];
const CHECKLIST_COUNT = 13;
const TWO = 2;
const FOUR = 4;
const SHA_LENGTH = 40;
const TIMEOUT_MINUTES = 5;
const ROOT = fileURLToPath(new URL("..", import.meta.url));
const TEMPLATE = new URL("../.github/PULL_REQUEST_TEMPLATE.md", import.meta.url);
const STANDARD = new URL("../.agents/docs/development-standard.md", import.meta.url);
const WORKFLOW = new URL("../.github/workflows/pr-standard.yml", import.meta.url);
const TESTING_OK = "## Testing\n\n```bash\npnpm test:scripts\n```\n";
const RELEASE_OK = "Release Notes:\n\n- N/A\n";

function gate(name: string, state = "x"): string {
  return `- [${state}] Confirmed every item in the ${name} checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR`;
}

function body(parts: {
  readonly gates?: string;
  readonly testing?: string;
  readonly release?: string;
  readonly extra?: string;
} = {}): string {
  return [
    "## Summary",
    "",
    "Adds gates.",
    "",
    parts.extra ?? "",
    parts.testing ?? TESTING_OK,
    "## Checklist",
    "",
    parts.gates ?? `${gate("Lifecycle")}\n${gate("Observability")}`,
    "",
    parts.release ?? RELEASE_OK,
  ].join("\n");
}

function check(text: string, headings: readonly string[] = HEADINGS): PrStandardReport {
  return checkPullRequestBody(text, headings);
}

void test("accepts a complete pull request body", () => {
  const report = check(body());
  assert.deepEqual(report.problems, []);
  assert.equal(report.gates, TWO);
  assert.equal(report.checked, TWO);
});

void test("rejects unticked, missing, and unknown gates", () => {
  const unticked = check(body({ gates: `${gate("Lifecycle", " ")}\n${gate("Observability")}` }));
  assert.match(unticked.problems.join("\n"), /Observability|Lifecycle/);
  assert.equal(unticked.checked, 1);
  const missing = check(body({ gates: gate("Lifecycle") }));
  assert.match(missing.problems.join("\n"), /missing gate for `Observability` checklist/);
  const unknown = check(body({ gates: `${gate("Lifecycle")}\n${gate("Observability")}\n${gate("Ghost")}` }));
  assert.match(unknown.problems.join("\n"), /unknown checklist `Ghost`/);
  const rewritten = check(body({ gates: "- [x] Confirmed every item in the Lifecycle checklist of .agents/docs/development-standard.md" }));
  assert.match(rewritten.problems.join("\n"), /template wording/);
});

void test("requires a reason after every N/A", () => {
  const bare = check(body({ extra: "N/A\n" }));
  assert.match(bare.problems.join("\n"), /`N\/A` needs a reason/);
  const placeholder = check(body({ extra: "N/A: <reason>\n" }));
  assert.match(placeholder.problems.join("\n"), /needs a reason/);
  const noColon = check(body({ extra: "Docs only N/A here\n" }));
  assert.match(noColon.problems.join("\n"), /needs a reason/);
  const reasoned = check(body({ extra: "Docs only N/A: no runtime change\n" }));
  assert.deepEqual(reasoned.problems, []);
  const inGate = check(body({
    gates: `${gate("Lifecycle")} N/A: docs only\n${gate("Observability")}`,
  }));
  assert.deepEqual(inGate.problems, []);
});

void test("ignores N/A inside comments and fenced commands", () => {
  const text = body({
    testing: "## Testing\n\n<!-- N/A in a comment -->\n\n```bash\necho N/A\n```\n",
  });
  assert.deepEqual(check(text).problems, []);
});

void test("requires a non-empty Testing section", () => {
  const empty = check(body({ testing: "## Testing\n\n<!-- nothing -->\n\n```bash\n# e.g. cargo nextest run --workspace\n```\n" }));
  assert.match(empty.problems.join("\n"), /## Testing` must record/);
  const missing = check(body({ testing: "" }));
  assert.match(missing.problems.join("\n"), /missing `## Testing`/);
});

void test("requires a valid final Release Notes section", () => {
  const missing = check(body({ release: "" }));
  assert.match(missing.problems.join("\n"), /missing final `Release Notes:`/);
  const noBlank = check(body({ release: "Release Notes:\n- Added gates\n" }));
  assert.match(noBlank.problems.join("\n"), /followed by a blank line/);
  const badBullet = check(body({ release: "Release Notes:\n\n- Updated gates\n" }));
  assert.match(badBullet.problems.join("\n"), /must start with Added, Fixed, Improved, or N\/A/);
  const trailing = check(body({ release: "Release Notes:\n\n- Added gates\n\n## Extra\n\nmore\n" }));
  assert.match(trailing.problems.join("\n"), /must start with Added/);
  assert.deepEqual(check(body({ release: "Release Notes:\n\n- Added gates\n" })).problems, []);
  assert.deepEqual(check(body({ release: "Release Notes:\n\n- [GPUI] Improved rendering\n" })).problems, []);
});

void test("strips HTML comments without moving lines", () => {
  const stripped = stripHtmlComments("a\n<!-- one\ntwo -->\nb");
  assert.equal(stripped.split("\n").length, FOUR);
  assert.equal(stripped.split("\n")[0], "a");
  assert.equal(stripped.split("\n")[3], "b");
});

void test("reads the repository headings and template gates", () => {
  const headings = loadHeadings(ROOT);
  assert.equal(headings.length, CHECKLIST_COUNT);
  assert.equal(readChecklistHeadings(readFileSync(STANDARD, "utf8")).length, CHECKLIST_COUNT);
  const template = readFileSync(TEMPLATE, "utf8");
  for (const name of headings) {
    assert.ok(template.includes(`Confirmed every item in the ${name} checklist`), name);
  }
  assert.match(template, /^## Dependency change$/m);
});

void test("accepts the filled repository template", () => {
  const template = readFileSync(TEMPLATE, "utf8");
  const ticked = template
    .replaceAll("- [ ] Confirmed every item in the", "- [x] Confirmed every item in the")
    .replace(
      "```bash\n# e.g. cargo nextest run --workspace\n```",
      "```bash\npnpm test:scripts\n```",
    );
  const report = checkPullRequestBody(ticked, loadHeadings(ROOT));
  assert.deepEqual(report.problems, []);
  assert.equal(report.checked, CHECKLIST_COUNT);
});

void test("pr-standard.yml runs the body check with pinned actions", () => {
  const raw = readFileSync(WORKFLOW, "utf8");
  const usesLines = raw.split("\n").filter((line) => line.trimStart().startsWith("uses:"));
  assert.ok(usesLines.length > 0);
  for (const line of usesLines) {
    assert.match(line, new RegExp(`@[0-9a-f]{${String(SHA_LENGTH)}} # v\\d`, "u"), line);
  }
  interface Step {
    readonly name?: string;
    readonly uses?: string;
    readonly run?: string;
    readonly env?: Readonly<Record<string, string>>;
  }
  const parsed = parse(raw) as {
    readonly on?: { readonly pull_request?: { readonly types?: readonly string[]; readonly branches?: readonly string[] } };
    readonly permissions?: Readonly<Record<string, string>>;
    readonly jobs: Readonly<Record<string, {
      readonly name?: string;
      readonly "runs-on"?: string;
      readonly "timeout-minutes"?: number;
      readonly permissions?: Readonly<Record<string, string>>;
      readonly steps?: readonly Step[];
    }>>;
  };
  assert.deepEqual(parsed.permissions, {});
  for (const type of ["opened", "edited", "reopened", "synchronize", "ready_for_review"]) {
    assert.ok(parsed.on?.pull_request?.types?.includes(type), type);
  }
  assert.deepEqual(parsed.on?.pull_request?.branches, ["main"]);
  const job = parsed.jobs.standard;
  assert.ok(job);
  assert.equal(job["runs-on"], "ubuntu-24.04");
  assert.equal(job["timeout-minutes"], TIMEOUT_MINUTES);
  assert.equal(job.permissions?.["pull-requests"], "read");
  const step = job.steps?.find((candidate) => candidate.run === "node scripts/check-pr-standard.ts");
  assert.ok(step);
  assert.equal(step.env?.PR_BODY, "${{ github.event.pull_request.body }}");
  assert.doesNotMatch(step.run ?? "", /github\.event/);
});

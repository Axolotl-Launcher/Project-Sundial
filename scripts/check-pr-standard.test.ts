// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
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
import { isAutomatedDependencyAuthor } from "./dependency-bot.ts";

const HEADINGS = ["Lifecycle", "Observability"];
const CHECKLIST_COUNT = 25;
const TWO = 2;
const FOUR = 4;
const SHA_LENGTH = 40;
const TIMEOUT_MINUTES = 5;
const ROOT = fileURLToPath(new URL("..", import.meta.url));
const TEMPLATE = new URL("../.github/PULL_REQUEST_TEMPLATE.md", import.meta.url);
const STANDARD = new URL("../.agents/docs/development-standard.md", import.meta.url);
const WORKFLOW = new URL("../.github/workflows/pr-meta.yml", import.meta.url);
const TESTING_OK = "## Testing\n\n`pnpm test:scripts` passed.\n";
const RELEASE_OK = "Release Notes:\n\n- N/A\n";
const DEPENDABOT_AUTHOR = "dependabot[bot]";
const DEPENDABOT_BODY =
  "Bumps the cargo group with 1 update: [tokio](https://github.com/tokio-rs/tokio).\n\n" +
  "Updates `tokio` from 1.55.0 to 1.55.1\n" +
  "- [Release notes](https://github.com/tokio-rs/tokio/releases)\n";

interface WorkflowStep {
  readonly name?: string;
  readonly uses?: string;
  readonly run?: string;
  readonly env?: Readonly<Record<string, string>>;
  readonly with?: Readonly<Record<string, string | number | boolean>>;
}

interface PrMetaWorkflow {
  readonly env?: Readonly<Record<string, string>>;
  readonly on?: {
    readonly pull_request?: {
      readonly types?: readonly string[];
      readonly branches?: readonly string[];
    };
  };
  readonly permissions?: Readonly<Record<string, string>>;
  readonly jobs: Readonly<Record<string, {
    readonly name?: string;
    readonly "runs-on"?: string;
    readonly "timeout-minutes"?: number;
    readonly permissions?: Readonly<Record<string, string>>;
    readonly steps?: readonly WorkflowStep[];
  }>>;
}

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

function check(
  text: string,
  headings: readonly string[] = HEADINGS,
  author?: string,
): PrStandardReport {
  return checkPullRequestBody(text, headings, author);
}

void test("accepts a complete pull request body", () => {
  const report = check(body());
  assert.deepEqual(report.problems, []);
  assert.equal(report.gates, TWO);
  assert.equal(report.checked, TWO);
});

void test("accepts Dependabot's generated update report without the human checklist", () => {
  const report = check(DEPENDABOT_BODY, [], DEPENDABOT_AUTHOR);
  assert.deepEqual(report.problems, []);
  assert.equal(report.gates, 0);
  assert.equal(report.checked, 0);
});

void test("rejects a Dependabot body without its update summary or upstream links", () => {
  assert.match(check("", [], DEPENDABOT_AUTHOR).problems.join("\n"), /pull request body is empty/);
  const noSummary = check("Updated dependencies.", [], DEPENDABOT_AUTHOR);
  assert.match(noSummary.problems.join("\n"), /update summary and upstream links/);
  const noLink = check("Bumps tokio from 1.55.0 to 1.55.1.", [], DEPENDABOT_AUTHOR);
  assert.match(noLink.problems.join("\n"), /update summary and upstream links/);
});

void test("keeps the human checklist requirement for non-bot authors", () => {
  const report = check(DEPENDABOT_BODY, HEADINGS, "octocat");
  assert.ok(report.problems.length > 0);
  assert.equal(report.gates, 0);
});

void test("recognises Dependabot author logins regardless of spacing and case", () => {
  assert.equal(isAutomatedDependencyAuthor("dependabot[bot]"), true);
  assert.equal(isAutomatedDependencyAuthor(" Dependabot[bot] "), true);
  assert.equal(isAutomatedDependencyAuthor("dependabot-preview[bot]"), true);
  assert.equal(isAutomatedDependencyAuthor("dependabot"), false);
  assert.equal(isAutomatedDependencyAuthor(undefined), false);
});

void test("ignores gates inside Markdown code fences", () => {
  const fenced = body({
    gates: `\`\`\`markdown\n${gate("Lifecycle")}\n${gate("Observability")}\n\`\`\``,
  });
  const report = check(fenced);
  assert.match(report.problems.join("\n"), /missing gate for `Lifecycle` checklist/);
  assert.match(report.problems.join("\n"), /missing gate for `Observability` checklist/);
  assert.equal(report.checked, 0);
});

void test("normalises CRLF pull request bodies", () => {
  const text = body({ extra: "Docs only N/A: no runtime change\n" }).replace(/\n/g, "\r\n");
  const report = check(text);
  assert.deepEqual(report.problems, []);
});

void test("requires real testing evidence or an explained gap", () => {
  const bareClaim = check(body({ testing: "## Testing\n\ntests were good pass\n" }));
  assert.match(bareClaim.problems.join("\n"), /commands actually run and their result/);
  const commandOnly = check(body({ testing: "## Testing\n\n`pnpm test:scripts`\n" }));
  assert.match(commandOnly.problems.join("\n"), /commands actually run and their result/);
  const noReason = check(body({ testing: "## Testing\n\nNot run.\n" }));
  assert.match(noReason.problems.join("\n"), /commands actually run and their result/);
  const explainedGap = check(
    body({ testing: "## Testing\n\nNot run: no macOS runner was available.\n" }),
  );
  assert.deepEqual(explainedGap.problems, []);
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
    testing: "## Testing\n\n<!-- N/A in a comment -->\n\n```bash\necho N/A\n```\n\nPassed.\n",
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
      "```bash\npnpm test:scripts\n```\n\nPassed.",
    );
  const report = checkPullRequestBody(ticked, loadHeadings(ROOT));
  assert.deepEqual(report.problems, []);
  assert.equal(report.checked, CHECKLIST_COUNT);
});

void test("pr-meta.yml runs the body check with pinned actions", () => {
  const raw = readFileSync(WORKFLOW, "utf8");
  const usesLines = raw.split("\n").filter((line) => line.trimStart().startsWith("uses:"));
  assert.ok(usesLines.length > 0);
  for (const line of usesLines) {
    assert.match(line, new RegExp(`@[0-9a-f]{${String(SHA_LENGTH)}} # v\\d`, "u"), line);
  }
  const parsed = parse(raw) as PrMetaWorkflow;
  assert.deepEqual(parsed.permissions, {});
  for (const key of [
    "PR_STANDARD_BLOB",
    "DEPENDENCY_CHECKER_BLOB",
    "DIFF_LINES_BLOB",
    "DEPENDENCY_BOT_BLOB",
  ]) {
    assert.match(parsed.env?.[key] ?? "", /^[0-9a-f]{40}$/u, key);
  }
  for (const type of ["opened", "edited", "reopened", "synchronize", "ready_for_review"]) {
    assert.ok(parsed.on?.pull_request?.types?.includes(type), type);
  }
  assert.deepEqual(parsed.on?.pull_request?.branches, ["main"]);
  const job = parsed.jobs.standard;
  assert.ok(job);
  assert.equal(job["runs-on"], "ubuntu-24.04");
  assert.equal(job["timeout-minutes"], TIMEOUT_MINUTES);
  assert.equal(job.permissions?.["pull-requests"], "read");
  const checkout = job.steps?.find((candidate) => candidate.uses?.startsWith("actions/checkout@"));
  assert.equal(checkout?.with?.["fetch-depth"], 0);
  const prepare = job.steps?.find((candidate) => candidate.name === "Prepare pinned gate checkers");
  assert.match(prepare?.run ?? "", /git cat-file blob "\$PR_STANDARD_BLOB"/);
  assert.match(prepare?.run ?? "", /git cat-file blob "\$DEPENDENCY_CHECKER_BLOB"/);
  assert.match(prepare?.run ?? "", /git cat-file blob "\$DIFF_LINES_BLOB"/);
  assert.match(prepare?.run ?? "", /git cat-file blob "\$DEPENDENCY_BOT_BLOB"/);
  const step = job.steps?.find((candidate) =>
    candidate.run?.startsWith('node "$RUNNER_TEMP/gates/check-pr-standard.ts"'),
  );
  assert.ok(step);
  const bodyEnv = step.env;
  assert.ok(bodyEnv);
  assert.equal(bodyEnv["PR_BODY"], "${{ github.event.pull_request.body }}");
  assert.equal(bodyEnv["PR_AUTHOR"], "${{ github.event.pull_request.user.login }}");
  assert.doesNotMatch(step.run ?? "", /github\.event/);
  const dependency = job.steps?.find((candidate) =>
    candidate.run?.startsWith('node "$RUNNER_TEMP/gates/check-dependency-change.ts"'),
  );
  assert.ok(dependency);
  const dependencyEnv = dependency.env;
  assert.ok(dependencyEnv);
  assert.equal(dependencyEnv["PR_BODY"], "${{ github.event.pull_request.body }}");
  assert.equal(dependencyEnv["PR_AUTHOR"], "${{ github.event.pull_request.user.login }}");
  assert.equal(dependencyEnv["PR_BASE_SHA"], "${{ github.event.pull_request.base.sha }}");
});

void test("reports duplicate checklist names instead of counting one gate twice", () => {
  const report = check(body(), [...HEADINGS, "Lifecycle"]);
  assert.match(report.problems.join("\n"), /duplicate checklist `Lifecycle`/);
  assert.equal(report.checked, TWO);
});

void test("reads only checklist headings outside comments and fenced examples", () => {
  const text = [
    "## Lifecycle checklist", "<!--", "## Hidden checklist", "-->",
    "~~~~md", "~~~", "## Sample checklist", "~~~~", "## Observability checklist",
  ].join("\r\n");
  assert.deepEqual(readChecklistHeadings(text), HEADINGS);
});

void test("example headings and unclosed comments cannot supply PR evidence", () => {
  const example = `~~~~md\n${TESTING_OK}\n~~~~\n`;
  assert.match(check(body({ testing: example })).problems.join("\n"), /missing `## Testing`/);
  const hidden = check(body({ extra: "<!-- unfinished" }));
  assert.equal(hidden.checked, 0);
  const release = check(body({ release: "~~~md\n" + RELEASE_OK }));
  assert.match(release.problems.join("\n"), /missing final `Release Notes:`/);
});

void test("only a valid closing fence ends a gate example", () => {
  const example = ["~~~md", "~~~more", gate("Lifecycle"), "~~~", gate("Observability")].join("\n");
  const report = check(body({ gates: example }));
  assert.equal(report.checked, 1);
  assert.match(report.problems.join("\n"), /missing gate for `Lifecycle`/);
});

void test("keeps shell headings and literal comment markers inside a test command block", () => {
  const testing = "## Testing\n\n```sh\n## Verify\nprintf '<!--'\npnpm tsc\n```\n\nExit code 0.\n";
  assert.deepEqual(check(body({ testing, extra: "~~~md\n## Testing\n~~~" })).problems, []);
});

void test("command options and skipped commands alone do not report a test outcome", () => {
  for (const text of [
    "`cargo nextest run --no-tests=fail`",
    "~~~sh\ncargo nextest run --no-tests=fail\n~~~",
    "pnpm test skipped.",
    "`pnpm test` skipped.",
    "Not run: `cargo test`.",
    "Not run: cargo test.",
  ]) {
    const report = check(body({ testing: "## Testing\n\n" + text }));
    assert.match(report.problems.join("\n"), /commands actually run and their result/, text);
  }
});

void test("recognises exit codes and a reason for a skipped command", () => {
  for (const text of ["`pnpm tsc` exited with code 1.", "`cargo test` skipped because Rust is unavailable."]) {
    assert.deepEqual(check(body({ testing: "## Testing\n\n" + text })).problems, [], text);
  }
});

void test("the final release section has a single meaningful bullet", () => {
  for (const release of [
    RELEASE_OK + "- Fixed installation\n",
    RELEASE_OK + RELEASE_OK,
    "Release Notes:\n\n- Improved\n",
    "Release Notes:\n\n- [GPUI] Improved\n",
  ]) {
    assert.ok(check(body({ release })).problems.length > 0, release);
  }
});

void test("inline examples of HTML comments leave the rest of the PR visible", () => {
  const extra = "The input ends with `<!--`.";
  assert.deepEqual(check(body({ extra })).problems, []);
});

void test("recognises a backticked exit code and reasons before the skipped command", () => {
  for (const text of [
    "`pnpm tsc` returned exit code `0`.",
    "No runner available, so `cargo test` was skipped.",
    "未运行：缺少测试环境。",
  ]) {
    assert.deepEqual(check(body({ testing: "## Testing\n\n" + text })).problems, [], text);
  }
});

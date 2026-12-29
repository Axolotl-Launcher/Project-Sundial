// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

// Checks a pull request body against the development standard gates: every
// checklist gate is ticked, every N/A carries a reason, the Testing section
// records real commands, and the final Release Notes bullet is valid.

import { readFileSync } from "node:fs";
import { join, resolve } from "node:path";

export const STANDARD_PATH = ".agents/docs/development-standard.md";
const CHECKLIST_HEADING = /^##\s+(.+?)\s+checklist\s*$/;
const GATE_LINE =
  /^- \[([ xX])\] Confirmed every item in the (.+?) checklist of \.agents\/docs\/development-standard\.md, or explained non-applicability in this PR(?:\s|$)/;
const GATE_HINT = "Confirmed every item in the";
const HTML_COMMENT = /<!--[\s\S]*?-->/g;
const NA_TOKEN = /\bN\/A\b/g;
const NA_REASON = /^:\s*(\S.*)$/;
const NA_BULLET = /^\s*- N\/A\s*$/;
const RELEASE_HEADING = /^(?:#+\s*)?Release Notes:\s*$/;
const RELEASE_BULLET = /^- (?:(?:Added|Fixed|Improved)\b|\[GPUI\] Improved\b|N\/A$)/;
const TESTING_HEADING = /^##\s+Testing\s*$/;
const NEXT_HEADING = /^##\s+/;
const FENCE_MARKER = /^(`{3,}|~{3,})/;
const PLACEHOLDER_REASON = "<reason>";
const TESTING_COMMAND =
  /\b(?:cargo|pnpm|node|git|gh|rustc|python|pytest|npm|deno|bun|make|cmake|just|prek|manual)\b|`[^`\n]+`/i;
const TESTING_OUTCOME =
  /\b(?:passed|pass|failed|fail|skipped|successful|success|succeeded|verified|confirmed|not run|not executed|did not run|could not run)\b|通过|失败|跳过|未运行|未执行/i;
const TESTING_NOT_RUN =
  /\b(?:not run|not executed|did not run|could not run|skipped)\b|未运行|未执行/i;
const TWO = 2;
const NODE_ARGUMENT_OFFSET = 2;

export interface PrStandardReport {
  readonly problems: readonly string[];
  readonly gates: number;
  readonly checked: number;
}

/// Removes HTML comments while keeping the line count unchanged.
export function stripHtmlComments(text: string): string {
  return text
    .replace(/\r\n?/g, "\n")
    .replace(HTML_COMMENT, (comment) => comment.replace(/[^\n]/g, ""));
}

export function readChecklistHeadings(text: string): string[] {
  const names: string[] = [];
  for (const line of text.split("\n")) {
    const match = CHECKLIST_HEADING.exec(line);
    if (match?.[1] !== undefined) {
      names.push(match[1]);
    }
  }
  return names;
}

function fenceFlags(lines: readonly string[]): boolean[] {
  const flags: boolean[] = [];
  let open: string | null = null;
  for (const line of lines) {
    const trimmed = line.trim();
    const marker = FENCE_MARKER.exec(trimmed)?.[1] ?? null;
    if (marker !== null && (open === null || trimmed.startsWith(open))) {
      open = open === null ? marker : null;
      flags.push(true);
    } else {
      flags.push(open !== null);
    }
  }
  return flags;
}

function checkGateLine(
  line: string,
  headings: readonly string[],
  states: Map<string, boolean>,
  problems: string[],
): boolean {
  const trimmed = line.trimStart();
  const match = GATE_LINE.exec(trimmed);
  if (match === null) {
    if (trimmed.includes(GATE_HINT) && trimmed.includes("development-standard.md")) {
      problems.push(`gate line must keep the template wording: ${trimmed}`);
    }
    return false;
  }
  const state = match[1] ?? " ";
  const name = match[2] ?? "";
  if (!headings.includes(name)) {
    problems.push(`gate refers to unknown checklist \`${name}\``);
    return false;
  }
  if (states.has(name)) {
    problems.push(`duplicate gate for \`${name}\` checklist`);
    return false;
  }
  states.set(name, state !== " ");
  return true;
}

function checkGates(
  lines: readonly string[],
  fences: readonly boolean[],
  headings: readonly string[],
  problems: string[],
): { readonly gates: number; readonly checked: number } {
  const states = new Map<string, boolean>();
  let gates = 0;
  for (const [index, line] of lines.entries()) {
    if (fences[index] === true) {
      continue;
    }
    if (checkGateLine(line, headings, states, problems)) {
      gates += 1;
    }
  }
  let checked = 0;
  for (const name of headings) {
    const state = states.get(name);
    if (state === undefined) {
      problems.push(`missing gate for \`${name}\` checklist`);
    } else if (!state) {
      problems.push(`gate for \`${name}\` checklist is not ticked`);
    } else {
      checked += 1;
    }
  }
  return { gates, checked };
}

function checkTesting(lines: readonly string[], problems: string[]): void {
  const start = lines.findIndex((line) => TESTING_HEADING.test(line.trim()));
  if (start < 0) {
    problems.push("missing `## Testing` section");
    return;
  }
  const body: string[] = [];
  for (const line of lines.slice(start + 1)) {
    if (NEXT_HEADING.test(line)) {
      break;
    }
    body.push(line);
  }
  const fences = fenceFlags(body);
  const content = body
    .map((line, index) => ({ line: line.trim(), fenced: fences[index] === true }))
    .filter(
      ({ line }) =>
        line.length > 0 &&
        FENCE_MARKER.exec(line) === null &&
        !line.startsWith("#"),
    );
  const hasCommand = content.some(({ line, fenced }) => fenced || TESTING_COMMAND.test(line));
  const hasOutcome = content.some(({ line }) => TESTING_OUTCOME.test(line));
  const hasNotRunReason = content.some(({ line }) => {
    if (!TESTING_NOT_RUN.test(line)) {
      return false;
    }
    const reason = line
      .replace(TESTING_NOT_RUN, " ")
      .replace(/^[\s:;,.()\-–—]+/u, "")
      .trim();
    return reason.split(/\s+/u).filter((word) => /[\p{L}\p{N}]/u.test(word)).length >= TWO;
  });
  if (!((hasCommand && hasOutcome) || hasNotRunReason)) {
    problems.push(
      "`## Testing` must record the commands actually run and their result, or explain why something was not run",
    );
  }
}

function isNaReasonValid(reason: string): boolean {
  const trimmed = reason.trim();
  return trimmed.length > 0 && trimmed !== PLACEHOLDER_REASON && !trimmed.startsWith("<");
}

function checkNaLine(line: string, releaseIndex: number, lineNumber: number, problems: string[]): void {
  const matches = [...line.matchAll(NA_TOKEN)];
  if (matches.length === 0) {
    return;
  }
  for (const match of matches) {
    const index = match.index;
    if (lineNumber > releaseIndex + 1 && NA_BULLET.test(line)) {
      continue;
    }
    const rest = line.slice(index + match[0].length);
    const reason = NA_REASON.exec(rest);
    if (reason === null || !isNaReasonValid(reason[1] ?? "")) {
      problems.push(`line ${String(lineNumber)}: \`N/A\` needs a reason in the form \`N/A: <reason>\``);
      return;
    }
  }
}

function checkNaReasons(
  lines: readonly string[],
  fences: readonly boolean[],
  releaseIndex: number,
  problems: string[],
): void {
  for (let index = 0; index < lines.length; index += 1) {
    if (fences[index] === true) {
      continue;
    }
    checkNaLine(lines[index] ?? "", releaseIndex, index + 1, problems);
  }
}

function checkReleaseBullets(after: readonly string[], problems: string[]): void {
  if ((after[0] ?? "").trim() !== "") {
    problems.push("`Release Notes:` must be followed by a blank line");
  }
  const bullets = after.filter((line) => line.trim().length > 0);
  if (bullets.length === 0) {
    problems.push("`Release Notes:` needs a `- Added`, `- Fixed`, `- Improved`, or `- N/A` bullet");
    return;
  }
  for (const bullet of bullets) {
    const trimmed = bullet.trim();
    if (!RELEASE_BULLET.test(trimmed)) {
      problems.push(`Release Notes bullet must start with Added, Fixed, Improved, or N/A: ${trimmed}`);
    }
  }
}

function checkReleaseNotes(lines: readonly string[], problems: string[]): number {
  let index = -1;
  for (let cursor = 0; cursor < lines.length; cursor += 1) {
    if (RELEASE_HEADING.test((lines[cursor] ?? "").trim())) {
      index = cursor;
    }
  }
  if (index < 0) {
    problems.push("missing final `Release Notes:` section");
    return lines.length;
  }
  checkReleaseBullets(lines.slice(index + 1), problems);
  return index;
}

/// Validates a pull request body against the given checklist names.
export function checkPullRequestBody(
  body: string,
  headings: readonly string[],
): PrStandardReport {
  if (body.trim().length === 0) {
    return { problems: ["pull request body is empty"], gates: 0, checked: 0 };
  }
  const problems: string[] = [];
  const lines = stripHtmlComments(body).split("\n");
  const fences = fenceFlags(lines);
  const gateResult = checkGates(lines, fences, headings, problems);
  const releaseIndex = checkReleaseNotes(lines, problems);
  checkNaReasons(lines, fences, releaseIndex, problems);
  checkTesting(lines, problems);
  return { problems, gates: gateResult.gates, checked: gateResult.checked };
}

/// Reads the checklist headings from the repository standard document.
export function loadHeadings(root: string): string[] {
  const text = readFileSync(join(root, STANDARD_PATH), "utf8");
  return readChecklistHeadings(text);
}

interface BodySource {
  readonly body: string;
  readonly root: string;
}

function parseArgs(argv: readonly string[]): BodySource {
  let body: string | undefined = process.env.PR_BODY;
  let root = resolve(import.meta.dirname, "..");
  for (let index = 0; index < argv.length; index += 1) {
    const arg = argv[index] ?? "";
    if (arg === "--body") {
      body = argv[index + 1];
      index += 1;
    } else if (arg === "--body-file") {
      body = readFileSync(argv[index + 1] ?? "", "utf8");
      index += 1;
    } else if (arg === "--root") {
      root = argv[index + 1] ?? root;
      index += 1;
    }
  }
  return { body: body ?? "", root };
}

function main(): number {
  let source: BodySource;
  try {
    source = parseArgs(process.argv.slice(NODE_ARGUMENT_OFFSET));
  } catch (error) {
    console.error(error instanceof Error ? error.message : String(error));
    return 1;
  }
  if (source.body.trim().length === 0) {
    console.error("No pull request body was provided; pass --body, --body-file, or set PR_BODY.");
    return 1;
  }
  let headings: string[];
  try {
    headings = loadHeadings(source.root);
  } catch (error) {
    console.error(`Cannot read ${STANDARD_PATH}: ${error instanceof Error ? error.message : String(error)}`);
    return 1;
  }
  if (headings.length < TWO) {
    console.error(`${STANDARD_PATH}: no \`## ... checklist\` headings found`);
    return 1;
  }
  const report = checkPullRequestBody(source.body, headings);
  if (report.problems.length > 0) {
    console.error("Pull request standard check failed:");
    for (const problem of report.problems) {
      console.error(`  ${problem}`);
    }
    return 1;
  }
  console.log(
    `Pull request standard check passed: ${String(report.checked)}/${String(report.gates)} gates ticked across ${String(headings.length)} checklists.`,
  );
  return 0;
}

if (import.meta.main) {
  process.exit(main());
}

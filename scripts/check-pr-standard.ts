// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import { readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { automatedDependencyBodyReport, isAutomatedDependencyAuthor } from "./dependency-bot.ts";

export const STANDARD_PATH = ".agents/docs/development-standard.md";
const CHECKLIST_HEADING = /^##\s+(.+?)\s+checklist\s*$/;
const GATE_LINE =
  /^- \[([ xX])\] Confirmed every item in the (.+?) checklist of \.agents\/docs\/development-standard\.md, or explained non-applicability in this PR(?:\s|$)/;
const GATE_HINT = "Confirmed every item in the";
const COMMENT_END = "-->";
const NA_TOKEN = /\bN\/A\b/g;
const NA_REASON = /^:\s*(\S.*)$/;
const NA_BULLET = /^\s*- N\/A\s*$/;
const RELEASE_HEADING = /^(?:#+\s*)?Release Notes:\s*$/;
const RELEASE_BULLET = /^- (?:(?:Added|Fixed|Improved|\[GPUI\] Improved)\s+\S|N\/A$)/;
const TESTING_HEADING = /^##\s+Testing\s*$/;
const NEXT_HEADING = /^##\s+/;
const FENCE_MARKER = /^ {0,3}(`{3,}(?=[^`]*$)|~{3,})/;
const FENCE_END = /^ {0,3}(`{3,}|~{3,})[ \t]*$/;
const INLINE_CODE = /`([^`]+)`/g;
const PLACEHOLDER_REASON = "<reason>";
const TESTING_COMMAND =
  /\b(?:cargo|pnpm|node|git|gh|rustc|python|pytest|npm|deno|bun|make|cmake|just|prek|manual)\b|`[^`\n]+`/i;
const TESTING_OUTCOME =
  /(?<![=/-])\b(?:passed|pass|failed|fail|successful|success|succeeded|verified|confirmed)\b(?!-)|通过|失败/i;
const EXIT_CODE = /\bexit(?:ed)?(?: with)?(?: code)?\s*[:=]?\s*-?\d+\b|退出码\s*[:：]?\s*\d+/i;
const TESTING_NOT_RUN =
  /\b(?:not run|not executed|did not run|could not run|skipped)\b|未运行|未执行|跳过/i;
const TWO = 2;
const NODE_ARGUMENT_OFFSET = 2;

export interface PrStandardReport {
  readonly problems: readonly string[];
  readonly gates: number;
  readonly checked: number;
}

interface Markdown {
  readonly lines: readonly string[];
  readonly prose: readonly string[];
}

function outsideComments(line: string, hidden: boolean): { text: string; hidden: boolean } {
  const opening = /`[^`]+`|<!--/g;
  let text = "";
  let offset = 0;
  while (offset < line.length) {
    if (hidden) {
      const end = line.indexOf(COMMENT_END, offset);
      if (end < 0) {
        return { text, hidden };
      }
      offset = end + COMMENT_END.length;
      hidden = false;
      continue;
    }
    opening.lastIndex = offset;
    const token = opening.exec(line);
    if (token === null) {
      return { text: text + line.slice(offset), hidden };
    }
    hidden = token[0] === "<!--";
    text += line.slice(offset, hidden ? token.index : opening.lastIndex);
    offset = opening.lastIndex;
  }
  return { text, hidden };
}

export function readMarkdown(text: string): Markdown {
  const lines: string[] = [];
  const prose: string[] = [];
  let fence: string | undefined;
  let hidden = false;
  for (const line of text.split(/\r\n?|\n/)) {
    if (fence !== undefined) {
      if (FENCE_END.exec(line)?.[1]?.startsWith(fence)) {
        fence = undefined;
      }
      lines.push(line);
      prose.push("");
      continue;
    }
    fence = hidden ? undefined : FENCE_MARKER.exec(line)?.[1];
    if (fence !== undefined) {
      lines.push(line);
      prose.push("");
      continue;
    }
    const visible = outsideComments(line, hidden);
    hidden = visible.hidden;
    lines.push(visible.text);
    prose.push(visible.text);
  }
  return { lines, prose };
}

export function stripHtmlComments(text: string): string {
  return readMarkdown(text).lines.join("\n");
}

interface ChecklistSection {
  readonly name: string;
  readonly lines: string[];
}

export function checklistSections(prose: readonly string[]): ChecklistSection[] {
  const sections: ChecklistSection[] = [];
  let current: ChecklistSection | undefined;
  for (const line of prose) {
    if (!NEXT_HEADING.test(line)) {
      current?.lines.push(line);
      continue;
    }
    const name = CHECKLIST_HEADING.exec(line)?.[1];
    current = name === undefined ? undefined : { name, lines: [] };
    if (current !== undefined) {
      sections.push(current);
    }
  }
  return sections;
}

export function readChecklistHeadings(text: string): string[] {
  return checklistSections(readMarkdown(text).prose).map(({ name }) => name);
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
  headings: readonly string[],
  problems: string[],
): { readonly gates: number; readonly checked: number } {
  const states = new Map<string, boolean>();
  let gates = 0;
  for (const line of lines) {
    if (checkGateLine(line, headings, states, problems)) {
      gates += 1;
    }
  }
  let checked = 0;
  const seen = new Set<string>();
  for (const name of headings) {
    if (seen.has(name)) {
      problems.push(`duplicate checklist \`${name}\``);
      continue;
    }
    seen.add(name);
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

function explainsSkippedTest(line: string): boolean {
  if (!TESTING_NOT_RUN.test(line)) {
    return false;
  }
  const reason = line
    .replace(TESTING_NOT_RUN, " ")
    .replace(INLINE_CODE, " ")
    .replace(TESTING_COMMAND, " ")
    .replace(/(?:^|\s)--?\S+/g, " ");
  return /\p{Script=Han}{2,}/u.test(reason)
    || reason.split(/\s+/u).filter((word) => /[\p{L}\p{N}]/u.test(word)).length >= TWO;
}

function checkTesting({ lines, prose }: Markdown, problems: string[]): void {
  const start = prose.findIndex((line) => TESTING_HEADING.test(line.trim()));
  if (start < 0) {
    problems.push("missing `## Testing` section");
    return;
  }
  let command = false;
  let outcome = false;
  let explained = false;
  for (let index = start + 1; index < lines.length; index += 1) {
    const visible = prose[index] ?? "";
    if (NEXT_HEADING.test(visible.trimStart()) || RELEASE_HEADING.test(visible.trim())) {
      break;
    }
    const line = (lines[index] ?? "").trim();
    if (line.length === 0 || FENCE_MARKER.test(line) || line.startsWith("#")) {
      continue;
    }
    command ||= visible === "" || TESTING_COMMAND.test(line);
    const result = line.replace(INLINE_CODE, (_, code: string) => /^-?\d+$/.test(code) ? code : "");
    outcome ||= TESTING_OUTCOME.test(result) || EXIT_CODE.test(result);
    explained ||= explainsSkippedTest(visible);
  }
  if (!(command && outcome) && !explained) {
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
  releaseIndex: number,
  problems: string[],
): void {
  for (let index = 0; index < lines.length; index += 1) {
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
  let valid = 0;
  for (const bullet of bullets) {
    const trimmed = bullet.trim();
    if (RELEASE_BULLET.test(trimmed)) {
      valid += 1;
    } else {
      problems.push(`Release Notes bullet must start with Added, Fixed, Improved, or N/A: ${trimmed}`);
    }
  }
  if (valid > 1) {
    problems.push("Release Notes must contain exactly one bullet");
  }
}

function checkReleaseNotes({ lines, prose }: Markdown, problems: string[]): number {
  let index = -1;
  for (let cursor = 0; cursor < lines.length; cursor += 1) {
    if (RELEASE_HEADING.test((prose[cursor] ?? "").trim())) {
      if (index >= 0) {
        problems.push("duplicate Release Notes section");
      }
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

export function checkPullRequestBody(
  body: string,
  headings: readonly string[],
  author?: string,
): PrStandardReport {
  if (isAutomatedDependencyAuthor(author)) {
    return automatedDependencyBodyReport(body);
  }
  if (body.trim().length === 0) {
    return { problems: ["pull request body is empty"], gates: 0, checked: 0 };
  }
  const problems: string[] = [];
  const markdown = readMarkdown(body);
  const gateResult = checkGates(markdown.prose, headings, problems);
  const releaseIndex = checkReleaseNotes(markdown, problems);
  checkNaReasons(markdown.prose, releaseIndex, problems);
  checkTesting(markdown, problems);
  return { problems, gates: gateResult.gates, checked: gateResult.checked };
}

export function loadHeadings(root: string): string[] {
  const text = readFileSync(join(root, STANDARD_PATH), "utf8");
  return readChecklistHeadings(text);
}

interface BodySource {
  readonly body: string;
  readonly root: string;
  readonly author: string | undefined;
}

function parseArgs(argv: readonly string[]): BodySource {
  let body = process.env.PR_BODY;
  const author = process.env.PR_AUTHOR;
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
  return { body: body ?? "", root, author };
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
  const report = checkPullRequestBody(source.body, headings, source.author);
  if (report.problems.length > 0) {
    console.error("Pull request standard check failed:");
    for (const problem of report.problems) {
      console.error(`  ${problem}`);
    }
    return 1;
  }
  const summary = isAutomatedDependencyAuthor(source.author)
    ? "Pull request standard check passed: automated dependency pull request body."
    : `Pull request standard check passed: ${String(report.checked)}/${String(report.gates)} gates ticked across ${String(headings.length)} checklists.`;
  console.log(summary);
  return 0;
}

if (import.meta.main) {
  process.exit(main());
}

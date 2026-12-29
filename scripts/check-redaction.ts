// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

// Rejects added tracing fields and arguments that pass a raw URL, token,
// password, cookie, authorization header, or secret without redaction.

import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { collectPullRequestDiff, linesByFile } from "./diff-lines.ts";
import { isProductionRust } from "./lifecycle-rust.ts";
import { isTestLine, testLineRanges } from "./rust-scan.ts";

const OBSERVABILITY_PREFIX = "backend/owners/observability/";
const MAX_CALL_LINES = 30;
const NODE_ARGUMENT_OFFSET = 2;

const SENSITIVE_NAMES = [
  "access_token",
  "refresh_token",
  "authorization",
  "raw_url",
  "password",
  "cookie",
  "secret",
  "token",
  "url",
] as const;
const SENSITIVE = new RegExp(`\\b(?:${SENSITIVE_NAMES.join("|")})\\b`, "g");
const TRIGGER =
  /\btracing::[A-Za-z_]+!|\b(?:span|info|warn|error|debug)!|\bOperationGuard\b|\boperation_span\b/;
const WRAPPER_CALL =
  "(?:redact_url|redact|UrlSummary|Secret)(?:::[A-Za-z0-9_]+)?(?:<[^<>]*>)?\\s*\\(";
const WRAPPED_ARG = new RegExp(`${WRAPPER_CALL}\\s*&?\\s*(?:[A-Za-z_][A-Za-z0-9_]*\\.)*\\s*$`);
const WRAPPED_VALUE = /^\s*[%?&]?\s*(?:redact_url|redact|UrlSummary|Secret)\b/;
const STRING_LITERAL = /"(?:\\.|[^"\\])*"/g;
const LINE_COMMENT = /\/\/.*$/;
const CALL_NAME = /^\s*\(/;
const SEPARATOR = /^\s*[=:]\s*/;
const FORMAT_CALL = /\bformat!\s*\(/;
const HTTP_LITERAL = /["']https?:\/\//;

export interface RedactionProblem {
  readonly file: string;
  readonly line: number;
  readonly message: string;
}

export interface RedactionReport {
  readonly problems: readonly RedactionProblem[];
  readonly checked: number;
}

function maskStrings(line: string): string {
  return line.replace(STRING_LITERAL, (literal) => " ".repeat(literal.length));
}

function parenBalance(line: string): number {
  const masked = maskStrings(line).replace(LINE_COMMENT, "");
  let balance = 0;
  for (const char of masked) {
    if (char === "(") {
      balance += 1;
    } else if (char === ")") {
      balance -= 1;
    }
  }
  return balance;
}

interface CallRange {
  readonly start: number;
  readonly end: number;
}

/// Finds the tracing call that encloses `index`, as 0-based line indexes.
function callRange(lines: readonly string[], index: number): CallRange | null {
  let start = -1;
  for (let cursor = index; cursor >= 0 && index - cursor <= MAX_CALL_LINES; cursor -= 1) {
    if (TRIGGER.test(lines[cursor] ?? "")) {
      start = cursor;
      break;
    }
  }
  if (start < 0) {
    return null;
  }
  let end = start;
  let depth = 0;
  for (let cursor = start; cursor < lines.length && cursor - start <= MAX_CALL_LINES; cursor += 1) {
    depth += parenBalance(lines[cursor] ?? "");
    end = cursor;
    if (depth <= 0) {
      break;
    }
  }
  return { start, end };
}

/// Lists the raw sensitive names a tracing line passes directly.
export function offendingNames(line: string): string[] {
  const masked = maskStrings(line);
  const found: string[] = [];
  for (const match of masked.matchAll(SENSITIVE)) {
    const name = match[0];
    const index = match.index;
    const after = masked.slice(index + name.length);
    if (CALL_NAME.test(after)) {
      continue;
    }
    if (WRAPPED_ARG.test(masked.slice(0, index))) {
      continue;
    }
    const separator = SEPARATOR.exec(after);
    if (separator !== null && WRAPPED_VALUE.test(after.slice(separator[0].length))) {
      continue;
    }
    found.push(name);
  }
  return found;
}

function problemKey(problem: RedactionProblem): string {
  return `${problem.file}:${String(problem.line)}:${problem.message}`;
}

function addProblem(
  problems: RedactionProblem[],
  seen: Set<string>,
  problem: RedactionProblem,
): void {
  const key = problemKey(problem);
  if (seen.has(key)) {
    return;
  }
  seen.add(key);
  problems.push(problem);
}

function scanRange(
  file: string,
  lines: readonly string[],
  added: ReadonlySet<number>,
  tests: readonly (readonly [number, number])[],
  range: CallRange,
  problems: RedactionProblem[],
  seen: Set<string>,
): number {
  let checked = 0;
  const callText = lines.slice(range.start, range.end + 1).join("\n");
  const hasHttpLiteral = HTTP_LITERAL.test(callText);
  for (let lineNumber = range.start + 1; lineNumber <= range.end + 1; lineNumber += 1) {
    if (!added.has(lineNumber) || isTestLine(tests, lineNumber)) {
      continue;
    }
    const text = lines[lineNumber - 1] ?? "";
    if (text.trimStart().startsWith("//")) {
      continue;
    }
    checked += 1;
    for (const name of offendingNames(text)) {
      addProblem(problems, seen, {
        file,
        line: lineNumber,
        message: `tracing field or argument passes \`${name}\` without redaction; wrap it in Secret<...>, redact(...), redact_url(...), or UrlSummary`,
      });
    }
    if (FORMAT_CALL.test(text) && hasHttpLiteral) {
      addProblem(problems, seen, {
        file,
        line: lineNumber,
        message: "format! builds an http URL inside a log call; pass a redacted URL or UrlSummary",
      });
    }
  }
  return checked;
}

/// Checks the added lines of one Rust file.
export function checkRedactionFile(
  file: string,
  source: string,
  addedLines: readonly number[],
): RedactionReport {
  const lines = source.split("\n");
  const tests = testLineRanges(source);
  const added = new Set(addedLines);
  const problems: RedactionProblem[] = [];
  const seen = new Set<string>();
  const ranges = new Set<string>();
  let checked = 0;
  for (const lineNumber of [...added].sort((left, right) => left - right)) {
    if (isTestLine(tests, lineNumber)) {
      continue;
    }
    const text = lines[lineNumber - 1] ?? "";
    if (text.trimStart().startsWith("//")) {
      continue;
    }
    const range = callRange(lines, lineNumber - 1);
    if (range === null) {
      continue;
    }
    const key = `${String(range.start)}:${String(range.end)}`;
    if (ranges.has(key)) {
      continue;
    }
    ranges.add(key);
    checked += scanRange(file, lines, added, tests, range, problems, seen);
  }
  return { problems, checked };
}

/// True for a Rust file the redaction gate scans: production code outside the
/// observability crate that implements the redaction helpers.
export function isGatedFile(file: string): boolean {
  return (
    file.endsWith(".rs") &&
    isProductionRust(file) &&
    !file.startsWith(OBSERVABILITY_PREFIX)
  );
}

/// Checks the added Rust lines of the working tree or the pull request diff.
export function checkChanges(root: string, base: string | undefined): RedactionReport {
  const { summary } = collectPullRequestDiff(root, base);
  const problems: RedactionProblem[] = [];
  let checked = 0;
  for (const [file, lines] of linesByFile(summary)) {
    if (!isGatedFile(file)) {
      continue;
    }
    let source: string;
    try {
      source = readFileSync(resolve(root, file), "utf8");
    } catch {
      continue;
    }
    const result = checkRedactionFile(
      file,
      source,
      lines.map((line) => line.line),
    );
    problems.push(...result.problems);
    checked += result.checked;
  }
  return { problems, checked };
}

interface Options {
  readonly base: string | undefined;
  readonly root: string;
}

function parseArgs(argv: readonly string[]): Options {
  let base: string | undefined = process.env.PR_BASE_SHA;
  let root = resolve(import.meta.dirname, "..");
  for (let index = 0; index < argv.length; index += 1) {
    const arg = argv[index] ?? "";
    if (arg === "--base") {
      base = argv[index + 1];
      index += 1;
    } else if (arg === "--root") {
      root = argv[index + 1] ?? root;
      index += 1;
    }
  }
  return { base, root };
}

function main(): number {
  try {
    const options = parseArgs(process.argv.slice(NODE_ARGUMENT_OFFSET));
    const report = checkChanges(options.root, options.base);
    if (report.problems.length > 0) {
      console.error("Redaction check failed:");
      for (const problem of report.problems) {
        console.error(`  ${problem.file}:${String(problem.line)}: ${problem.message}`);
      }
      return 1;
    }
    console.log(`Redaction check passed: ${String(report.checked)} added log lines scanned.`);
    return 0;
  } catch (error) {
    console.error(error instanceof Error ? error.message : String(error));
    return 1;
  }
}

if (import.meta.main) {
  process.exit(main());
}

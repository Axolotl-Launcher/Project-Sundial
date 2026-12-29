// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

// Guards business instrumentation on changed code: every added or modified
// `pub`/`pub(crate)` function under backend/ must carry a trace marker in its
// body or in a same-file function it calls, or an explicit `// no-trace:` note.

import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { changedLinesByFile, collectPullRequestDiff, trackedFiles } from "./diff-lines.ts";
import { isProductionRust } from "./lifecycle-rust.ts";
import {
  escapeRegExp,
  hasNoTraceAbove,
  rustFunctions,
  type RustFunction,
} from "./rust-scan.ts";

const BACKEND_PREFIX = "backend/";
const OBSERVABILITY_PREFIX = "backend/owners/observability/";
const RUST_EXTENSION = ".rs";
const NODE_ARGUMENT_OFFSET = 2;

export const TRACE_MARKERS = [
  "operation_span",
  "OperationGuard",
  "instrument_result",
  "event_span",
  "record_outcome",
  "record_error",
] as const;

const MARKER_PATTERNS = TRACE_MARKERS.map((marker) => new RegExp(`\\b${marker}\\b`));

export interface InstrumentationProblem {
  readonly file: string;
  readonly line: number;
  readonly name: string;
  readonly message: string;
}

export interface InstrumentationReport {
  readonly problems: readonly InstrumentationProblem[];
  readonly warnings: readonly InstrumentationProblem[];
  readonly checked: number;
}

export function hasTraceMarker(text: string): boolean {
  return MARKER_PATTERNS.some((pattern) => pattern.test(text));
}

function callsInstrumented(body: string, names: readonly string[]): boolean {
  return names.some((name) => {
    const call = new RegExp(`\\b${escapeRegExp(name)}\\s*(?:::<[^<>]*>)?\\s*\\(`);
    return call.test(body);
  });
}

function touches(fn: RustFunction, changedLines: ReadonlySet<number>): boolean {
  for (const line of changedLines) {
    if (line >= fn.startLine && line <= fn.endLine) {
      return true;
    }
  }
  return false;
}

/// True for a tracked backend Rust file the gate owns: not a test file, not a
/// vendored path, and not the observability crate that defines the markers.
export function isGatedFile(file: string): boolean {
  return (
    file.startsWith(BACKEND_PREFIX) &&
    file.endsWith(RUST_EXTENSION) &&
    !file.startsWith(OBSERVABILITY_PREFIX) &&
    isProductionRust(file)
  );
}

/// Checks one source file; `changedLines` null checks every function.
export function checkSource(
  file: string,
  source: string,
  changedLines: ReadonlySet<number> | null,
): { readonly problems: InstrumentationProblem[]; readonly checked: number } {
  const all = rustFunctions(source).filter((fn) => !fn.inTrait && !fn.inTest);
  const functions = all.filter((fn) => fn.isPublic);
  const instrumented = all.filter((fn) => hasTraceMarker(fn.body)).map((fn) => fn.name);
  const lines = source.split("\n");
  const problems: InstrumentationProblem[] = [];
  let checked = 0;
  for (const fn of functions) {
    if (changedLines !== null && !touches(fn, changedLines)) {
      continue;
    }
    checked += 1;
    if (hasTraceMarker(fn.body) || callsInstrumented(fn.body, instrumented)) {
      continue;
    }
    if (hasNoTraceAbove(lines, fn.startLine)) {
      continue;
    }
    problems.push({
      file,
      line: fn.startLine,
      name: fn.name,
      message: `public function \`${fn.name}\` has no trace marker (${TRACE_MARKERS.join(", ")}) and no \`// no-trace: <reason>\` comment`,
    });
  }
  return { problems, checked };
}

function readFile(root: string, file: string): string | null {
  try {
    return readFileSync(resolve(root, file), "utf8");
  } catch {
    return null;
  }
}

/// Checks the functions touched by the working tree or the PR base diff.
export function checkChanges(root: string, base: string | undefined): InstrumentationReport {
  const { summary } = collectPullRequestDiff(root, base);
  const problems: InstrumentationProblem[] = [];
  let checked = 0;
  for (const [file, lines] of changedLinesByFile(summary)) {
    if (!isGatedFile(file)) {
      continue;
    }
    const source = readFile(root, file);
    if (source === null) {
      continue;
    }
    const changed = new Set(lines.map((line) => line.line));
    const result = checkSource(file, source, changed);
    problems.push(...result.problems);
    checked += result.checked;
  }
  return { problems, warnings: [], checked };
}

/// Scans every tracked backend file; findings are warnings only.
export function checkAll(root: string): InstrumentationReport {
  const warnings: InstrumentationProblem[] = [];
  let checked = 0;
  for (const file of trackedFiles(root, BACKEND_PREFIX)) {
    if (!isGatedFile(file)) {
      continue;
    }
    const source = readFile(root, file);
    if (source === null) {
      continue;
    }
    const result = checkSource(file, source, null);
    warnings.push(...result.problems);
    checked += result.checked;
  }
  return { problems: [], warnings, checked };
}

interface Options {
  readonly base: string | undefined;
  readonly all: boolean;
  readonly root: string;
}

function parseArgs(argv: readonly string[]): Options {
  let base: string | undefined = process.env.PR_BASE_SHA;
  let all = false;
  let root = resolve(import.meta.dirname, "..");
  for (let index = 0; index < argv.length; index += 1) {
    const arg = argv[index] ?? "";
    if (arg === "--all") {
      all = true;
    } else if (arg === "--base") {
      base = argv[index + 1];
      index += 1;
    } else if (arg.startsWith("--base=")) {
      base = arg.slice("--base=".length);
    } else if (arg === "--root") {
      root = argv[index + 1] ?? root;
      index += 1;
    }
  }
  return { base, all, root };
}

function printReport(result: InstrumentationReport, warnOnly: boolean): number {
  for (const warning of result.warnings) {
    console.warn(`warning: ${warning.file}:${String(warning.line)}: ${warning.message}`);
  }
  if (warnOnly) {
    console.log(
      `Instrumentation scan (warn only): ${String(result.checked)} public functions, ${String(result.warnings.length)} warnings.`,
    );
    return 0;
  }
  if (result.problems.length > 0) {
    console.error("Instrumentation check failed:");
    for (const problem of result.problems) {
      console.error(`  ${problem.file}:${String(problem.line)}: ${problem.message}`);
    }
    return 1;
  }
  console.log(`Instrumentation check passed: ${String(result.checked)} changed public functions traced.`);
  return 0;
}

function main(): number {
  const options = parseArgs(process.argv.slice(NODE_ARGUMENT_OFFSET));
  try {
    if (options.all) {
      return printReport(checkAll(options.root), true);
    }
    return printReport(checkChanges(options.root, options.base), false);
  } catch (error) {
    console.error(error instanceof Error ? error.message : String(error));
    return 1;
  }
}

if (import.meta.main) {
  process.exit(main());
}

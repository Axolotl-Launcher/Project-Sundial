// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

// Parses unified diffs into the changed files and the added lines they carry,
// so the PR guardrails can inspect only the code a pull request touches.

import { constants as bufferConstants } from "node:buffer";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join } from "node:path";

export interface AddedLine {
  readonly file: string;
  readonly line: number;
  readonly text: string;
}

export interface DiffSummary {
  readonly files: readonly string[];
  readonly added: readonly AddedLine[];
  readonly removed: readonly AddedLine[];
}

const DIFF_GIT_PREFIX = "diff --git ";
const HUNK = /^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/;
const ESCAPE_WIDTH = 2;
const MAX_OCTAL_DIGITS = 2;

function runGit(root: string, args: readonly string[]): string {
  return execFileSync("git", args, {
    cwd: root,
    encoding: "utf8",
    maxBuffer: bufferConstants.MAX_LENGTH,
    stdio: ["ignore", "pipe", "pipe"],
  });
}

function stripTimestamp(path: string): string {
  const tab = path.indexOf("\t");
  return tab < 0 ? path : path.slice(0, tab);
}

function octalEscape(
  body: string,
  index: number,
  first: string,
): { readonly octal: string; readonly nextIndex: number } {
  let octal = first;
  let cursor = index;
  for (let count = 0; count < MAX_OCTAL_DIGITS && cursor + 1 < body.length; count += 1) {
    const digit = body[cursor + 1] ?? "";
    if (!/[0-7]/.test(digit)) {
      break;
    }
    octal += digit;
    cursor += 1;
  }
  return { octal, nextIndex: cursor };
}

function decodeGitQuoted(quoted: string): string {
  const body = quoted.slice(1, quoted.length - 1);
  const bytes: number[] = [];
  const simple: Readonly<Record<string, number>> = {
    a: 7,
    b: 8,
    t: 9,
    n: 10,
    v: 11,
    f: 12,
    r: 13,
    '"': 34,
    "\\": 92,
  };
  for (let index = 0; index < body.length; index += 1) {
    const char = body[index] ?? "";
    if (char !== "\\") {
      bytes.push(...Buffer.from(char, "utf8"));
      continue;
    }
    index += 1;
    const next = body[index];
    if (next === undefined) {
      break;
    }
    const replacement = simple[next];
    if (replacement !== undefined) {
      bytes.push(replacement);
    } else if (/[0-7]/.test(next)) {
      const escape = octalEscape(body, index, next);
      bytes.push(Number.parseInt(escape.octal, 8));
      index = escape.nextIndex;
    } else {
      bytes.push(...Buffer.from(next, "utf8"));
    }
  }
  return Buffer.from(bytes).toString("utf8");
}

function readGitPathToken(
  text: string,
  start: number,
): { readonly path: string; readonly end: number } | null {
  if (start >= text.length) {
    return null;
  }
  if (text[start] !== '"') {
    const space = text.indexOf(" ", start);
    const end = space < 0 ? text.length : space;
    return { path: text.slice(start, end), end };
  }
  let end = start + 1;
  while (end < text.length) {
    if (text[end] === "\\") {
      end += ESCAPE_WIDTH;
      continue;
    }
    if (text[end] === '"') {
      return { path: decodeGitQuoted(text.slice(start, end + 1)), end: end + 1 };
    }
    end += 1;
  }
  return null;
}

function stripPrefix(path: string, prefix: string): string {
  return path.startsWith(prefix) ? path.slice(prefix.length) : path;
}

function parseDiffGit(raw: string): readonly [string, string] | null {
  const rest = raw.slice(DIFF_GIT_PREFIX.length);
  if (rest.startsWith('"')) {
    const first = readGitPathToken(rest, 0);
    if (first === null) {
      return null;
    }
    let position = first.end;
    while (rest[position] === " ") {
      position += 1;
    }
    const second = readGitPathToken(rest, position);
    if (second === null) {
      return null;
    }
    return [stripPrefix(first.path, "a/"), stripPrefix(second.path, "b/")];
  }
  const match = /^a\/(.+) b\/(.+)$/.exec(rest);
  return match === null ? null : [match[1] ?? "", match[2] ?? ""];
}

function parseHeaderPath(raw: string, marker: string, prefix: string): string | null {
  if (!raw.startsWith(marker)) {
    return null;
  }
  const value = raw.slice(marker.length);
  if (value.startsWith('"')) {
    const token = readGitPathToken(value, 0);
    return token === null ? null : stripPrefix(token.path, prefix);
  }
  const path = stripTimestamp(value);
  return path.startsWith(prefix) ? path.slice(prefix.length) : null;
}

interface ParseState {
  readonly files: Set<string>;
  readonly added: AddedLine[];
  readonly removed: AddedLine[];
  file: string | null;
  inHunk: boolean;
  nextLine: number;
}

function applyDiffGit(state: ParseState, raw: string): void {
  const paths = parseDiffGit(raw);
  if (paths !== null) {
    state.files.add(paths[0]);
    state.files.add(paths[1]);
  }
  state.file = null;
  state.inHunk = false;
}

function applyHunkLine(state: ParseState, raw: string): boolean {
  if (!state.inHunk) {
    return false;
  }
  if (raw.startsWith("\\")) {
    return true;
  }
  if (state.file !== null && raw.startsWith("+")) {
    state.added.push({ file: state.file, line: state.nextLine, text: raw.slice(1) });
    state.nextLine += 1;
    return true;
  }
  if (state.file !== null && raw.startsWith("-")) {
    state.removed.push({
      file: state.file,
      line: Math.max(1, state.nextLine),
      text: raw.slice(1),
    });
    return true;
  }
  if (raw.startsWith(" ")) {
    state.nextLine += 1;
    return true;
  }
  state.inHunk = false;
  return false;
}

function applyHeader(state: ParseState, raw: string): void {
  if (raw.startsWith("+++ ")) {
    const path = parseHeaderPath(raw, "+++ ", "b/");
    if (path !== null) {
      state.file = path;
      state.files.add(path);
    }
    return;
  }
  if (raw.startsWith("--- ")) {
    const path = parseHeaderPath(raw, "--- ", "a/");
    if (path !== null) {
      state.files.add(path);
    }
    return;
  }
  const hunk = HUNK.exec(raw);
  if (hunk !== null) {
    state.nextLine = Number(hunk[3] ?? "1");
    state.inHunk = true;
  }
}

/// Collects the changed file names, added lines and removed lines from a
/// `git diff -U0` body. Removed lines keep the current-file line where the
/// deletion happened so callers can inspect the enclosing code.
export function parseUnifiedDiff(diff: string): DiffSummary {
  const state: ParseState = {
    files: new Set<string>(),
    added: [],
    removed: [],
    file: null,
    inHunk: false,
    nextLine: 0,
  };
  for (const rawLine of diff.split("\n")) {
    const raw = rawLine.replace(/\r$/u, "");
    if (raw.startsWith(DIFF_GIT_PREFIX)) {
      applyDiffGit(state, raw);
      continue;
    }
    if (applyHunkLine(state, raw)) {
      continue;
    }
    applyHeader(state, raw);
  }
  return {
    files: [...state.files].filter((path) => path.length > 0),
    added: state.added,
    removed: state.removed,
  };
}
/// Returns the merge base of `base` and HEAD, or null when it cannot be found.
export function mergeBase(root: string, base: string): string | null {
  try {
    const output = runGit(root, ["merge-base", base, "HEAD"]).trim();
    return output.length > 0 ? output : null;
  } catch {
    return null;
  }
}

export function revParse(root: string, revision: string): string | null {
  try {
    const output = runGit(root, ["rev-parse", "--verify", `${revision}^{commit}`]).trim();
    return output.length > 0 ? output : null;
  } catch {
    return null;
  }
}

function untrackedLines(root: string): AddedLine[] {
  const listed = runGit(root, ["ls-files", "--others", "--exclude-standard", "-z"]);
  const added: AddedLine[] = [];
  for (const file of listed.split("\0")) {
    if (file.length === 0) {
      continue;
    }
    let text: string;
    try {
      text = readFileSync(join(root, file), "utf8");
    } catch {
      continue;
    }
    if (text.includes("\0")) {
      continue;
    }
    text.split("\n").forEach((line, index) => {
      added.push({ file, line: index + 1, text: line });
    });
  }
  return added;
}

/// Diffs `base` against HEAD, or HEAD against the working tree when `base` is
/// null, and includes untracked files in the working-tree case.
export function collectDiff(root: string, base: string | null): DiffSummary {
  const hasHead = revParse(root, "HEAD") !== null;
  const range = base === null ? ["HEAD"] : [base, "HEAD"];
  const summary =
    base === null && !hasHead
      ? { files: [], added: [], removed: [] }
      : parseUnifiedDiff(
          runGit(root, [
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--unified=0",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            ...range,
          ]),
        );
  if (base !== null) {
    return summary;
  }
  const extra = untrackedLines(root);
  const files = new Set(summary.files);
  for (const line of extra) {
    files.add(line.file);
  }
  return { files: [...files], added: [...summary.added, ...extra], removed: summary.removed };
}

/// Resolves the base revision from an explicit argument or PR_BASE_SHA and
/// returns the diff against HEAD.
export function collectPullRequestDiff(
  root: string,
  base: string | undefined,
): { readonly summary: DiffSummary; readonly base: string | null } {
  if (base === undefined || base.trim().length === 0) {
    return { summary: collectDiff(root, null), base: null };
  }
  const resolved = revParse(root, base.trim());
  if (resolved === null) {
    throw new Error(`base commit ${base} is not available in this clone; fetch it before checking`);
  }
  const anchor = mergeBase(root, resolved) ?? resolved;
  return { summary: collectDiff(root, anchor), base: anchor };
}

/// Groups added lines by file.
export function linesByFile(summary: DiffSummary): Map<string, AddedLine[]> {
  return groupLines(summary.added);
}

/// Groups added and removed line positions by file so deletion-only edits
/// still identify the code they touch.
export function changedLinesByFile(summary: DiffSummary): Map<string, AddedLine[]> {
  return groupLines([...summary.added, ...summary.removed]);
}

function groupLines(lines: readonly AddedLine[]): Map<string, AddedLine[]> {
  const grouped = new Map<string, AddedLine[]>();
  for (const line of lines) {
    const bucket = grouped.get(line.file);
    if (bucket === undefined) {
      grouped.set(line.file, [line]);
    } else {
      bucket.push(line);
    }
  }
  return grouped;
}

/// Lists tracked files under a path prefix.
export function trackedFiles(root: string, prefix: string): string[] {
  return runGit(root, ["ls-files", "-z", "--", prefix])
    .split("\0")
    .filter((file) => file.length > 0);
}

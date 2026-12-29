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
}

const DIFF_GIT = /^diff --git a\/(.+) b\/(.+)$/;
const NEW_FILE = "+++ b/";
const OLD_FILE = "--- a/";
const HUNK = /^@@ -\d+(?:,\d+)? \+(\d+)(?:,\d+)? @@/;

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

/// Collects the changed file names and added lines from a `git diff -U0` body.
export function parseUnifiedDiff(diff: string): DiffSummary {
  const files = new Set<string>();
  const added: AddedLine[] = [];
  let file: string | null = null;
  let nextLine = 0;
  for (const rawLine of diff.split("\n")) {
    const raw = rawLine.endsWith("\r") ? rawLine.slice(0, -1) : rawLine;
    const header = DIFF_GIT.exec(raw);
    if (header !== null) {
      files.add(header[1] ?? "");
      files.add(header[2] ?? "");
      file = null;
      continue;
    }
    if (raw.startsWith(NEW_FILE)) {
      file = stripTimestamp(raw.slice(NEW_FILE.length));
      files.add(file);
      continue;
    }
    if (raw.startsWith(OLD_FILE)) {
      files.add(stripTimestamp(raw.slice(OLD_FILE.length)));
      continue;
    }
    const hunk = HUNK.exec(raw);
    if (hunk !== null) {
      nextLine = Number(hunk[1] ?? "0");
      continue;
    }
    if (file === null || raw.startsWith("\\")) {
      continue;
    }
    if (raw.startsWith("+")) {
      added.push({ file, line: nextLine, text: raw.slice(1) });
      nextLine += 1;
    } else if (raw.startsWith(" ")) {
      nextLine += 1;
    }
  }
  return { files: [...files].filter((path) => path.length > 0), added };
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
      ? { files: [], added: [] }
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
  return { files: [...files], added: [...summary.added, ...extra] };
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
  const grouped = new Map<string, AddedLine[]>();
  for (const line of summary.added) {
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

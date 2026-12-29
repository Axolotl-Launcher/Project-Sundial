// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

// Requires a `## Dependency change` section in the pull request body when the
// diff touches dependency manifests or adds deprecated allowances and patches.

import { readFileSync } from "node:fs";
import { basename, resolve } from "node:path";
import { collectPullRequestDiff, type AddedLine } from "./diff-lines.ts";
import { stripHtmlComments } from "./check-pr-standard.ts";

export const DEPENDENCY_FILES = [
  "Cargo.toml",
  "Cargo.lock",
  "package.json",
  "pnpm-lock.yaml",
] as const;

const SECTION_HEADING = /^##\s+Dependency\s+change\s*$/i;
const NEXT_HEADING = /^##\s+/;
const ALLOW_DEPRECATED = /#\[\s*allow\s*\(\s*deprecated\s*\)\s*\]/;
const PATCH_OVERRIDE = /\[patch\./;
const PATCH_EXTENSION = ".patch";
const NODE_ARGUMENT_OFFSET = 2;

export interface DependencyInput {
  readonly body: string;
  readonly files: readonly string[];
  readonly added: readonly AddedLine[];
}

export interface DependencyReport {
  readonly problems: readonly string[];
  readonly dependencyFiles: readonly string[];
  readonly patchFiles: readonly string[];
  readonly allowDeprecated: boolean;
  readonly patchOverrides: boolean;
}

/// Returns the comment-free text of the `## Dependency change` section, or
/// null when the heading is absent.
export function dependencySection(body: string): string | null {
  const lines = stripHtmlComments(body).split("\n");
  const start = lines.findIndex((line) => SECTION_HEADING.test(line.trim()));
  if (start < 0) {
    return null;
  }
  const collected: string[] = [];
  for (const line of lines.slice(start + 1)) {
    if (NEXT_HEADING.test(line)) {
      break;
    }
    collected.push(line);
  }
  return collected.join("\n").trim();
}

const PLACEHOLDER_REASON =
  /^(?:<[^>]+>|todo|tbd|n\/a|placeholder|x|none|updated?|bumped?|changed?|reviewed?)\.?$/i;
const MIN_REASON_LENGTH = 12;
const MIN_REASON_WORDS = 3;
const NOT_FOUND = -1;

function isSubstantive(text: string): boolean {
  const trimmed = text.trim().replace(/^[`'"]+|[`'"]+$/g, "").trim();
  if (
    trimmed.length < MIN_REASON_LENGTH ||
    PLACEHOLDER_REASON.test(trimmed) ||
    /<[^>]+>/.test(trimmed)
  ) {
    return false;
  }
  const words = trimmed
    .split(/\s+/u)
    .map((word) => word.replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu, ""))
    .filter((word) => word.length > 0);
  return words.length >= MIN_REASON_WORDS;
}

function sectionEntries(section: string): string[] {
  const entries: string[] = [];
  let current: string[] = [];
  const flush = (): void => {
    if (current.length > 0) {
      entries.push(current.join(" ").trim());
      current = [];
    }
  };
  for (const line of section.split("\n")) {
    const trimmed = line.trim();
    if (trimmed.length === 0) {
      flush();
    } else if (/^(?:[-*+]\s+|(?:Evaluation|Reason)\s*:)/i.test(trimmed)) {
      flush();
      current.push(trimmed.replace(/^[-*+]\s+/, ""));
    } else {
      current.push(trimmed);
    }
  }
  flush();
  return entries;
}

function keywordIndex(entry: string, keyword: string): number {
  const lower = entry.toLowerCase();
  const target = keyword.toLowerCase();
  let from = 0;
  for (;;) {
    const index = lower.indexOf(target, from);
    if (index < 0) {
      return NOT_FOUND;
    }
    const before = index === 0 ? "" : (lower[index - 1] ?? "");
    const after = lower[index + target.length] ?? "";
    if (!/[a-z0-9_]/.test(before) && !/[a-z0-9_]/.test(after)) {
      return index;
    }
    from = index + 1;
  }
}

function evaluationReason(section: string | null): string | null {
  if (section === null) {
    return null;
  }
  for (const entry of sectionEntries(section)) {
    const match = /^Evaluation\s*:\s*(.+)$/i.exec(entry);
    if (match !== null && isSubstantive(match[1] ?? "")) {
      return match[1] ?? null;
    }
  }
  return null;
}

function explains(section: string | null, keyword: string): boolean {
  if (section === null) {
    return false;
  }
  for (const entry of sectionEntries(section)) {
    const index = keywordIndex(entry, keyword);
    if (index < 0) {
      continue;
    }
    const rest = entry.slice(index + keyword.length);
    const reason = /^[^:：—–-]*[:：—–-]\s*(.+)$/u.exec(rest);
    if (reason !== null && isSubstantive(reason[1] ?? "")) {
      return true;
    }
  }
  return false;
}

/// Runs the dependency change gate over a pull request body and diff summary.
export function checkDependencyChange(input: DependencyInput): DependencyReport {
  const problems: string[] = [];
  const dependencyFiles = input.files.filter((file) =>
    (DEPENDENCY_FILES as readonly string[]).includes(basename(file)),
  );
  const patchFiles = input.files.filter((file) => file.endsWith(PATCH_EXTENSION));
  const allowDeprecated = input.added.some((line) => ALLOW_DEPRECATED.test(line.text));
  const patchOverrides = input.added.some((line) => PATCH_OVERRIDE.test(line.text));
  const section = dependencySection(input.body);
  if (dependencyFiles.length > 0 && evaluationReason(section) === null) {
    problems.push(
      `this PR changes ${dependencyFiles.join(", ")}; add an \`Evaluation: <conclusion>\` entry with the dependency evaluation conclusion in the \`## Dependency change\` section`,
    );
  }
  if (allowDeprecated && !explains(section, "allow(deprecated)")) {
    problems.push(
      "this PR adds `#[allow(deprecated)]`; add a `- allow(deprecated): <reason>` entry to the `## Dependency change` section",
    );
  }
  if ((patchOverrides || patchFiles.length > 0) && !explains(section, "patch")) {
    problems.push(
      "this PR adds a `[patch.` override or a `*.patch` file; add a `- patch: <reason>` entry to the `## Dependency change` section",
    );
  }
  return { problems, dependencyFiles, patchFiles, allowDeprecated, patchOverrides };
}

interface Options {
  readonly body: string;
  readonly base: string | undefined;
  readonly root: string;
}

function parseArgs(argv: readonly string[]): Options {
  let body = process.env.PR_BODY ?? "";
  let base: string | undefined = process.env.PR_BASE_SHA;
  let root = resolve(import.meta.dirname, "..");
  for (let index = 0; index < argv.length; index += 1) {
    const arg = argv[index] ?? "";
    if (arg === "--body") {
      body = argv[index + 1] ?? "";
      index += 1;
    } else if (arg === "--body-file") {
      body = readFileSync(argv[index + 1] ?? "", "utf8");
      index += 1;
    } else if (arg === "--base") {
      base = argv[index + 1];
      index += 1;
    } else if (arg === "--root") {
      root = argv[index + 1] ?? root;
      index += 1;
    }
  }
  return { body, base, root };
}

function main(): number {
  try {
    const options = parseArgs(process.argv.slice(NODE_ARGUMENT_OFFSET));
    const { summary } = collectPullRequestDiff(options.root, options.base);
    const report = checkDependencyChange({
      body: options.body,
      files: summary.files,
      added: summary.added,
    });
    if (report.problems.length > 0) {
      console.error("Dependency change check failed:");
      for (const problem of report.problems) {
        console.error(`  ${problem}`);
      }
      return 1;
    }
    const touched = report.dependencyFiles.length + report.patchFiles.length;
    console.log(
      `Dependency change check passed: ${String(touched)} dependency or patch files, ${String(report.allowDeprecated ? 1 : 0)} deprecated allowances, ${String(report.patchOverrides ? 1 : 0)} patch overrides.`,
    );
    return 0;
  } catch (error) {
    console.error(error instanceof Error ? error.message : String(error));
    return 1;
  }
}

if (import.meta.main) {
  process.exit(main());
}

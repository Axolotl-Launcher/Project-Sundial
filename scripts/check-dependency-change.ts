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

function explains(section: string | null, keyword: string): boolean {
  if (section === null) {
    return false;
  }
  const lower = section.toLowerCase();
  const target = keyword.toLowerCase();
  const index = lower.indexOf(target);
  if (index < 0) {
    return false;
  }
  const rest = lower.slice(0, index) + lower.slice(index + target.length);
  return /[a-z0-9]/.test(rest);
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
  const empty = section === null || section.length === 0;
  if (dependencyFiles.length > 0 && empty) {
    problems.push(
      `this PR changes ${dependencyFiles.join(", ")}; add a \`## Dependency change\` section to the PR body with the evaluation conclusion`,
    );
  }
  if (allowDeprecated && !explains(section, "allow(deprecated)")) {
    problems.push(
      "this PR adds `#[allow(deprecated)]`; explain it in the `## Dependency change` section with the `allow(deprecated)` keyword and the reason",
    );
  }
  if ((patchOverrides || patchFiles.length > 0) && !explains(section, "patch")) {
    problems.push(
      "this PR adds a `[patch.` override or a `*.patch` file; explain it in the `## Dependency change` section with the `patch` keyword and the reason",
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

// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

// Validates Conventional Commit subjects for pull request titles, pull request
// commit ranges and main push ranges.
//
// Squash merges reuse the pull request title for multi-commit requests and the
// single commit title for one-commit requests. GitHub then appends ` (#N)` to
// the squash commit subject, so main push ranges accept that one suffix while
// pull request titles and branch commits do not. Merge commits are skipped:
// their generated `Merge ...` subjects do not describe authored changes.

import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const TYPES = [
  "feat",
  "fix",
  "docs",
  "refactor",
  "perf",
  "test",
  "build",
  "ci",
  "chore",
  "revert",
  "style",
] as const;
const CONVENTIONAL = /^([a-z]+)(?:\(([a-z0-9][a-z0-9._-]*)\))?(!)?: (\S(?:.*\S)?)$/u;
const SQUASH_SUFFIX = /^(.*) \(#\d+\)$/u;
const NON_ASCII = /[^ -~]/u;
const TRAILING_PUNCTUATION = /[.!?,;:]$/u;
const MAX_OUTPUT = 67_108_864;
const NODE_ARGUMENT_OFFSET = 2;
const TITLE_ARGUMENTS = 2;
const RANGE_ARGUMENTS = 3;
const COMMIT_FIELDS = 2;

interface CommitSubject {
  readonly sha: string;
  readonly subject: string;
}

function git(args: readonly string[]): string {
  return execFileSync("git", args, {
    encoding: "utf8",
    maxBuffer: MAX_OUTPUT,
  });
}

function subjectProblem(subject: string, allowSquashSuffix: boolean): string | undefined {
  let candidate = subject;
  if (allowSquashSuffix) {
    const match = SQUASH_SUFFIX.exec(subject);
    if (match?.[1] !== undefined) candidate = match[1];
  }
  if (SQUASH_SUFFIX.test(candidate)) {
    return "must end with at most one GitHub squash-merge suffix ` (#N)`";
  }
  if (NON_ASCII.test(candidate)) {
    return "must be written in English (printable ASCII only)";
  }
  const match = CONVENTIONAL.exec(candidate);
  if (match?.[1] === undefined) {
    return `must match \`type(scope): description\` with one of: ${TYPES.join(", ")}`;
  }
  if (!(TYPES as readonly string[]).includes(match[1])) {
    return `unsupported type \`${match[1]}\`; use one of: ${TYPES.join(", ")}`;
  }
  if (TRAILING_PUNCTUATION.test(candidate)) {
    return "must not end with trailing punctuation";
  }
  return undefined;
}

function commitSubjects(base: string, head: string): CommitSubject[] {
  // %s trims trailing control characters before they can be validated.
  const output = git([
    "log", "--reverse", "--no-merges", "--no-show-signature", "-z",
    "--format=%h%x00%B", `${base}..${head}`, "--",
  ]);
  const fields = output.split("\0");
  if (fields.pop() !== "" || fields.length % COMMIT_FIELDS !== 0) {
    throw new Error("Unexpected git log record");
  }
  const commits: CommitSubject[] = [];
  for (let index = 0; index < fields.length; index += COMMIT_FIELDS) {
    const sha = fields[index];
    const message = fields[index + 1];
    if (sha === undefined || !/^[0-9a-f]+$/u.test(sha) || message === undefined) {
      throw new Error("Unexpected git log record");
    }
    commits.push({ sha, subject: message.split("\n", 1)[0] ?? "" });
  }
  return commits;
}

function checkMessageFile(path: string): number {
  if (existsSync(git(["rev-parse", "--git-path", "MERGE_HEAD"]).trimEnd())) return 0;
  const message = readFileSync(path, "utf8");
  const cleaned = execFileSync("git", ["stripspace", "--strip-comments"], {
    input: message, encoding: "utf8",
  });
  const subject = cleaned.split("\n", 1)[0] ?? "";
  if (subject === "") return 0;
  const problem = subjectProblem(subject, false);
  if (problem === undefined) return 0;
  console.error(`Commit subject ${problem}\nExample: fix(scope): Correct the behavior`);
  return 1;
}

function checkTitle(title: string): number {
  const problem = subjectProblem(title, false);
  if (problem === undefined) {
    console.log("The pull request title uses a Conventional Commit subject.");
    return 0;
  }
  console.error("Pull request titles must use a Conventional Commit subject.");
  console.error(`  ${title} — ${problem}`);
  console.error("Example: feat(scope): Add the change");
  return 1;
}

function checkRange(base: string, head: string, allowSquashSuffix: boolean): number {
  let commits: readonly CommitSubject[];
  try {
    commits = commitSubjects(base, head);
  } catch (error) {
    console.error(
      `Unable to read commits in ${base}..${head}: ${error instanceof Error ? error.message : String(error)}`,
    );
    return 1;
  }

  const findings = commits.flatMap((commit) => {
    const problem = subjectProblem(commit.subject, allowSquashSuffix);
    return problem === undefined ? [] : [{ commit, problem }];
  });
  if (findings.length === 0) {
    console.log(`All non-merge commit subjects in ${base}..${head} use Conventional Commit format.`);
    return 0;
  }

  console.error("Commit subjects must use Conventional Commit format.");
  console.error("Merge commits are skipped; squash commits on main may end with ` (#N)`.\n");
  for (const { commit, problem } of findings) {
    console.error(`  ${commit.sha} ${commit.subject} — ${problem}`);
  }
  console.error("\nOn your pull request branch:");
  console.error("  Reword the latest commit with git commit --amend");
  console.error(`  For earlier commits, run git rebase -i ${base}`);
  console.error("  Push the rewritten branch with git push --force-with-lease");
  return 1;
}

function main(argv: readonly string[]): number {
  const [argument, first, second] = argv;
  if (argument === "--message-file" && first !== undefined && argv.length === TITLE_ARGUMENTS) {
    return checkMessageFile(first);
  }
  if (argument === "--title" && first !== undefined && argv.length === TITLE_ARGUMENTS) {
    return checkTitle(first);
  }
  if (argument === "--range" && first !== undefined && second !== undefined && argv.length === RANGE_ARGUMENTS) {
    return checkRange(first, second, false);
  }
  if (argument === "--main-range" && first !== undefined && second !== undefined && argv.length === RANGE_ARGUMENTS) {
    return checkRange(first, second, true);
  }
  if (argument === "--supports") {
    return first === "title" || first === "range" || first === "main-range" ? 0 : 1;
  }

  console.error(
    "usage: check-commit-subject.ts --title <title> | --message-file <path> | " +
    "--range <base> <head> | --main-range <base> <head>",
  );
  return 1;
}

function isDirectInvocation(path: string | undefined): boolean {
  if (path === undefined) return false;
  try {
    return pathToFileURL(resolve(path)).href === import.meta.url;
  } catch {
    return false;
  }
}

if (isDirectInvocation(process.argv[1])) {
  process.exitCode = main(process.argv.slice(NODE_ARGUMENT_OFFSET));
}

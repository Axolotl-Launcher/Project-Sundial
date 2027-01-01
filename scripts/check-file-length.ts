// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only


import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";

export const MAX_LINES = 500;

const FIRST_FILE_ARGUMENT = 2;

const CODE_EXTENSIONS = [
  ".rs",
  ".ts",
  ".tsx",
  ".js",
  ".jsx",
  ".mjs",
  ".cjs",
] as const;

const ROOT_OUTPUT_DIRECTORY = /^(?:target|dist)\//;
const GENERATED_DIRECTORY = /(?:^|\/)(?:node_modules|\.turbo|\.git)\//;

export function trackedFiles(): string[] {
  const output = execFileSync("git", ["ls-files"], { encoding: "utf8" });
  return output.split("\n").filter((line) => line.length > 0);
}

export function isCodeFile(file: string): boolean {
  const path = file.replaceAll("\\", "/");
  if (ROOT_OUTPUT_DIRECTORY.test(path) || GENERATED_DIRECTORY.test(path)) {
    return false;
  }
  return CODE_EXTENSIONS.some((extension) => path.endsWith(extension));
}

export function countLines(text: string): number {
  if (text === "") {
    return 0;
  }
  const newlines = text.split("\n").length - 1;
  return text.endsWith("\n") ? newlines : newlines + 1;
}

export interface OversizedFile {
  readonly file: string;
  readonly lines: number;
}

export function oversizedFiles(files: readonly string[]): OversizedFile[] {
  return files
    .filter(isCodeFile)
    .map((file) => ({ file, lines: countLines(readFileSync(file, "utf8")) }))
    .filter(({ lines }) => lines > MAX_LINES)
    .sort((left, right) => right.lines - left.lines);
}

function main(files: readonly string[]): number {
  const targets = files.length === 0 ? trackedFiles() : files;
  const offenders = oversizedFiles(targets);

  if (offenders.length === 0) {
    return 0;
  }

  console.error(
    `Code files must stay at or below ${String(MAX_LINES)} lines; split by role:`,
  );
  for (const { file, lines } of offenders) {
    console.error(`  ${file}: ${String(lines)} lines`);
  }
  return 1;
}

if (import.meta.main) {
  process.exit(main(process.argv.slice(FIRST_FILE_ARGUMENT)));
}

// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only


import { execFileSync } from "node:child_process";

const FORBIDDEN_EXTENSIONS = [".js", ".mjs", ".cjs", ".jsx"] as const;

const IGNORED_PATH_SEGMENTS = [
  "node_modules/",
  "target/",
  "dist/",
  ".turbo/",
] as const;

const ALLOWED_FILES = ["eslint.config.js"] as const;

function trackedFiles(): string[] {
  const output = execFileSync("git", ["ls-files"], { encoding: "utf8" });
  return output.split("\n").filter((line) => line.length > 0);
}

function isForbidden(file: string): boolean {
  if (ALLOWED_FILES.includes(file as (typeof ALLOWED_FILES)[number])) {
    return false;
  }
  const ignored = IGNORED_PATH_SEGMENTS.some((segment) => file.includes(segment));
  if (ignored) {
    return false;
  }
  return FORBIDDEN_EXTENSIONS.some((extension) => file.endsWith(extension));
}

function main(): number {
  const offenders = trackedFiles().filter(isForbidden);

  if (offenders.length === 0) {
    return 0;
  }

  console.error(
    "JavaScript files are not allowed; write TypeScript and let Node strip the types:",
  );
  for (const file of offenders) {
    console.error(`  ${file}`);
  }
  return 1;
}

process.exit(main());

// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { checkDevelopmentStandard, type StandardReport } from "./check-development-standard.ts";

export function check(files: Record<string, string>): StandardReport {
  const root = mkdtempSync(join(tmpdir(), "development-standard-"));
  try {
    for (const [path, content] of Object.entries(files)) {
      const target = join(root, path);
      mkdirSync(dirname(target), { recursive: true });
      writeFileSync(target, content);
    }
    return checkDevelopmentStandard(root);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}

export function hasProblem(report: StandardReport, text: string): boolean {
  return report.problems.some((problem) => problem.includes(text));
}

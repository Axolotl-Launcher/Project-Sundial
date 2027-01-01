// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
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

export const EXTRA_CHECKLISTS = [
  "## Failure boundary tests checklist",
  "- [ ] Turn every problem met during development into a boundary test in the same change, or into a tracked fix with an owner, priority, and trigger condition.",
  "- [ ] Reproduce the failing boundary in the test, including a re-entrant update inside an active lease, with a negative case that fails before the fix and a positive case for the allowed path.",
  "- [ ] Cover the whole failure class with one shared guard, policy test, or lint instead of only the observed call site.",
  "- [ ] Record a deferred remediation with its identifier, priority, trigger condition, and owning follow-up, and never leave it as an unrecorded known risk.",
  "- [ ] Keep the evidence of a problem that did not reproduce so it is not re-investigated from scratch.",
  "## Yoda conditions checklist",
  "- [ ] Keep the variable or computed expression on the left and the constant on the right, never a Yoda condition.",
  "- [ ] Keep range checks in natural order with range.contains.",
  "- [ ] Enable the ESLint yoda rule at error level.",
  "- [ ] Avoid a Yoda condition: keep a constant pattern off the left of if let.",
  "- [ ] Cover a comparison guard with a positive and a negative case.",
  "## Language and runtime pitfalls checklist",
  "- [ ] Use checked arithmetic and TryFrom instead of narrowing casts.",
  "- [ ] Slice text on char boundaries and bound recursion.",
  "- [ ] Measure deadlines with a monotonic clock and compare scripts with eqeqeq.",
  "- [ ] Never compare floats with equality or call a listener while holding a guard.",
  "- [ ] Bound regular expressions over external input.",
  "## Database and operating-system pitfalls checklist",
  "- [ ] Build SQL only from constant statements and bound parameters.",
  "- [ ] Run multi-statement writes in one transaction and set connection settings.",
  "- [ ] Upsert with ON CONFLICT instead of INSERT OR REPLACE when identity matters.",
  "- [ ] Reject reserved device names and keep atomic replaces on one volume.",
  "- [ ] Spawn processes with an argument vector and validate environment values.",
  "## Submodule and vendored licences checklist",
  "- [ ] Cover every submodule and vendored directory in REUSE.toml with the upstream copyright and SPDX-License-Identifier, or a per-file SPDX header.",
  "- [ ] Add the licence text to LICENSES and allow it in deny.toml.",
  "- [ ] Allow exactly the submodule path in the forbid-new-submodules exclude pattern.",
  "- [ ] Run pnpm reuse with the submodule populated and empty, and run pnpm submodules:check.",
  "- [ ] Record the upstream licence and vendoring reason in the Dependency change section.",
];
export const REQUIRED_VOCABULARY =
  "performance mode|balanced mode|mode-aware API|motion preference|reduced and standard|boundary test|failure class|deferred remediation|trigger condition|known risk|Yoda condition|variable or computed expression|range.contains|TryFrom|char boundaries|monotonic clock|eqeqeq|bound parameters|ON CONFLICT|reserved device name|argument vector|submodule|REUSE.toml|SPDX-License-Identifier|forbid-new-submodules|pnpm submodules:check|upstream licence";
export const CHECKLIST_NAMES = [
  "Lifecycle",
  "Observability",
  "Residency",
  "Dependency change",
  "Cancellation safety",
  "Error handling",
  "Removal",
  "Persistence and migration",
  "Settings and schema",
  "Security boundary",
  "Tests and reproduction",
  "Delivery and review",
  "Code comments and tests",
  "Feature flag and compatibility branch",
  "Hot-path performance",
  "UI consistency",
  "Cache and disk I/O",
  "Unsafe memory",
  "Platform and shared layer",
  "Performance and motion modes",
  "Failure boundary tests",
  "Yoda conditions",
  "Language and runtime pitfalls",
  "Database and operating-system pitfalls",
  "Submodule and vendored licences",
] as const;

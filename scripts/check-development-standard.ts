// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only
// Enforces the repository-wide development standard document, its PR template
// gates, and the links that make the standard discoverable.
import { readFileSync } from "node:fs";
import { join, resolve } from "node:path";

export const STANDARD_PATH = ".agents/docs/development-standard.md";
export const PR_TEMPLATE_PATH = ".github/PULL_REQUEST_TEMPLATE.md";
export const AGENTS_PATH = "AGENTS.md";
export const LIFECYCLE_PATH = ".agents/docs/lifecycle.md";

const LIFECYCLE_HEADING = "## Lifecycle checklist";
const OBSERVABILITY_HEADING = "## Observability checklist";
const RESIDENCY_HEADING = "## Residency checklist";
const DEPENDENCY_HEADING = "## Dependency change checklist";
const MIN_ITEMS_PER_SECTION = 5;
const MIN_TEMPLATE_GATES = 4;
const CHECKED_ITEM = /^- \[[xX]\] /;
const STANDARD_LINK = /\]\([^)]*development-standard\.md\)/;
const REQUIRED_TERMS = [
  "config/lifecycle.toml",
  "startup",
  "run",
  "cancel",
  "shutdown",
  "terminal",
  "config/parameters.toml",
  "higher-level event",
  "shutdown broadcast",
  "TraceContext",
  "operation_span",
  "event_span",
  "OperationGuard",
  "instrument_result",
  "Metrics",
  "HookRegistry",
  "metric",
  "log_modules",
  "caused_by",
  "Secret",
  "UrlSummary",
  "redact",
  "trace_id",
  "residency",
  "on-demand",
  "must not stay resident",
  "lib-style",
  "lightweight",
  "idle",
  "transient",
  "non-resident",
  "dependency change",
  "changelog",
  "deprecated",
  "compatibility shim",
  "upstream",
  "N/A",
  "workspace.dependencies",
  "pnpm-workspace.yaml",
  "deny.toml",
] as const;

export interface StandardReport {
  readonly problems: readonly string[];
  readonly checklistItems: number;
  readonly templateGates: number;
}

function read(root: string, path: string, problems: string[]): string | undefined {
  try {
    return readFileSync(join(root, path), "utf8");
  } catch {
    problems.push(`${path}: file is missing or unreadable`);
    return undefined;
  }
}

function sectionBody(text: string, heading: string): string | undefined {
  const start = text.indexOf(heading);
  if (start < 0) {
    return undefined;
  }
  const afterHeading = text.slice(start + heading.length);
  const nextHeading = afterHeading.indexOf("\n## ");
  return nextHeading < 0 ? afterHeading : afterHeading.slice(0, nextHeading);
}

function isChecklistItem(line: string): boolean {
  return line.startsWith("- [ ] ");
}

function checkSection(text: string, heading: string, problems: string[]): number {
  const body = sectionBody(text, heading);
  if (body === undefined) {
    problems.push(`${STANDARD_PATH}: missing \`${heading}\``);
    return 0;
  }
  const lines = body.split("\n");
  const items = lines.filter(isChecklistItem);
  for (const line of lines.filter((candidate) => CHECKED_ITEM.test(candidate))) {
    problems.push(`${STANDARD_PATH}: keep template items unchecked: ${line.trim()}`);
  }
  if (items.length < MIN_ITEMS_PER_SECTION) {
    problems.push(
      `${STANDARD_PATH}: \`${heading}\` needs at least ${String(MIN_ITEMS_PER_SECTION)} \`- [ ]\` items, found ${String(items.length)}`,
    );
  }
  return items.length;
}

function checkStandardDocument(root: string, problems: string[]): number {
  const text = read(root, STANDARD_PATH, problems);
  if (text === undefined) {
    return 0;
  }
  for (const term of REQUIRED_TERMS) {
    if (!text.includes(term)) {
      problems.push(`${STANDARD_PATH}: missing required term \`${term}\``);
    }
  }
  return checkSection(text, LIFECYCLE_HEADING, problems)
    + checkSection(text, OBSERVABILITY_HEADING, problems)
    + checkSection(text, RESIDENCY_HEADING, problems)
    + checkSection(text, DEPENDENCY_HEADING, problems);
}

function checkTemplate(root: string, problems: string[]): number {
  const text = read(root, PR_TEMPLATE_PATH, problems);
  if (text === undefined) {
    return 0;
  }
  const gates = text
    .split("\n")
    .filter((line) => line.startsWith("- [ ] ") && line.includes("development-standard.md"));
  if (gates.length < MIN_TEMPLATE_GATES) {
    problems.push(
      `${PR_TEMPLATE_PATH}: expected at least ${String(MIN_TEMPLATE_GATES)} unchecked development-standard gates, found ${String(gates.length)}`,
    );
  }
  for (const keyword of ["lifecycle", "observability", "residency", "dependency"]) {
    if (!gates.some((gate) => gate.toLowerCase().includes(keyword))) {
      problems.push(`${PR_TEMPLATE_PATH}: no development-standard gate mentions ${keyword}`);
    }
  }
  return gates.length;
}

function checkLink(root: string, path: string, problems: string[]): void {
  const text = read(root, path, problems);
  if (text !== undefined && !STANDARD_LINK.test(text)) {
    problems.push(`${path}: missing link to ${STANDARD_PATH}`);
  }
}

export function checkDevelopmentStandard(root: string): StandardReport {
  const problems: string[] = [];
  const checklistItems = checkStandardDocument(root, problems);
  const templateGates = checkTemplate(root, problems);
  checkLink(root, AGENTS_PATH, problems);
  checkLink(root, LIFECYCLE_PATH, problems);
  return { problems, checklistItems, templateGates };
}

function main(): number {
  const root = resolve(import.meta.dirname, "..");
  const report = checkDevelopmentStandard(root);
  if (report.problems.length > 0) {
    console.error("Development standard check failed:");
    for (const problem of report.problems) {
      console.error(`  ${problem}`);
    }
    return 1;
  }
  console.log(
    `Development standard check passed: ${String(report.checklistItems)} checklist items, ${String(report.templateGates)} PR template gates.`,
  );
  return 0;
}

if (import.meta.main) {
  process.exit(main());
}

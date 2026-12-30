// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only
import { readFileSync } from "node:fs";
import { join, resolve } from "node:path";

export const STANDARD_PATH = ".agents/docs/development-standard.md";
export const PR_TEMPLATE_PATH = ".github/PULL_REQUEST_TEMPLATE.md";
export const AGENTS_PATH = "AGENTS.md";
export const LIFECYCLE_PATH = ".agents/docs/lifecycle.md";

const MIN_ITEMS_PER_SECTION = 5;
const GATE_REFERENCE = "development-standard.md";
const CHECKED_ITEM = /^- \[[xX]\] /;
const CHECKLIST_HEADING = /^##\s+(.+?)\s+checklist\s*$/;
const GATE_LINE =
  /^- \[([ xX])\] Confirmed every item in the (.+?) checklist of \.agents\/docs\/development-standard\.md, or explained non-applicability in this PR$/;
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
  "N/A: <reason>",
  "workspace.dependencies",
  "pnpm-workspace.yaml",
  "deny.toml",
  "cancellation safety",
  "error_kind",
  "schema version",
  "path traversal",
  "remove_when",
  "hot path",
  "cache cleanup",
  "disk I/O",
  "reusability",
  "reusable",
  "unsafe memory",
  "pointer",
  "memory leak",
  "overflow",
  "destructive",
  "whitelisted URL page",
  "destruction timer",
  "no comments",
  "program code",
  "positive and negative tests",
  "comment_policy.rs",
  "superseded",
  "unverified",
  "mutation verification",
  "seven items",
  "applied migrations",
  "migration test matrix",
  "skip_all",
  "attribute keys",
  "schema_version",
  "settings entry points",
  "remote SHA",
  "brand gate",
  "CJK",
  "Product Copy",
  "deep link",
  "never-open key",
  "parity test",
  "row record",
  "companion files",
  "content-addressed",
  "blocking task",
  "fail closed",
  "loaded OS shell module",
  "re-exports",
  "low-level platform dependencies",
  "shared layer",
  "shared foundation",
  "shared base",
  "like a class",
] as const;

export interface StandardReport {
  readonly problems: readonly string[];
  readonly checklists: number;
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

function checklistNames(text: string): string[] {
  const names: string[] = [];
  for (const line of text.split("\n")) {
    const match = CHECKLIST_HEADING.exec(line);
    if (match !== null) {
      names.push(match[1] ?? "");
    }
  }
  return names;
}

function sectionBody(text: string, name: string): string | undefined {
  const lines = text.split("\n");
  const headingIndex = lines.findIndex((line) => {
    const match = CHECKLIST_HEADING.exec(line);
    return match !== null && (match[1] ?? "") === name;
  });
  if (headingIndex < 0) {
    return undefined;
  }
  const body: string[] = [];
  for (const line of lines.slice(headingIndex + 1)) {
    if (line.startsWith("## ")) {
      break;
    }
    body.push(line);
  }
  return body.join("\n");
}

function isChecklistItem(line: string): boolean {
  return line.startsWith("- [ ] ");
}

function checkSection(name: string, body: string | undefined, problems: string[]): number {
  if (body === undefined) {
    problems.push(`${STANDARD_PATH}: missing \`## ${name} checklist\``);
    return 0;
  }
  const lines = body.split("\n");
  const items = lines.filter(isChecklistItem);
  for (const line of lines.filter((candidate) => CHECKED_ITEM.test(candidate))) {
    problems.push(`${STANDARD_PATH}: keep checklist items unchecked: ${line.trim()}`);
  }
  if (items.length < MIN_ITEMS_PER_SECTION) {
    problems.push(
      `${STANDARD_PATH}: \`## ${name} checklist\` needs at least ${String(MIN_ITEMS_PER_SECTION)} \`- [ ]\` items, found ${String(items.length)}`,
    );
  }
  return items.length;
}

function checkStandardDocument(
  root: string,
  problems: string[],
): { checklists: number; items: number; headings: string[] } {
  const text = read(root, STANDARD_PATH, problems);
  if (text === undefined) {
    return { checklists: 0, items: 0, headings: [] };
  }
  for (const term of REQUIRED_TERMS) {
    if (!text.includes(term)) {
      problems.push(`${STANDARD_PATH}: missing required term \`${term}\``);
    }
  }
  const headings = checklistNames(text);
  if (headings.length === 0) {
    problems.push(`${STANDARD_PATH}: no \`## ... checklist\` headings found`);
    return { checklists: 0, items: 0, headings };
  }
  let items = 0;
  for (const name of headings) {
    items += checkSection(name, sectionBody(text, name), problems);
  }
  return { checklists: headings.length, items, headings };
}

function checkTemplate(root: string, headings: readonly string[], problems: string[]): number {
  const text = read(root, PR_TEMPLATE_PATH, problems);
  if (text === undefined) {
    return 0;
  }
  const seen = new Set<string>();
  let count = 0;
  for (const line of text.split("\n")) {
    if (!line.startsWith("- [") || !line.includes(GATE_REFERENCE)) {
      continue;
    }
    const match = GATE_LINE.exec(line);
    if (match === null) {
      problems.push(
        `${PR_TEMPLATE_PATH}: unexpected development-standard gate format: ${line.trim()}`,
      );
      continue;
    }
    count += 1;
    const state = match[1] ?? "";
    const name = match[2] ?? "";
    if (state !== " ") {
      problems.push(`${PR_TEMPLATE_PATH}: gate for \`${name}\` checklist must stay unchecked`);
      continue;
    }
    if (seen.has(name)) {
      problems.push(`${PR_TEMPLATE_PATH}: duplicate gate for \`${name}\` checklist`);
      continue;
    }
    seen.add(name);
    if (!headings.includes(name)) {
      problems.push(`${PR_TEMPLATE_PATH}: extra gate for unknown checklist \`${name}\``);
    }
  }
  for (const name of headings) {
    if (!seen.has(name)) {
      problems.push(`${PR_TEMPLATE_PATH}: missing unchecked gate for \`${name}\` checklist`);
    }
  }
  return count;
}

function checkLink(root: string, path: string, problems: string[]): void {
  const text = read(root, path, problems);
  if (text !== undefined && !STANDARD_LINK.test(text)) {
    problems.push(`${path}: missing link to ${STANDARD_PATH}`);
  }
}

export function checkDevelopmentStandard(root: string): StandardReport {
  const problems: string[] = [];
  const standard = checkStandardDocument(root, problems);
  const templateGates = checkTemplate(root, standard.headings, problems);
  checkLink(root, AGENTS_PATH, problems);
  checkLink(root, LIFECYCLE_PATH, problems);
  return {
    problems,
    checklists: standard.checklists,
    checklistItems: standard.items,
    templateGates,
  };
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
    `Development standard check passed: ${String(report.checklists)} checklists, ${String(report.checklistItems)} checklist items, ${String(report.templateGates)} PR template gates.`,
  );
  return 0;
}

if (import.meta.main) {
  process.exit(main());
}

// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only
import { readFileSync, readdirSync } from "node:fs";
import { resolve } from "node:path";
import { parse } from "smol-toml";
const GITMODULES_PATH = ".gitmodules";
const REUSE_PATH = "REUSE.toml";
const PREK_PATH = "prek.toml";
const LICENSES_DIR = "LICENSES";
const HOOK_ID = "forbid-new-submodules";
const LICENSE_EXTENSION = ".txt";
const SUBMODULE_SECTION = /^\s*\[submodule\s+"(.+)"\]\s*$/u;
const ANY_SECTION = /^\s*\[/u;
const PATH_ENTRY = /^\s*path\s*=\s*(.+?)\s*$/u;
const MIN_QUOTED_LENGTH = 2;
const PROBE = "probe";
const NESTED_PROBE = "nested/probe";
const DOUBLE_STAR = "\u0000";
type Table = Record<string, unknown>;
export interface SubmoduleEntry {
  readonly name: string;
  readonly path: string | null;
}
export interface LicenceAnnotation {
  readonly paths: readonly string[];
  readonly licences: readonly string[];
  readonly copyrights: readonly string[];
}
export interface SubmoduleInput {
  readonly gitmodules: string;
  readonly reuse: string;
  readonly prek: string;
  readonly licences: readonly string[];
}
export interface SubmoduleReport {
  readonly problems: readonly string[];
  readonly submodules: number;
}
function asTable(value: unknown): Table | null {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    return null;
  }
  return Object.fromEntries(Object.entries(value));
}
function stringList(value: unknown): string[] {
  if (typeof value === "string") {
    return value.length > 0 ? [value] : [];
  }
  if (!Array.isArray(value)) {
    return [];
  }
  return value.filter((item): item is string => typeof item === "string" && item.length > 0);
}
function unquote(value: string): string {
  const quoted = value.length >= MIN_QUOTED_LENGTH
    && value.startsWith('"')
    && value.endsWith('"');
  return quoted ? value.slice(1, value.length - 1) : value;
}
export function parseGitmodules(text: string): SubmoduleEntry[] {
  const entries: SubmoduleEntry[] = [];
  let current: { name: string; path: string | null } | null = null;
  const flush = (): void => {
    if (current !== null) {
      entries.push({ name: current.name, path: current.path });
      current = null;
    }
  };
  for (const line of text.split(/\r?\n/u)) {
    const section = SUBMODULE_SECTION.exec(line);
    if (section !== null) {
      flush();
      current = { name: section[1] ?? "", path: null };
      continue;
    }
    if (ANY_SECTION.test(line)) {
      flush();
      continue;
    }
    const entry = PATH_ENTRY.exec(line);
    if (current !== null && entry !== null) {
      current.path = unquote(entry[1] ?? "");
    }
  }
  flush();
  return entries;
}
export function parseReuseAnnotations(text: string): LicenceAnnotation[] {
  const root = asTable(parse(text));
  if (root === null || !Array.isArray(root.annotations)) {
    return [];
  }
  const annotations: LicenceAnnotation[] = [];
  for (const raw of root.annotations) {
    const row = asTable(raw);
    if (row === null) {
      continue;
    }
    annotations.push({
      paths: stringList(row.path),
      licences: stringList(row["SPDX-License-Identifier"]),
      copyrights: stringList(row["SPDX-FileCopyrightText"]),
    });
  }
  return annotations;
}
export function submoduleAllowlist(text: string): string | null {
  const root = asTable(parse(text));
  if (root === null || !Array.isArray(root.repos)) {
    return null;
  }
  for (const rawRepo of root.repos) {
    const repo = asTable(rawRepo);
    if (repo === null || !Array.isArray(repo.hooks)) {
      continue;
    }
    for (const rawHook of repo.hooks) {
      const hook = asTable(rawHook);
      if (hook !== null && hook.id === HOOK_ID) {
        return typeof hook.exclude === "string" ? hook.exclude : null;
      }
    }
  }
  return null;
}
function escapeRegExp(text: string): string {
  return text.replace(/[.*+?^${}()|[\]\\]/gu, "\\$&");
}
function globSource(pattern: string): string {
  return escapeRegExp(pattern)
    .replaceAll("\\*\\*", DOUBLE_STAR)
    .replaceAll("\\*", "[^/]*")
    .replaceAll("\\?", "[^/]")
    .replaceAll(DOUBLE_STAR, ".*");
}
export function annotationCovers(entry: string, path: string): boolean {
  const normalized = entry.replace(/^\.\//u, "").replace(/\/+$/u, "");
  if (normalized === path) {
    return true;
  }
  const pattern = new RegExp(`^${globSource(normalized)}$`, "u");
  return pattern.test(`${path}/${PROBE}`) && pattern.test(`${path}/${NESTED_PROBE}`);
}
function checkAnnotation(
  path: string,
  annotations: readonly LicenceAnnotation[],
  licences: readonly string[],
  problems: string[],
): void {
  const covering = annotations.filter((annotation) =>
    annotation.paths.some((entry) => annotationCovers(entry, path)),
  );
  if (covering.length === 0) {
    problems.push(
      `${REUSE_PATH}: submodule \`${path}\` has no [[annotations]] entry covering it; add its upstream copyright and SPDX-License-Identifier`,
    );
    return;
  }
  const declared = covering.flatMap((annotation) => annotation.licences);
  const copyrighted = covering.some((annotation) => annotation.copyrights.length > 0);
  if (!copyrighted) {
    problems.push(`${REUSE_PATH}: submodule \`${path}\` annotation needs SPDX-FileCopyrightText`);
  }
  if (declared.length === 0) {
    problems.push(`${REUSE_PATH}: submodule \`${path}\` annotation needs SPDX-License-Identifier`);
    return;
  }
  for (const licence of new Set(declared)) {
    if (!licences.includes(`${licence}${LICENSE_EXTENSION}`)) {
      problems.push(
        `${LICENSES_DIR}/: submodule \`${path}\` declares ${licence} but LICENSES/${licence}${LICENSE_EXTENSION} is missing`,
      );
    }
  }
}
function allowsPath(exclude: string, path: string): boolean {
  try {
    return new RegExp(exclude, "u").test(path);
  } catch {
    return false;
  }
}
function checkAllowlist(path: string, exclude: string | null, problems: string[]): void {
  if (exclude === null) {
    problems.push(`${PREK_PATH}: the ${HOOK_ID} hook needs an exclude pattern for \`${path}\``);
    return;
  }
  const allowed = allowsPath(exclude, path);
  if (!allowed) {
    problems.push(`${PREK_PATH}: ${HOOK_ID} exclude \`${exclude}\` does not allow submodule \`${path}\``);
  }
}
export function checkSubmodules(input: SubmoduleInput): SubmoduleReport {
  const problems: string[] = [];
  const entries = parseGitmodules(input.gitmodules);
  const annotations = parseReuseAnnotations(input.reuse);
  const exclude = submoduleAllowlist(input.prek);
  const seen = new Set<string>();
  for (const entry of entries) {
    if (entry.path === null || entry.path.length === 0) {
      problems.push(`${GITMODULES_PATH}: submodule \`${entry.name}\` has no path`);
      continue;
    }
    if (seen.has(entry.path)) {
      continue;
    }
    seen.add(entry.path);
    checkAnnotation(entry.path, annotations, input.licences, problems);
    checkAllowlist(entry.path, exclude, problems);
  }
  return { problems, submodules: seen.size };
}
function readText(root: string, path: string, problems: string[]): string | null {
  try {
    return readFileSync(resolve(root, path), "utf8");
  } catch {
    problems.push(`${path}: file is missing or unreadable`);
    return null;
  }
}
function readLicences(root: string): string[] {
  try {
    return readdirSync(resolve(root, LICENSES_DIR));
  } catch {
    return [];
  }
}
function main(): number {
  const root = resolve(import.meta.dirname, "..");
  const problems: string[] = [];
  const gitmodules = readText(root, GITMODULES_PATH, problems);
  const reuse = readText(root, REUSE_PATH, problems);
  const prek = readText(root, PREK_PATH, problems);
  if (gitmodules === null || reuse === null || prek === null) {
    for (const problem of problems) {
      console.error(problem);
    }
    return 1;
  }
  const report = checkSubmodules({ gitmodules, reuse, prek, licences: readLicences(root) });
  if (report.problems.length > 0) {
    console.error("Submodule licence check failed:");
    for (const problem of report.problems) {
      console.error(`  ${problem}`);
    }
    return 1;
  }
  console.log(
    `Submodule licence check passed: ${String(report.submodules)} submodule(s) annotated in ${REUSE_PATH}.`,
  );
  return 0;
}
if (import.meta.main) {
  process.exit(main());
}

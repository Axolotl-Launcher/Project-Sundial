// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

// Enforces the parameter registry in config/parameters.toml.
//
// Every tunable constant in production Rust must be listed there, either as a
// [[parameter]] whose value matches the source or as an [[excluded]] false
// positive with a reason. Production code must also keep durations, semaphore
// limits, and http(s) URLs in named constants so they can be registered.

import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { parse } from "smol-toml";
import {
  PARAMETER_KINDS,
  classifyConstant,
  scanRust,
  type InlineLiteral,
  type ParameterKind,
  type RustConstant,
  type RustScan,
} from "./config-rust.ts";

export const REGISTRY_PATH = "config/parameters.toml";
const REGISTRY_VERSION = 1;
const EXCLUDED_SEGMENTS: ReadonlySet<string> = new Set([
  "tests",
  "vendor",
  "node_modules",
  "target",
  "dist",
  ".git",
]);
const TOP_LEVEL_KEYS = ["version", "parameter", "excluded"];
const PARAMETER_KEYS = ["name", "owner", "kind", "value", "summary"];
const EXCLUDED_KEYS = ["name", "owner", "reason"];
const TEST_MODULE_FILE = "tests.rs";
const NON_EMPTY = /^\S(?:[^\r\n]*\S)?$/;
const EMPTY_REGISTRY: Registry = { parameters: [], exclusions: [] };

type Table = Record<string, unknown>;

export interface RegistryParameter {
  readonly name: string;
  readonly owner: string;
  readonly kind: ParameterKind;
  readonly value: string;
  readonly summary: string;
}

export interface RegistryExclusion {
  readonly name: string;
  readonly owner: string;
  readonly reason: string;
}

export interface Registry {
  readonly parameters: RegistryParameter[];
  readonly exclusions: RegistryExclusion[];
}

export interface RepositoryReport {
  readonly problems: string[];
  readonly parameters: number;
  readonly exclusions: number;
}

/// Production Rust is tracked, not under a test or vendor directory, and not a
/// `tests.rs` module declared with `#[cfg(test)]`.
export function isProductionRust(file: string): boolean {
  const path = file.replaceAll("\\", "/");
  if (!path.endsWith(".rs")) {
    return false;
  }
  const segments = path.split("/");
  if (segments.some((segment) => EXCLUDED_SEGMENTS.has(segment))) {
    return false;
  }
  return segments.pop() !== TEST_MODULE_FILE;
}

export function trackedRustFiles(root: string): string[] {
  const output = execFileSync("git", ["ls-files", "-z"], { cwd: root, encoding: "utf8" });
  return output.split("\0").filter((file) => file.length > 0 && isProductionRust(file));
}

export function scanFiles(root: string, files: readonly string[]): RustScan[] {
  return files.map((file) => scanRust(file, readFileSync(join(root, file), "utf8")));
}

function asTable(value: unknown): Table | null {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    return null;
  }
  return Object.fromEntries(Object.entries(value));
}

function asString(row: Table, key: string): string | null {
  const value = row[key];
  return typeof value === "string" && NON_EMPTY.test(value) ? value : null;
}

function checkKeys(row: Table, allowed: readonly string[], label: string, problems: string[]): void {
  for (const key of Object.keys(row)) {
    if (!allowed.includes(key)) {
      problems.push(`${REGISTRY_PATH}: ${label} has unknown field \`${key}\``);
    }
  }
}

function asKind(value: string): ParameterKind | null {
  return PARAMETER_KINDS.find((kind) => kind === value) ?? null;
}

function parseParameterRow(row: Table, label: string, problems: string[]): RegistryParameter | null {
  checkKeys(row, PARAMETER_KEYS, label, problems);
  const name = asString(row, "name");
  const owner = asString(row, "owner");
  const kindText = asString(row, "kind");
  const value = asString(row, "value");
  const summary = asString(row, "summary");
  const kind = kindText === null ? null : asKind(kindText);
  if (kindText !== null && kind === null) {
    problems.push(`${REGISTRY_PATH}: ${label} has unknown kind \`${kindText}\``);
  }
  if (name === null || owner === null || kind === null || value === null || summary === null) {
    problems.push(`${REGISTRY_PATH}: ${label} needs name, owner, kind, value, and summary`);
    return null;
  }
  return { name, owner, kind, value, summary };
}

function parseExcludedRow(row: Table, label: string, problems: string[]): RegistryExclusion | null {
  checkKeys(row, EXCLUDED_KEYS, label, problems);
  const name = asString(row, "name");
  const owner = asString(row, "owner");
  const reason = asString(row, "reason");
  if (name === null || owner === null || reason === null) {
    problems.push(`${REGISTRY_PATH}: ${label} needs name, owner, and reason`);
    return null;
  }
  return { name, owner, reason };
}

function parseRows<T>(
  value: unknown,
  key: string,
  problems: string[],
  parseRow: (row: Table, label: string, problems: string[]) => T | null,
): T[] {
  if (value === undefined) {
    return [];
  }
  if (!Array.isArray(value)) {
    problems.push(`${REGISTRY_PATH}: \`${key}\` must be an array of tables`);
    return [];
  }
  const rows: T[] = [];
  value.forEach((raw, index) => {
    const row = asTable(raw);
    const rowLabel = `[[${key}]] #${String(index + 1)}`;
    if (row === null) {
      problems.push(`${REGISTRY_PATH}: ${rowLabel} must be a table`);
      return;
    }
    const parsed = parseRow(row, rowLabel, problems);
    if (parsed !== null) {
      rows.push(parsed);
    }
  });
  return rows;
}

function checkOrder(
  entries: readonly { owner: string; name: string }[],
  label: string,
  problems: string[],
): void {
  for (let index = 1; index < entries.length; index += 1) {
    const previous = entries[index - 1];
    const current = entries[index];
    if (previous === undefined || current === undefined) {
      continue;
    }
    const previousKey = `${previous.owner}:${previous.name}`;
    const currentKey = `${current.owner}:${current.name}`;
    if (previousKey === currentKey) {
      problems.push(`${REGISTRY_PATH}: duplicate [[${label}]] for ${currentKey}`);
    } else if (previousKey > currentKey) {
      problems.push(`${REGISTRY_PATH}: [[${label}]] entries must be sorted; ${currentKey} follows ${previousKey}`);
    }
  }
}

/// Parses config/parameters.toml and reports structural problems.
export function parseRegistry(text: string): { registry: Registry; problems: string[] } {
  const problems: string[] = [];
  let document: unknown;
  try {
    document = parse(text);
  } catch (error) {
    return { registry: EMPTY_REGISTRY, problems: [`${REGISTRY_PATH}: invalid TOML: ${String(error)}`] };
  }
  const root = asTable(document);
  if (root === null) {
    return { registry: EMPTY_REGISTRY, problems: [`${REGISTRY_PATH}: root must be a table`] };
  }
  checkKeys(root, TOP_LEVEL_KEYS, "document", problems);
  if (root.version !== REGISTRY_VERSION) {
    problems.push(`${REGISTRY_PATH}: version must be ${String(REGISTRY_VERSION)}`);
  }
  const parameters = parseRows(root.parameter, "parameter", problems, parseParameterRow);
  const exclusions = parseRows(root.excluded, "excluded", problems, parseExcludedRow);
  checkOrder(parameters, "parameter", problems);
  checkOrder(exclusions, "excluded", problems);
  return { registry: { parameters, exclusions }, problems };
}

function entryKey(owner: string, name: string): string {
  return `${owner}:${name}`;
}

function parameterProblem(
  parameter: RegistryParameter,
  constant: RustConstant | undefined,
): string | null {
  const key = entryKey(parameter.owner, parameter.name);
  if (constant === undefined) {
    return `${REGISTRY_PATH}: [[parameter]] ${key} has no constant in that file`;
  }
  const kind = classifyConstant(constant);
  if (kind !== parameter.kind) {
    const actual = kind ?? "a non-parameter constant";
    return `${REGISTRY_PATH}: [[parameter]] ${key} is kind ${parameter.kind} but the source declares ${actual}`;
  }
  if (constant.value !== parameter.value) {
    return `${REGISTRY_PATH}: [[parameter]] ${key} value must match the source: expected \`${constant.value}\`, found \`${parameter.value}\``;
  }
  return null;
}

function checkParameters(
  registry: Registry,
  constants: ReadonlyMap<string, RustConstant>,
): string[] {
  const problems: string[] = [];
  for (const parameter of registry.parameters) {
    const problem = parameterProblem(parameter, constants.get(entryKey(parameter.owner, parameter.name)));
    if (problem !== null) {
      problems.push(problem);
    }
  }
  return problems;
}

function checkExclusions(
  registry: Registry,
  constants: ReadonlyMap<string, RustConstant>,
): string[] {
  const problems: string[] = [];
  for (const exclusion of registry.exclusions) {
    const key = entryKey(exclusion.owner, exclusion.name);
    const constant = constants.get(key);
    if (constant === undefined) {
      problems.push(`${REGISTRY_PATH}: [[excluded]] ${key} has no constant in that file`);
    } else if (classifyConstant(constant) === null) {
      problems.push(`${REGISTRY_PATH}: [[excluded]] ${key} does not name a tunable constant; remove the entry`);
    }
  }
  return problems;
}

function checkCoverage(registry: Registry, constants: ReadonlyMap<string, RustConstant>): string[] {
  const problems: string[] = [];
  const listed = new Set(registry.parameters.map(({ owner, name }) => entryKey(owner, name)));
  const excluded = new Set(registry.exclusions.map(({ owner, name }) => entryKey(owner, name)));
  for (const constant of constants.values()) {
    const key = entryKey(constant.file, constant.name);
    if (listed.has(key) && excluded.has(key)) {
      problems.push(`${REGISTRY_PATH}: ${key} is listed as both [[parameter]] and [[excluded]]`);
      continue;
    }
    if (classifyConstant(constant) === null || listed.has(key) || excluded.has(key)) {
      continue;
    }
    problems.push(
      `${constant.file}:${String(constant.line)}: ${constant.name} is a tunable constant; register it in ${REGISTRY_PATH}`,
    );
  }
  return problems;
}

/// A duration literal is allowed only as the whole value of a registered
/// `duration` parameter with that name.
function registeredDuration(registry: Registry, literal: InlineLiteral): boolean {
  return registry.parameters.some(
    (parameter) =>
      parameter.owner === literal.file &&
      parameter.name === literal.constName &&
      parameter.kind === "duration" &&
      parameter.value === literal.text,
  );
}

function inlineProblems(registry: Registry, scans: readonly RustScan[]): string[] {
  const problems: string[] = [];
  for (const scan of scans) {
    for (const literal of scan.durations) {
      if (!registeredDuration(registry, literal)) {
        problems.push(
          `${literal.file}:${String(literal.line)}: inline duration \`${literal.text}\`; name it as a constant and register it in ${REGISTRY_PATH}`,
        );
      }
    }
    for (const literal of scan.semaphores) {
      problems.push(
        `${literal.file}:${String(literal.line)}: inline semaphore limit \`${literal.text}\`; name it as a constant and register it in ${REGISTRY_PATH}`,
      );
    }
    for (const literal of scan.urls) {
      problems.push(
        `${literal.file}:${String(literal.line)}: inline URL ${literal.text}; name it as a constant and register it in ${REGISTRY_PATH}`,
      );
    }
  }
  return problems;
}

/// Checks registry entries against scans and rejects inline tunable literals.
export function checkSource(registry: Registry, scans: readonly RustScan[]): string[] {
  const constants = new Map<string, RustConstant>();
  for (const scan of scans) {
    for (const constant of scan.constants) {
      constants.set(entryKey(constant.file, constant.name), constant);
    }
  }
  return [
    ...checkParameters(registry, constants),
    ...checkExclusions(registry, constants),
    ...checkCoverage(registry, constants),
    ...inlineProblems(registry, scans),
  ];
}

/// Runs the whole check against a repository checkout.
export function checkRepository(root: string): RepositoryReport {
  const text = readFileSync(join(root, REGISTRY_PATH), "utf8");
  const { registry, problems } = parseRegistry(text);
  const scans = scanFiles(root, trackedRustFiles(root));
  problems.push(...checkSource(registry, scans));
  return { problems, parameters: registry.parameters.length, exclusions: registry.exclusions.length };
}

function main(): number {
  const report = checkRepository(process.cwd());
  if (report.problems.length > 0) {
    console.error(`Parameter registry check failed (${REGISTRY_PATH}):`);
    for (const problem of report.problems) {
      console.error(`  ${problem}`);
    }
    return 1;
  }
  console.log(
    `Parameter registry check passed: ${String(report.parameters)} parameters, ${String(report.exclusions)} exclusions.`,
  );
  return 0;
}

if (import.meta.main) {
  process.exit(main());
}

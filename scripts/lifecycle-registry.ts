// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

// Parses config/lifecycle.toml and validates its structure, names, ordering,
// and module ownership.

import { parse } from "smol-toml";
import { WAIT_KINDS, type WaitKind } from "./lifecycle-rust.ts";

export const REGISTRY_PATH = "config/lifecycle.toml";
export const PARAMETERS_PATH = "config/parameters.toml";
const REGISTRY_VERSION = 1;
export const SRC_DIR = "backend/core/src";
export const DESKTOP_DIR = `${SRC_DIR}/desktop`;
export const DESKTOP_FILE = `${SRC_DIR}/desktop.rs`;
export const SCOPE_VARIANTS: readonly string[] = [
  "Device",
  "Root",
  "Launcher",
  "Instance",
  "Installation",
  "Launch",
  "Worker",
  "Ui",
  "Downloads",
  "System",
];
export const PHASES = ["startup", "run", "cancel", "shutdown", "terminal"] as const;
const STATUSES = ["wired", "partial", "gap"] as const;
export const RESIDENCIES = ["resident", "on-demand", "transient"] as const;
const TOP_LEVEL_KEYS = ["version", "service", "excluded", "unbounded_wait"];
const SERVICE_KEYS = [
  "name",
  "modules",
  "owner",
  "scope",
  "events",
  ...PHASES,
  "deadline",
  "status",
  "gap",
  "residency",
];
const EXCLUDED_KEYS = ["name", "modules", "owner", "reason"];
const WAIT_KEYS = ["name", "service", "owner", "symbol", "wait", "summary"];
const NAME_PATTERN = /^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$/;
export const EVENT_PATTERN = /^[A-Za-z_][A-Za-z0-9_]*$/;
const NON_EMPTY = /^\S(?:[^\r\n]*\S)?$/;

type Table = Record<string, unknown>;
export type Phase = (typeof PHASES)[number];
export type Status = (typeof STATUSES)[number];
export type Residency = (typeof RESIDENCIES)[number];

export interface LifecycleService {
  readonly name: string;
  readonly modules: string[];
  readonly owner: string;
  readonly scope: string[];
  readonly events: string[];
  readonly startup: string[];
  readonly run: string[];
  readonly cancel: string[];
  readonly shutdown: string[];
  readonly terminal: string[];
  readonly deadline: string[];
  readonly status: Status;
  readonly gap: string | null;
  readonly residency: Residency;
}

export interface LifecycleExclusion {
  readonly name: string;
  readonly modules: string[];
  readonly owner: string;
  readonly reason: string;
}

export interface UnboundedWait {
  readonly name: string;
  readonly service: string;
  readonly owner: string;
  readonly symbol: string;
  readonly wait: WaitKind;
  readonly summary: string;
}

export interface LifecycleRegistry {
  readonly services: LifecycleService[];
  readonly exclusions: LifecycleExclusion[];
  readonly unboundedWaits: UnboundedWait[];
}

const EMPTY_REGISTRY: LifecycleRegistry = { services: [], exclusions: [], unboundedWaits: [] };

export function asTable(value: unknown): Table | null {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    return null;
  }
  return Object.fromEntries(Object.entries(value));
}

export function asString(row: Table, key: string): string | null {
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

function parseStringArray(
  row: Table,
  key: string,
  label: string,
  problems: string[],
  requireNonEmpty = false,
): string[] {
  const value = row[key];
  if (value === undefined) {
    problems.push(`${REGISTRY_PATH}: ${label} needs \`${key}\``);
    return [];
  }
  if (!Array.isArray(value)) {
    problems.push(`${REGISTRY_PATH}: ${label} \`${key}\` must be an array of strings`);
    return [];
  }
  const result: string[] = [];
  const seen = new Set<string>();
  for (const item of value) {
    if (typeof item !== "string" || !NON_EMPTY.test(item)) {
      problems.push(`${REGISTRY_PATH}: ${label} \`${key}\` entries must be non-empty strings`);
      continue;
    }
    if (seen.has(item)) {
      problems.push(`${REGISTRY_PATH}: ${label} \`${key}\` repeats \`${item}\``);
      continue;
    }
    seen.add(item);
    result.push(item);
  }
  if (requireNonEmpty && result.length === 0) {
    problems.push(`${REGISTRY_PATH}: ${label} \`${key}\` needs at least one entry`);
  }
  return result;
}

function parseServiceRow(row: Table, rowLabel: string, problems: string[]): LifecycleService | null {
  checkKeys(row, SERVICE_KEYS, rowLabel, problems);
  const name = asString(row, "name");
  if (name === null || !NAME_PATTERN.test(name)) {
    problems.push(`${REGISTRY_PATH}: ${rowLabel} needs a kebab-case name`);
    return null;
  }
  const label = `[[service]] ${name}`;
  const modules = parseStringArray(row, "modules", label, problems, true);
  const owner = asString(row, "owner");
  if (owner === null) {
    problems.push(`${REGISTRY_PATH}: ${label} needs an owner`);
  }
  const scope = parseStringArray(row, "scope", label, problems);
  const events = parseStringArray(row, "events", label, problems);
  const hooks = {} as Record<Phase, string[]>;
  for (const phase of PHASES) {
    hooks[phase] = parseStringArray(row, phase, label, problems);
  }
  const deadline = parseStringArray(row, "deadline", label, problems);
  const statusText = asString(row, "status");
  const status = STATUSES.find((value) => value === statusText) ?? null;
  if (status === null) {
    problems.push(`${REGISTRY_PATH}: ${label} status must be wired, partial, or gap`);
  }
  const residencyText = asString(row, "residency");
  const residency = RESIDENCIES.find((value) => value === residencyText) ?? null;
  if (residency === null) {
    problems.push(
      residencyText === null
        ? `${REGISTRY_PATH}: ${label} needs a residency of resident, on-demand, or transient`
        : `${REGISTRY_PATH}: ${label} residency must be resident, on-demand, or transient`,
    );
  }
  let gap: string | null = null;
  if (Object.hasOwn(row, "gap")) {
    gap = asString(row, "gap");
    if (gap === null) {
      problems.push(`${REGISTRY_PATH}: ${label} gap must be a non-empty string`);
    }
  }
  if (status !== null && status !== "wired" && gap === null) {
    problems.push(`${REGISTRY_PATH}: ${label} status ${status} needs a gap explanation`);
  }
  if (owner === null || status === null || residency === null) {
    return null;
  }
  return { name, modules, owner, scope, events, ...hooks, deadline, status, gap, residency };
}

function parseExcludedRow(row: Table, rowLabel: string, problems: string[]): LifecycleExclusion | null {
  checkKeys(row, EXCLUDED_KEYS, rowLabel, problems);
  const name = asString(row, "name");
  if (name === null || !NAME_PATTERN.test(name)) {
    problems.push(`${REGISTRY_PATH}: ${rowLabel} needs a kebab-case name`);
    return null;
  }
  const label = `[[excluded]] ${name}`;
  const modules = parseStringArray(row, "modules", label, problems, true);
  const owner = asString(row, "owner");
  const reason = asString(row, "reason");
  if (owner === null || reason === null) {
    problems.push(`${REGISTRY_PATH}: ${label} needs owner and reason`);
    return null;
  }
  return { name, modules, owner, reason };
}

function parseWaitRow(row: Table, rowLabel: string, problems: string[]): UnboundedWait | null {
  checkKeys(row, WAIT_KEYS, rowLabel, problems);
  const name = asString(row, "name");
  if (name === null || !NAME_PATTERN.test(name)) {
    problems.push(`${REGISTRY_PATH}: ${rowLabel} needs a kebab-case name`);
    return null;
  }
  const label = `[[unbounded_wait]] ${name}`;
  const service = asString(row, "service");
  const owner = asString(row, "owner");
  const symbol = asString(row, "symbol");
  const waitText = asString(row, "wait");
  const wait = WAIT_KINDS.find((value) => value === waitText) ?? null;
  if (wait === null) {
    problems.push(`${REGISTRY_PATH}: ${label} wait must be join, wait_while, or await`);
  }
  const summary = asString(row, "summary");
  if (service === null || owner === null || symbol === null || summary === null || wait === null) {
    problems.push(`${REGISTRY_PATH}: ${label} needs service, owner, symbol, wait, and summary`);
    return null;
  }
  return { name, service, owner, symbol, wait, summary };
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
    const label = `[[${key}]] #${String(index + 1)}`;
    if (row === null) {
      problems.push(`${REGISTRY_PATH}: ${label} must be a table`);
      return;
    }
    const parsed = parseRow(row, label, problems);
    if (parsed !== null) {
      rows.push(parsed);
    }
  });
  return rows;
}

function checkOrder(entries: readonly { name: string }[], label: string, problems: string[]): void {
  for (let index = 1; index < entries.length; index += 1) {
    const previous = entries[index - 1];
    const current = entries[index];
    if (previous === undefined || current === undefined) {
      continue;
    }
    if (previous.name === current.name) {
      problems.push(`${REGISTRY_PATH}: duplicate [[${label}]] for ${current.name}`);
    } else if (previous.name > current.name) {
      problems.push(`${REGISTRY_PATH}: [[${label}]] entries must be sorted; ${current.name} follows ${previous.name}`);
    }
  }
}

/// Parses config/lifecycle.toml and reports structural problems.
export function parseRegistry(text: string): { registry: LifecycleRegistry; problems: string[] } {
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
  const services = parseRows(root.service, "service", problems, parseServiceRow);
  const exclusions = parseRows(root.excluded, "excluded", problems, parseExcludedRow);
  const unboundedWaits = parseRows(root.unbounded_wait, "unbounded_wait", problems, parseWaitRow);
  checkOrder(services, "service", problems);
  checkOrder(exclusions, "excluded", problems);
  checkOrder(unboundedWaits, "unbounded_wait", problems);

  const owners = new Map<string, string>();
  const claim = (name: string, modules: readonly string[], label: string): void => {
    for (const module of modules) {
      const existing = owners.get(module);
      if (existing !== undefined) {
        problems.push(`${REGISTRY_PATH}: module \`${module}\` is claimed by ${existing} and ${label}`);
      } else {
        owners.set(module, label);
      }
    }
  };
  for (const service of services) {
    claim(service.name, service.modules, `[[service]] ${service.name}`);
  }
  for (const exclusion of exclusions) {
    if (services.some((service) => service.name === exclusion.name)) {
      problems.push(`${REGISTRY_PATH}: [[excluded]] ${exclusion.name} repeats a service name`);
    }
    claim(exclusion.name, exclusion.modules, `[[excluded]] ${exclusion.name}`);
  }
  return { registry: { services, exclusions, unboundedWaits }, problems };
}

// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

// Enforces the desktop lifecycle registry in config/lifecycle.toml against the
// source tree: owners, modules, events, hooks, deadlines, status, and known
// unbounded wait points.

import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { parse } from "smol-toml";
import {
  DESKTOP_DIR,
  DESKTOP_FILE,
  EVENT_PATTERN,
  PARAMETERS_PATH,
  PHASES,
  REGISTRY_PATH,
  SCOPE_VARIANTS,
  SRC_DIR,
  asString,
  asTable,
  parseRegistry,
  type LifecycleExclusion,
  type LifecycleRegistry,
  type LifecycleService,
  type Phase,
  type Residency,
} from "./lifecycle-registry.ts";
import {
  declaredTypes,
  functionBody,
  hasFunction,
  hasType,
  hasWait,
  parseSymbol,
  stripRustNoise,
  trackedRustFiles,
} from "./lifecycle-rust.ts";
import { checkResidency } from "./lifecycle-residency.ts";

export interface RepositoryReport {
  readonly problems: string[];
  readonly services: number;
  readonly exclusions: number;
  readonly unboundedWaits: number;
  readonly residency: Readonly<Record<Residency, number>>;
}

function trackedFiles(root: string): string[] {
  const output = execFileSync("git", ["ls-files", "-z"], { cwd: root, encoding: "utf8" });
  return output.split("\0").filter((file) => file.length > 0);
}

function hasDirectory(files: readonly string[], path: string): boolean {
  return files.some((file) => file.startsWith(`${path}/`));
}

function moduleExists(files: readonly string[], tracked: ReadonlySet<string>, module: string): boolean {
  const candidates = [
    `${DESKTOP_DIR}/${module}.rs`,
    `${DESKTOP_DIR}/${module}`,
    `${SRC_DIR}/${module}.rs`,
    `${SRC_DIR}/${module}`,
  ];
  return candidates.some((candidate) => tracked.has(candidate) || hasDirectory(files, candidate));
}

function checkRustFile(tracked: ReadonlySet<string>, file: string, label: string, problems: string[]): boolean {
  if (!file.endsWith(".rs")) {
    problems.push(`${REGISTRY_PATH}: ${label} owner \`${file}\` must be a Rust file`);
    return false;
  }
  if (!tracked.has(file)) {
    problems.push(`${REGISTRY_PATH}: ${label} owner \`${file}\` is not a tracked file`);
    return false;
  }
  return true;
}

function addParameterKinds(kinds: Map<string, Set<string>>, rows: readonly unknown[]): void {
  for (const raw of rows) {
    const row = asTable(raw);
    if (row === null) {
      continue;
    }
    const name = asString(row, "name");
    const kind = asString(row, "kind");
    if (name === null || kind === null) {
      continue;
    }
    const set = kinds.get(name) ?? new Set<string>();
    set.add(kind);
    kinds.set(name, set);
  }
}

function readParameters(root: string, problems: string[]): Map<string, Set<string>> {
  const kinds = new Map<string, Set<string>>();
  try {
    const document = asTable(parse(readFileSync(join(root, PARAMETERS_PATH), "utf8")));
    if (document !== null && Array.isArray(document.parameter)) {
      addParameterKinds(kinds, document.parameter);
    }
  } catch (error) {
    problems.push(`${PARAMETERS_PATH}: cannot read parameter registry: ${String(error)}`);
  }
  return kinds;
}

function checkHook(
  sources: ReadonlyMap<string, string>,
  owner: string,
  hook: string,
  label: string,
  phase: Phase,
  problems: string[],
): void {
  const parsed = parseSymbol(hook);
  if (parsed === null) {
    problems.push(`${REGISTRY_PATH}: ${label} ${phase} hook \`${hook}\` must be fn, Type::fn, path::fn, or path::Type::fn`);
    return;
  }
  const target = parsed.path ?? owner;
  const source = sources.get(target);
  if (source === undefined) {
    problems.push(`${REGISTRY_PATH}: ${label} ${phase} hook \`${hook}\` names untracked production file \`${target}\``);
    return;
  }
  if (!hasFunction(source, parsed.name)) {
    problems.push(`${REGISTRY_PATH}: ${label} ${phase} hook \`${hook}\` has no fn ${parsed.name} in ${target}`);
  }
  if (parsed.ownerType !== null && !hasType(source, parsed.ownerType)) {
    problems.push(`${REGISTRY_PATH}: ${label} ${phase} hook \`${hook}\` has no type ${parsed.ownerType} in ${target}`);
  }
}

function checkCoverage(files: readonly string[], modules: readonly string[], problems: string[]): void {
  const topDirs = new Set<string>();
  const topFiles = new Set<string>();
  const eventEntries = new Set<string>();
  const eventsPrefix = `${DESKTOP_DIR}/events/`;
  for (const file of files) {
    if (file.startsWith(`${DESKTOP_DIR}/`)) {
      const segments = file.slice(DESKTOP_DIR.length + 1).split("/");
      const head = segments[0];
      if (head === undefined) {
        continue;
      }
      if (segments.length === 1) {
        topFiles.add(head);
      } else {
        topDirs.add(head);
      }
    }
    if (file.startsWith(eventsPrefix)) {
      const segments = file.slice(eventsPrefix.length).split("/");
      const head = segments[0];
      if (head === undefined) {
        continue;
      }
      eventEntries.add(segments.length === 1 ? head.replace(/\.rs$/, "") : head);
    }
  }
  for (const dir of topDirs) {
    if (!modules.some((module) => module === dir || module.startsWith(`${dir}/`))) {
      problems.push(`${DESKTOP_DIR}/${dir}/ is not covered by any [[service]] or [[excluded]] module`);
    }
  }
  for (const file of topFiles) {
    if (!modules.includes(file)) {
      problems.push(`${DESKTOP_DIR}/${file} is not covered by any [[service]] or [[excluded]] module`);
    }
  }
  if (files.includes(DESKTOP_FILE) && !modules.includes("desktop.rs")) {
    problems.push(`${DESKTOP_FILE} is not covered by any [[service]] or [[excluded]] module`);
  }
  for (const name of eventEntries) {
    if (!modules.some((module) => module === `events/${name}` || module.startsWith(`events/${name}/`))) {
      problems.push(`${DESKTOP_DIR}/events/${name} is not covered by any [[service]] or [[excluded]] module`);
    }
  }
}

function checkUnboundedWaits(
  registry: LifecycleRegistry,
  tracked: ReadonlySet<string>,
  sources: ReadonlyMap<string, string>,
  problems: string[],
): void {
  const services = new Set(registry.services.map((service) => service.name));
  for (const wait of registry.unboundedWaits) {
    const label = `[[unbounded_wait]] ${wait.name}`;
    if (!services.has(wait.service)) {
      problems.push(`${REGISTRY_PATH}: ${label} names unknown service \`${wait.service}\``);
    }
    if (!checkRustFile(tracked, wait.owner, label, problems)) {
      continue;
    }
    const parsed = parseSymbol(wait.symbol);
    if (parsed === null || parsed.path !== null) {
      problems.push(`${REGISTRY_PATH}: ${label} symbol \`${wait.symbol}\` must be fn or Type::fn in the owner file`);
      continue;
    }
    const source = sources.get(wait.owner);
    if (source === undefined) {
      problems.push(`${REGISTRY_PATH}: ${label} owner \`${wait.owner}\` is not production Rust`);
      continue;
    }
    if (!hasFunction(source, parsed.name)) {
      problems.push(`${REGISTRY_PATH}: ${label} has no fn ${parsed.name} in ${wait.owner}`);
      continue;
    }
    if (parsed.ownerType !== null && !hasType(source, parsed.ownerType)) {
      problems.push(`${REGISTRY_PATH}: ${label} has no type ${parsed.ownerType} in ${wait.owner}`);
      continue;
    }
    const body = functionBody(source, parsed.name);
    if (body === null) {
      problems.push(`${REGISTRY_PATH}: ${label} fn ${parsed.name} has no body`);
    } else if (!hasWait(body, wait.wait)) {
      problems.push(`${REGISTRY_PATH}: ${label} fn ${parsed.name} has no ${wait.wait} wait`);
    }
  }
}

function checkStatus(registry: LifecycleRegistry, problems: string[]): void {
  const waitsByService = new Set(registry.unboundedWaits.map((wait) => wait.service));
  for (const service of registry.services) {
    const label = `[[service]] ${service.name}`;
    const emptyPhases = PHASES.filter((phase) => service[phase].length === 0);
    if (service.status === "wired") {
      for (const phase of emptyPhases) {
        problems.push(`${REGISTRY_PATH}: ${label} is wired but has no ${phase} hook`);
      }
      if (service.deadline.length === 0) {
        problems.push(`${REGISTRY_PATH}: ${label} is wired but has no deadline`);
      }
      if (service.gap !== null) {
        problems.push(`${REGISTRY_PATH}: ${label} is wired but declares a gap`);
      }
      if (waitsByService.has(service.name)) {
        problems.push(`${REGISTRY_PATH}: ${label} is wired but has [[unbounded_wait]] entries`);
      }
      continue;
    }
    if (service.status === "partial" && waitsByService.has(service.name)) {
      problems.push(`${REGISTRY_PATH}: ${label} is partial but has [[unbounded_wait]] entries; mark it gap`);
    }
    if (
      service.status === "gap" &&
      emptyPhases.length === 0 &&
      service.deadline.length > 0 &&
      !waitsByService.has(service.name)
    ) {
      problems.push(
        `${REGISTRY_PATH}: ${label} is gap but has every hook and deadline and no [[unbounded_wait]] entry`,
      );
    }
  }
}

function checkService(
  service: LifecycleService,
  files: readonly string[],
  tracked: ReadonlySet<string>,
  sources: ReadonlyMap<string, string>,
  declarations: ReadonlySet<string>,
  parameters: ReadonlyMap<string, Set<string>>,
  problems: string[],
): void {
  const label = `[[service]] ${service.name}`;
  checkRustFile(tracked, service.owner, label, problems);
  for (const module of service.modules) {
    if (!moduleExists(files, tracked, module)) {
      problems.push(`${REGISTRY_PATH}: ${label} module \`${module}\` does not resolve to a tracked path`);
    }
  }
  for (const scope of service.scope) {
    if (!SCOPE_VARIANTS.includes(scope)) {
      problems.push(`${REGISTRY_PATH}: ${label} scope \`${scope}\` is not an EventScope variant`);
    }
  }
  for (const event of service.events) {
    if (!EVENT_PATTERN.test(event)) {
      problems.push(`${REGISTRY_PATH}: ${label} event \`${event}\` is not an identifier`);
    } else if (!declarations.has(event)) {
      problems.push(`${REGISTRY_PATH}: ${label} event \`${event}\` has no struct or enum declaration`);
    }
  }
  for (const phase of PHASES) {
    for (const hook of service[phase]) {
      checkHook(sources, service.owner, hook, label, phase, problems);
    }
  }
  for (const deadline of service.deadline) {
    const kinds = parameters.get(deadline);
    if (kinds === undefined) {
      problems.push(`${REGISTRY_PATH}: ${label} deadline \`${deadline}\` is not registered in ${PARAMETERS_PATH}`);
    } else if (!kinds.has("duration")) {
      problems.push(`${REGISTRY_PATH}: ${label} deadline \`${deadline}\` must be a duration parameter`);
    }
  }
}

function checkExclusion(
  exclusion: LifecycleExclusion,
  files: readonly string[],
  tracked: ReadonlySet<string>,
  problems: string[],
): void {
  const label = `[[excluded]] ${exclusion.name}`;
  checkRustFile(tracked, exclusion.owner, label, problems);
  for (const module of exclusion.modules) {
    if (!moduleExists(files, tracked, module)) {
      problems.push(`${REGISTRY_PATH}: ${label} module \`${module}\` does not resolve to a tracked path`);
    }
  }
}

/// Runs the whole check against a repository checkout.
export function checkRepository(root: string): RepositoryReport {
  const text = readFileSync(join(root, REGISTRY_PATH), "utf8");
  const { registry, problems } = parseRegistry(text);
  const files = trackedFiles(root);
  const tracked = new Set(files);
  const rustFiles = trackedRustFiles(root);
  const sources = new Map<string, string>();
  const declarations = new Set<string>();
  for (const file of rustFiles) {
    const source = stripRustNoise(readFileSync(join(root, file), "utf8"));
    sources.set(file, source);
    for (const name of declaredTypes(source)) {
      declarations.add(name);
    }
  }
  const parameters = readParameters(root, problems);
  const residency: Record<Residency, number> = { resident: 0, "on-demand": 0, transient: 0 };
  const modules = [
    ...registry.services.flatMap((service) => service.modules),
    ...registry.exclusions.flatMap((exclusion) => exclusion.modules),
  ];
  for (const service of registry.services) {
    checkService(service, files, tracked, sources, declarations, parameters, problems);
    checkResidency(service, sources, problems);
    residency[service.residency] += 1;
  }
  for (const exclusion of registry.exclusions) {
    checkExclusion(exclusion, files, tracked, problems);
  }
  checkCoverage(files, modules, problems);
  checkUnboundedWaits(registry, tracked, sources, problems);
  checkStatus(registry, problems);
  return {
    problems,
    services: registry.services.length,
    exclusions: registry.exclusions.length,
    unboundedWaits: registry.unboundedWaits.length,
    residency,
  };
}

function main(): number {
  const report = checkRepository(process.cwd());
  if (report.problems.length > 0) {
    console.error(`Lifecycle registry check failed (${REGISTRY_PATH}):`);
    for (const problem of report.problems) {
      console.error(`  ${problem}`);
    }
    return 1;
  }
  console.log(
    `Lifecycle registry check passed: ${String(report.services)} services (${String(report.residency.resident)} resident, ${String(report.residency["on-demand"])} on-demand, ${String(report.residency.transient)} transient), ${String(report.exclusions)} exclusions, ${String(report.unboundedWaits)} unbounded waits.`,
  );
  return 0;
}

if (import.meta.main) {
  process.exit(main());
}

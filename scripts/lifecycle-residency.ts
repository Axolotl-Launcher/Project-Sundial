// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

// Residency rules for the desktop lifecycle registry: an on-demand service
// releases its state through shutdown or terminal hooks and is never started
// from the desktop startup path, and a transient service settles through a
// terminal hook.

import {
  DESKTOP_DIR,
  DESKTOP_FILE,
  REGISTRY_PATH,
  SRC_DIR,
  type LifecycleService,
} from "./lifecycle-registry.ts";
import { parseSymbol } from "./lifecycle-rust.ts";

/// Files on the desktop startup path that construct resident services. An
/// on-demand service must not be initialized from any of them.
const STARTUP_PATH_FILES = [
  DESKTOP_FILE,
  `${SRC_DIR}/bootstrap.rs`,
  `${SRC_DIR}/host_bootstrap.rs`,
  `${DESKTOP_DIR}/events.rs`,
  `${DESKTOP_DIR}/events/lifecycle.rs`,
] as const;

function callsFunction(source: string, name: string): boolean {
  return new RegExp(`(?<!fn )\\b${name}\\s*\\(`).test(source);
}

function startupPathCallers(name: string, sources: ReadonlyMap<string, string>): string[] {
  return STARTUP_PATH_FILES.filter((file) => {
    const source = sources.get(file);
    return source !== undefined && callsFunction(source, name);
  });
}

function checkOnDemandStartup(
  service: LifecycleService,
  sources: ReadonlyMap<string, string>,
  problems: string[],
): void {
  const label = `[[service]] ${service.name}`;
  for (const hook of service.startup) {
    const parsed = parseSymbol(hook);
    if (parsed === null) {
      continue;
    }
    for (const file of startupPathCallers(parsed.name, sources)) {
      problems.push(
        `${REGISTRY_PATH}: ${label} is on-demand but its startup hook \`${hook}\` is called from the desktop startup path ${file}`,
      );
    }
  }
}

/// Checks the residency rules of one `[[service]]` entry.
export function checkResidency(
  service: LifecycleService,
  sources: ReadonlyMap<string, string>,
  problems: string[],
): void {
  const label = `[[service]] ${service.name}`;
  if (service.residency === "on-demand") {
    if (service.shutdown.length === 0 && service.terminal.length === 0) {
      problems.push(
        `${REGISTRY_PATH}: ${label} is on-demand but has no shutdown or terminal hook to release its state`,
      );
    }
    checkOnDemandStartup(service, sources, problems);
  }
  if (service.residency === "transient" && service.terminal.length === 0) {
    problems.push(`${REGISTRY_PATH}: ${label} is transient but has no terminal hook`);
  }
}

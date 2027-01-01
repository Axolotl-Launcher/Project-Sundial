// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only


export interface ModuleRoute {
  readonly prefix: string;
  readonly module: string;
}

export const MODULE_ROUTES: readonly ModuleRoute[] = [
  { prefix: "backend/owners/content/mod_metadata/", module: "mod-metadata" },
  { prefix: "backend/owners/content/", module: "content" },
  { prefix: "backend/owners/installation/install/", module: "install" },
  { prefix: "backend/owners/installation/install_runtime/", module: "install" },
  { prefix: "backend/owners/download_engine/", module: "network" },
  { prefix: "backend/owners/java_discovery/", module: "domain" },
  { prefix: "backend/owners/launch/", module: "launch" },
  { prefix: "backend/owners/state/", module: "state" },
  { prefix: "backend/owners/storage/", module: "storage" },
  { prefix: "backend/owners/network/", module: "network" },
  { prefix: "backend/owners/observability/", module: "observability" },
  { prefix: "backend/owners/installation/loader/", module: "domain" },
  { prefix: "backend/owners/lab/", module: "domain" },
  { prefix: "backend/owners/minecraft/", module: "domain" },
  { prefix: "backend/contracts/", module: "domain" },
  { prefix: "backend/workers/", module: "domain" },
  { prefix: "backend/core/", module: "domain" },
  { prefix: "frontend/ui/", module: "ui" },
  { prefix: "frontend/content-render/", module: "ui" },
  { prefix: "frontend/app/", module: "frontend" },
  { prefix: "frontend/lab/", module: "frontend" },
  { prefix: "shared/attributes/", module: "repository" },
  { prefix: "shared/scheduler/", module: "scheduler" },
  { prefix: "shared/scheduler-backend/", module: "scheduler" },
  { prefix: "host/", module: "platforms" },
  { prefix: "tests/", module: "repository" },
  { prefix: "scripts/", module: "repository" },
  { prefix: ".github/", module: "repository" },
  { prefix: "packaging/", module: "repository" },
];

const REPOSITORY_ROOT_FILES: readonly string[] = [
  "Cargo.toml",
  "Cargo.lock",
  "package.json",
  "pnpm-lock.yaml",
  "pnpm-workspace.yaml",
  "turbo.jsonc",
  "tsconfig.json",
  "prek.toml",
  "deny.toml",
  "clippy.toml",
  "rust-toolchain.toml",
  "rustfmt.toml",
  "tombi.toml",
  "_typos.toml",
];

export function modulesForPaths(paths: readonly string[]): string[] {
  const found = new Set<string>();

  for (const path of paths) {
    if (REPOSITORY_ROOT_FILES.includes(path)) {
      found.add("repository");
      continue;
    }
    for (const route of MODULE_ROUTES) {
      if (path.startsWith(route.prefix)) {
        found.add(route.module);
        break;
      }
    }
  }

  return [...found].sort();
}

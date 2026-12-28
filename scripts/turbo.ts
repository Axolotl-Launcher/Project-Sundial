// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import { spawnSync } from "node:child_process";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

const PLATFORM_PACKAGES: Partial<Record<NodeJS.Platform, string>> = {
  win32: "@axlauncher/platform-windows",
  linux: "@axlauncher/platform-linux",
  darwin: "@axlauncher/platform-macos",
};

/// `node <script>` puts the interpreter and the script path ahead of the
/// arguments meant for this program.
const NODE_ARGUMENT_OFFSET = 2;
const NO_ISOLATED_DATA = "--no-isolated-data";
const ARGUMENT_SEPARATOR = "--";
const NOT_FOUND = -1;

export interface TaskInvocation {
  args: string[];
  env: NodeJS.ProcessEnv;
}

/// Resolves the environment for a workspace task. Development shells point
/// `AXLAUNCHER_DATA_DIR` at an ignored repository directory when the shell
/// does not already export it, unless the caller passes `--no-isolated-data`
/// to use the machine's installed roots.
export function prepareTask(
  task: string,
  args: readonly string[],
  inherited: NodeJS.ProcessEnv,
  root: string,
): TaskInvocation {
  const separator = args.indexOf(ARGUMENT_SEPARATOR);
  const own = separator === NOT_FOUND ? args : args.slice(0, separator);
  const forwarded = separator === NOT_FOUND ? [] : args.slice(separator);
  const isDev = task === "dev";
  const isolated = isDev && !own.includes(NO_ISOLATED_DATA);
  const override = inherited.AXLAUNCHER_DATA_DIR;
  const hasOverride = override !== undefined && override.length > 0;
  const env = isolated && !hasOverride
    ? { ...inherited, AXLAUNCHER_DATA_DIR: resolve(root, "target", "dev-data") }
    : { ...inherited };
  return {
    args: [...(isDev ? own.filter((argument) => argument !== NO_ISOLATED_DATA) : own), ...forwarded],
    env,
  };
}

function main(argv: readonly string[]): number {
  const [task, ...rest] = argv;
  if (task === undefined) {
    console.error("usage: node scripts/turbo.ts <task> [--no-isolated-data] [...turbo args]");
    return 1;
  }

  const platformPackage = PLATFORM_PACKAGES[process.platform];
  if (!platformPackage) {
    console.error(`Unsupported desktop host: ${process.platform}`);
    return 1;
  }

  const filter = task === "build" || task === "dev" ? platformPackage : "//";
  const { args, env } = prepareTask(task, rest, process.env, resolve(import.meta.dirname, ".."));
  const turbo = fileURLToPath(import.meta.resolve("turbo/bin/turbo"));
  const result = spawnSync(process.execPath, [turbo, "run", task, `--filter=${filter}`, ...args], {
    stdio: "inherit",
    env,
  });

  return result.status ?? 1;
}

if (import.meta.main) {
  process.exit(main(process.argv.slice(NODE_ARGUMENT_OFFSET)));
}

// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import { execFileSync } from "node:child_process";
import { appendFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

export interface ChangedAreas {
  readonly rust: boolean;
  readonly nix: boolean;
  readonly nixLegacy: boolean;
  readonly macos: boolean;
  readonly verus: boolean;
  readonly architecture: boolean;
}

export interface ClassifyOptions {
  readonly draft?: boolean;
}

const WORKFLOW_CHANGE = /^\.github\/(?:workflows|actions)\//u;
const DOCUMENT_PATH = /\.md$/iu;
const FULL_MATRIX_FILES = new Set(["scripts/changed-areas.ts"]);
const RUST_RELEVANT_FILES = new Set([
  ".agents/docs/crates.md",
  ".agents/docs/filesystem-paths.md",
  ".deslop-please.allow",
  "scripts/architecture.ts",
  "scripts/desktop-verify.ts",
  "scripts/desktop.ts",
  "scripts/deslop-please-0.1.4.patch",
]);
const RUST_RELEVANT_DOCUMENT = /^(?:backend|frontend|host|shared|tests|tools)\/.*\.md$/iu;
const NON_RUST_PREFIXES = [
  ".agents/",
  ".github/ISSUE_TEMPLATE/",
  ".github/docs/",
  "LICENSES/",
  "scripts/",
  "tests/scripts/",
] as const;
const NON_RUST_FILES = new Set([
  "_typos.toml",
  "crowdin.yml",
  "eslint.config.js",
  "pnpm-lock.yaml",
  "pnpm-workspace.yaml",
  "prek.toml",
  "REUSE.toml",
  "tombi.toml",
  "tsconfig.json",
  "turbo.jsonc",
]);
const ROOT_BUILD_FILES = new Set([
  "Cargo.lock",
  "Cargo.toml",
  "flake.lock",
  "flake.nix",
  "rust-toolchain.toml",
]);
const ARGUMENT_STRIDE = 2;
const LONG_FLAG_PREFIX = 2;
const SCRIPT_ARGUMENT_OFFSET = 2;

const NONE: ChangedAreas = {
  rust: false,
  nix: false,
  nixLegacy: false,
  macos: false,
  verus: false,
  architecture: false,
};

const ALL: ChangedAreas = {
  rust: true,
  nix: true,
  nixLegacy: true,
  macos: true,
  verus: true,
  architecture: true,
};

function normalizePath(path: string): string {
  return path.replaceAll("\\", "/").replace(/^\.\//u, "");
}

function isBuildInput(path: string): boolean {
  return ROOT_BUILD_FILES.has(path) ||
    path.endsWith("/Cargo.toml") ||
    path.startsWith(".cargo/") ||
    path.startsWith("vendor/");
}

function isRustRelevant(path: string): boolean {
  if (RUST_RELEVANT_FILES.has(path) || RUST_RELEVANT_DOCUMENT.test(path)) return true;
  return !DOCUMENT_PATH.test(path) &&
    !NON_RUST_PREFIXES.some((prefix) => path.startsWith(prefix)) &&
    !NON_RUST_FILES.has(path);
}

function isMacosRelevant(path: string): boolean {
  if (path.startsWith("host/windows/") || path.startsWith("host/linux/")) return false;
  if (path.startsWith("host/macos/") || isNixRelevant(path) || path.startsWith("packaging/") || isBuildInput(path)) {
    return true;
  }
  return isRustRelevant(path);
}

function isNixRelevant(path: string): boolean {
  return path.startsWith("nix/") ||
    path.startsWith("packaging/") ||
    path === "flake.nix" ||
    path === "flake.lock";
}

function isNixLegacyRelevant(path: string): boolean {
  return path.startsWith("host/linux/") ||
    path.startsWith("nix/") ||
    path.startsWith("packaging/") ||
    path === "flake.nix" ||
    path === "flake.lock" ||
    isBuildInput(path);
}

function isVerusRelevant(path: string): boolean {
  return path.startsWith("backend/contracts/") || isBuildInput(path);
}

export function classifyChangedPaths(
  paths: readonly string[],
  options: ClassifyOptions = {},
): ChangedAreas {
  if (options.draft === true) return NONE;
  const normalized = paths.map(normalizePath);
  if (normalized.some((path) => WORKFLOW_CHANGE.test(path) || FULL_MATRIX_FILES.has(path))) return ALL;
  const rust = normalized.some(isRustRelevant);
  if (!rust && normalized.length === 0) return NONE;
  return {
    rust,
    nix: rust || normalized.some(isNixRelevant),
    nixLegacy: normalized.some(isNixLegacyRelevant),
    macos: normalized.some(isMacosRelevant),
    verus: normalized.some(isVerusRelevant),
    architecture: rust,
  };
}

function gitChangedPaths(base: string, head: string): readonly string[] | undefined {
  try {
    const output = execFileSync(
      "git",
      ["diff", "--name-only", "--diff-filter=ACDMRTUXB", base, head],
      { encoding: "utf8" },
    );
    return output.split(/\r?\n/u).filter((line) => line.length > 0);
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    process.stderr.write(
      `changed-areas: git diff ${base} ${head} failed; scheduling every area: ${message}\n`,
    );
    return undefined;
  }
}

function parseArguments(argv: readonly string[]): Record<string, string> {
  const values: Record<string, string> = {};
  for (let index = 0; index < argv.length; index += ARGUMENT_STRIDE) {
    const key = argv[index];
    const value = argv[index + 1];
    if (key?.startsWith("--") === true && value !== undefined) {
      values[key.slice(LONG_FLAG_PREFIX)] = value;
    }
  }
  return values;
}

export function resolveChangedAreas(
  event: string,
  base: string,
  head: string,
  draft: boolean,
): ChangedAreas {
  if (draft) return NONE;
  if (event === "workflow_dispatch") return ALL;
  if (base.length === 0 || /^0+$/u.test(base) || head.length === 0) return ALL;
  const files = gitChangedPaths(base, head);
  if (files === undefined) return ALL;
  return classifyChangedPaths(files);
}

export function formatAreas(areas: ChangedAreas): string {
  return [
    `rust=${String(areas.rust)}`,
    `nix=${String(areas.nix)}`,
    `nixLegacy=${String(areas.nixLegacy)}`,
    `macos=${String(areas.macos)}`,
    `verus=${String(areas.verus)}`,
    `architecture=${String(areas.architecture)}`,
    "",
  ].join("\n");
}

function isDirectInvocation(path: string | undefined): boolean {
  if (path === undefined) return false;
  try {
    return pathToFileURL(resolve(path)).href === import.meta.url;
  } catch {
    return false;
  }
}

if (isDirectInvocation(process.argv[1])) {
  const args = parseArguments(process.argv.slice(SCRIPT_ARGUMENT_OFFSET));
  const areas = resolveChangedAreas(
    args.event ?? "",
    args.base ?? "",
    args.head ?? "",
    args.draft === "true",
  );
  const output = formatAreas(areas);
  if (process.env.GITHUB_OUTPUT !== undefined && process.env.GITHUB_OUTPUT.length > 0) {
    appendFileSync(process.env.GITHUB_OUTPUT, output);
  } else {
    process.stdout.write(output);
  }
}

// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only
// Checks that every declared launcher version matches the workspace version
// in the root Cargo.toml. Read-only: it never edits a manifest.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
const root = resolve(import.meta.dirname, "..");
const SOURCE = "Cargo.toml [workspace.package] version";
const HOST_PACKAGES = [
  "host/linux/package.json",
  "host/windows/package.json",
  "host/macos/package.json",
] as const;
const INFO_PLIST = "packaging/macos/Info.plist";
const PLIST_KEYS = ["CFBundleVersion", "CFBundleShortVersionString"] as const;
/// One declared version read from a repository file.
export interface VersionDeclaration {
  readonly source: string;
  readonly value: string | undefined;
}
function packageVersion(text: string, source: string): VersionDeclaration {
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch {
    return { source, value: undefined };
  }
  if (typeof parsed !== "object" || parsed === null) {
    return { source, value: undefined };
  }
  const version: unknown = (parsed as Record<string, unknown>).version;
  return { source, value: typeof version === "string" ? version : undefined };
}
/// Reads the version declared by a package.json document.
export function packageManifestVersion(text: string, source: string): VersionDeclaration {
  return packageVersion(text, source);
}
/// Reads `[workspace.package] version` from the root Cargo.toml.
export function workspaceVersion(text: string): string | undefined {
  const section = /^\[workspace\.package\]\s*$/m.exec(text);
  if (section === null) {
    return undefined;
  }
  const rest = text.slice(section.index + section[0].length);
  const next = /^\[/m.exec(rest);
  const body = next === null ? rest : rest.slice(0, next.index);
  return /^\s*version\s*=\s*"([^"]+)"/m.exec(body)?.[1];
}
function plistString(body: string, key: string): string | undefined {
  const pattern = new RegExp(
    String.raw`<key>\s*${key}\s*</key>\s*<string>([^<]*)</string>`,
    "u",
  );
  return pattern.exec(body)?.[1]?.trim();
}
/// Reads the bundle version keys from a macOS Info.plist document.
export function plistVersions(text: string, source: string): VersionDeclaration[] {
  return PLIST_KEYS.map((key) => ({
    source: `${source} ${key}`,
    value: plistString(text, key),
  }));
}
/// Lists every declaration that disagrees with the expected version.
export function mismatches(
  expected: string | undefined,
  declarations: readonly VersionDeclaration[],
): string[] {
  if (expected === undefined) {
    return [`${SOURCE} is missing or empty`];
  }
  return declarations
    .filter(({ value }) => value !== expected)
    .map(({ source, value }) =>
      value === undefined
        ? `${source} is missing; expected ${expected}`
        : `${source} is ${value}; expected ${expected}`,
    );
}
function read(path: string): string {
  return readFileSync(resolve(root, path), "utf8");
}
function declarations(): VersionDeclaration[] {
  const packages = HOST_PACKAGES.map((path) => packageManifestVersion(read(path), `${path} version`));
  const rootPackage = packageManifestVersion(read("package.json"), "package.json version");
  return [rootPackage, ...packages, ...plistVersions(read(INFO_PLIST), INFO_PLIST)];
}
function main(): number {
  const expected = workspaceVersion(read("Cargo.toml"));
  if (expected === undefined) {
    console.error(`${SOURCE} is missing or empty`);
    return 1;
  }
  const problems = mismatches(expected, declarations());
  if (problems.length === 0) {
    console.log(`All launcher version declarations match ${expected}`);
    return 0;
  }
  console.error("Launcher version declarations disagree with the workspace version:");
  for (const problem of problems) {
    console.error(`  ${problem}`);
  }
  return 1;
}
if (import.meta.main) {
  process.exit(main());
}

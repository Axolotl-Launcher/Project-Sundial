// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { delimiter, dirname, join, resolve } from "node:path";

const repository = "https://github.com/deterministic-machines/deslop-please.git";
const revision = "f678d10d6e6860e70900ceae919e2d769b0a11ae"; // v0.1.4
const root = resolve(import.meta.dirname, "..");
const patch = join(import.meta.dirname, "deslop-please-0.1.4.patch");
const cache = join(root, "target", "architecture-tool");
const executable = process.platform === "win32" ? "deslop-please.exe" : "deslop-please";
const PE_DOS_MAGIC = 0x5a4d;
const PE_SIGNATURE = 0x00004550;
const PE_MINIMUM_HEADER = 0x40;
const PE_POINTER_OFFSET = 0x3c;
const PE_OPTIONAL_HEADER_SIZE = 88;
const PE_COFF_HEADER_SIZE = 24;
const PE32_PLUS_MAGIC = 0x20b;
const PE32_MAGIC = 0x10b;
const PE_STACK_RESERVE_OFFSET = 72;
const PE32_PLUS_STACK_COMMIT_OFFSET = 80;
const PE32_STACK_COMMIT_OFFSET = 76;
const WINDOWS_STACK_RESERVE = 0x800000;
const WINDOWS_STACK_COMMIT = 0x10000;
const ANALYZER_FINGERPRINT_LENGTH = 24;

/// The pinned upstream repository uses SHA-1 objects; a user's
/// `init.defaultObjectFormat=sha256` must not break the isolated fetch clone.
export function gitInitArgs(source: string): string[] {
  return ["init", "--quiet", "--object-format=sha1", source];
}

/// `rust-analyzer scip` needs more than the default 1 MiB Windows main-thread
/// stack for this workspace. Raise the reserve on an isolated cached copy.
export function patchStackReserve(image: Buffer): void {
  if (image.length < PE_MINIMUM_HEADER || image.readUInt16LE(0) !== PE_DOS_MAGIC) {
    throw new Error("rust-analyzer.exe is not a PE image");
  }
  const pe = image.readUInt32LE(PE_POINTER_OFFSET);
  if (
    pe + PE_COFF_HEADER_SIZE + PE_OPTIONAL_HEADER_SIZE > image.length ||
    image.readUInt32LE(pe) !== PE_SIGNATURE
  ) {
    throw new Error("rust-analyzer.exe has no PE optional header");
  }
  const optional = pe + PE_COFF_HEADER_SIZE;
  const magic = image.readUInt16LE(optional);
  if (magic === PE32_PLUS_MAGIC) {
    if (image.readBigUInt64LE(optional + PE_STACK_RESERVE_OFFSET) < BigInt(WINDOWS_STACK_RESERVE)) {
      image.writeBigUInt64LE(BigInt(WINDOWS_STACK_RESERVE), optional + PE_STACK_RESERVE_OFFSET);
      image.writeBigUInt64LE(
        BigInt(WINDOWS_STACK_COMMIT),
        optional + PE32_PLUS_STACK_COMMIT_OFFSET,
      );
    }
  } else if (magic === PE32_MAGIC) {
    if (image.readUInt32LE(optional + PE_STACK_RESERVE_OFFSET) < WINDOWS_STACK_RESERVE) {
      image.writeUInt32LE(WINDOWS_STACK_RESERVE, optional + PE_STACK_RESERVE_OFFSET);
      image.writeUInt32LE(WINDOWS_STACK_COMMIT, optional + PE32_STACK_COMMIT_OFFSET);
    }
  } else {
    throw new Error(`unknown PE optional header magic: ${String(magic)}`);
  }
}

function analyzerDllNames(directory: string): string[] {
  return readdirSync(directory).filter((name) => name.toLowerCase().endsWith(".dll"));
}

function analyzerFingerprint(source: string, directory: string, dlls: readonly string[]): string {
  const hash = createHash("sha256").update("stack-reserve-v1").update(source);
  const executable = statSync(source);
  hash.update(String(executable.size)).update(String(executable.mtimeMs));
  for (const name of [...dlls].sort()) {
    const stat = statSync(join(directory, name));
    hash.update(name).update(String(stat.size)).update(String(stat.mtimeMs));
  }
  return hash.digest("hex").slice(0, ANALYZER_FINGERPRINT_LENGTH);
}

function analyzerComplete(directory: string, dlls: readonly string[]): boolean {
  return (
    existsSync(join(directory, "rust-analyzer.exe")) &&
    dlls.every((name) => existsSync(join(directory, name)))
  );
}

/// Stages an immutable cached copy keyed by the source executable and DLL
/// versions. Concurrent runs reuse the published directory without rewriting
/// it, and a toolchain update produces a new directory instead of mixing DLLs.
export function stageRustAnalyzer(source: string, cacheRoot: string): string {
  const sourceDirectory = dirname(source);
  const dlls = analyzerDllNames(sourceDirectory);
  const directory = join(cacheRoot, analyzerFingerprint(source, sourceDirectory, dlls));
  if (analyzerComplete(directory, dlls)) return directory;

  mkdirSync(cacheRoot, { recursive: true });
  const staging = mkdtempSync(join(cacheRoot, "install-"));
  try {
    const image = readFileSync(source);
    patchStackReserve(image);
    writeFileSync(join(staging, "rust-analyzer.exe"), image);
    for (const name of dlls) {
      copyFileSync(join(sourceDirectory, name), join(staging, name));
    }
    try {
      renameSync(staging, directory);
    } catch (error) {
      if (!analyzerComplete(directory, dlls)) throw error;
    }
    return directory;
  } finally {
    rmSync(staging, { recursive: true, force: true });
  }
}

/// Reports a failed or missing rustup lookup before falling back to the
/// stock analyzer, so a later stack overflow points at the skipped patch.
export function resolveRustAnalyzer(locate: () => string): string | undefined {
  let source: string;
  try {
    source = locate().trim();
  } catch (error) {
    const detail = error instanceof Error ? error.message : String(error);
    console.warn(
      `Architecture check: "rustup which rust-analyzer" failed (${detail}); using the rust-analyzer on PATH without the Windows stack-reserve patch.`,
    );
    return undefined;
  }
  if (source.length === 0 || !existsSync(source)) {
    console.warn(
      `Architecture check: "rustup which rust-analyzer" returned no analyzer at "${source}"; using the rust-analyzer on PATH without the Windows stack-reserve patch.`,
    );
    return undefined;
  }
  return source;
}

function prepareRustAnalyzer(): string | undefined {
  if (process.platform !== "win32") return undefined;
  const source = resolveRustAnalyzer(() =>
    execFileSync("rustup", ["which", "rust-analyzer"], { encoding: "utf8" }),
  );
  if (source === undefined) return undefined;
  return stageRustAnalyzer(source, join(cache, "rust-analyzer"));
}

/// Puts the cached analyzer ahead of the inherited PATH, including when the
/// environment spells the key `Path` instead of `PATH`.
export function prependAnalyzerPath(
  environment: NodeJS.ProcessEnv,
  analyzer: string | undefined,
): NodeJS.ProcessEnv {
  const result = { ...environment };
  if (analyzer === undefined) return result;
  const pathKey = Object.keys(result).find((key) => key.toLowerCase() === "path") ?? "PATH";
  const inherited = result[pathKey];
  result[pathKey] = inherited ? `${analyzer}${delimiter}${inherited}` : analyzer;
  return result;
}

function toolEnvironment(): NodeJS.ProcessEnv {
  return prependAnalyzerPath(process.env, prepareRustAnalyzer());
}

function install(binary: string): void {
  mkdirSync(cache, { recursive: true });
  const staging = mkdtempSync(join(cache, "install-"));
  const source = join(staging, "source");
  try {
    execFileSync("git", gitInitArgs(source), { stdio: "inherit" });
    execFileSync("git", ["fetch", "--quiet", "--depth=1", repository, revision], {
      cwd: source,
      stdio: "inherit",
    });
    execFileSync("git", ["checkout", "--quiet", "--detach", "FETCH_HEAD"], {
      cwd: source,
      stdio: "inherit",
    });
    execFileSync("git", ["apply", "--unidiff-zero", patch], { cwd: source, stdio: "inherit" });
    execFileSync("cargo", ["install", "--locked", "--path", source, "--root", staging], {
      cwd: root,
      stdio: "inherit",
    });
    try {
      renameSync(join(staging, "bin", executable), binary);
    } catch (error) {
      if (!existsSync(binary)) throw error;
    }
  } finally {
    rmSync(staging, { recursive: true, force: true });
  }
}

function main(args: string[]): number {
  const build = createHash("sha256").update(revision).update(readFileSync(patch)).digest("hex");
  const binary = join(cache, `${build}-${executable}`);
  if (!existsSync(binary)) install(binary);

  const result = spawnSync(binary, args, {
    cwd: root,
    stdio: "inherit",
    env: toolEnvironment(),
  });
  if (result.error) throw result.error;
  return result.status ?? 1;
}

if (import.meta.main) {
  try {
    const [, , ...args] = process.argv;
    process.exitCode = main(args);
  } catch (error) {
    console.error("Architecture check failed", error);
    process.exitCode = 1;
  }
}

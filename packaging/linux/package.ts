// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only


import { chmodSync, copyFileSync, mkdirSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";

export const repoRoot = resolve(import.meta.dirname, "..", "..");

export const EXECUTABLE = 0o755;
export const READABLE = 0o644;

export function workspaceVersion(): string {
  const manifest = readFileSync(join(repoRoot, "Cargo.toml"), "utf8");
  const version = /^version = "(.*)"$/m.exec(manifest)?.[1];
  if (version === undefined) {
    throw new Error("Cargo.toml declares no workspace version");
  }
  return version;
}

export function distributionVersion(version = workspaceVersion()): string {
  return version.replace(/^(\d+\.\d+\.\d+)-/u, "$1~").replaceAll("-", ".");
}

export function copyInto(source: string, target: string, mode: number): void {
  mkdirSync(dirname(target), { recursive: true });
  copyFileSync(source, target);
  chmodSync(target, mode);
}

export function argument(value: string | undefined, name: string): string {
  if (value === undefined) {
    throw new Error(`missing argument: ${name}`);
  }
  return value;
}

export function requireTrue(condition: boolean, message: string): void {
  if (!condition) {
    throw new Error(message);
  }
}

export type Architecture = "x86_64" | "aarch64";

export function binaryArchitecture(binary: string): Architecture {
  const header = readFileSync(binary).subarray(0, ELF_IDENT_SIZE);
  const machine = header.readUInt16LE(ELF_MACHINE_OFFSET);
  if (machine === ELF_MACHINE_X86_64) {
    return "x86_64";
  }
  if (machine === ELF_MACHINE_AARCH64) {
    return "aarch64";
  }
  throw new Error(`unsupported ELF machine: ${machine.toString(HEX_RADIX)}`);
}

const ELF_IDENT_SIZE = 20;
const ELF_MACHINE_OFFSET = 18;
const ELF_MACHINE_X86_64 = 62;
const ELF_MACHINE_AARCH64 = 183;
const HEX_RADIX = 16;

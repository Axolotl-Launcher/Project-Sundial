// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

// Rust source helpers for the desktop lifecycle registry check: tracked
// production files, hook symbol parsing, declaration lookup, and bounded
// function-body extraction for unbounded wait points.

import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const EXCLUDED_SEGMENTS: ReadonlySet<string> = new Set([
  "tests",
  "vendor",
  "node_modules",
  "target",
  "dist",
  ".git",
]);
const TEST_MODULE_FILE = "tests.rs";
const IDENTIFIER = /^[A-Za-z_][A-Za-z0-9_]*$/;
const DECLARATION = /\b(?:struct|enum)\s+([A-Za-z_][A-Za-z0-9_]*)/g;
const NOT_FOUND = -1;
const TWO = 2;
const THREE = 3;
const SIX = 6;

export interface ParsedSymbol {
  readonly path: string | null;
  readonly ownerType: string | null;
  readonly name: string;
}

export type WaitKind = "join" | "wait_while" | "await";

export const WAIT_KINDS: readonly WaitKind[] = ["join", "wait_while", "await"];

const WAIT_PATTERNS: Readonly<Record<WaitKind, RegExp>> = {
  join: /\.join\s*\(/,
  wait_while: /\.wait_while\s*\(/,
  await: /\.await\b/,
};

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

/// Parses `fn`, `Type::fn`, `path::fn`, or `path::Type::fn`.
export function parseSymbol(symbol: string): ParsedSymbol | null {
  const parts = symbol.split("::");
  if (parts.some((part) => part.length === 0)) {
    return null;
  }
  const name = parts[parts.length - 1];
  if (name === undefined || !IDENTIFIER.test(name)) {
    return null;
  }
  if (parts.length === 1) {
    return { path: null, ownerType: null, name };
  }
  const first = parts[0];
  if (first === undefined) {
    return null;
  }
  if (first.includes("/") || first.endsWith(".rs")) {
    if (parts.length > THREE) {
      return null;
    }
    const ownerType = parts.length === THREE ? parts[1] : null;
    if (ownerType !== null && ownerType !== undefined && !IDENTIFIER.test(ownerType)) {
      return null;
    }
    return { path: first, ownerType: ownerType ?? null, name };
  }
  if (parts.length !== TWO || !IDENTIFIER.test(first)) {
    return null;
  }
  return { path: null, ownerType: first, name };
}

function escapeRegExp(text: string): string {
  return text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function blankRange(output: string[], start: number, end: number): void {
  for (let index = start; index < end; index += 1) {
    if (output[index] !== "\n") {
      output[index] = " ";
    }
  }
}

function lineCommentEnd(source: string, index: number): number {
  const end = source.indexOf("\n", index);
  return end === NOT_FOUND ? source.length : end;
}

function blockCommentEnd(source: string, index: number): number {
  let depth = 1;
  let cursor = index + TWO;
  while (cursor < source.length && depth > 0) {
    if (source[cursor] === "/" && source[cursor + 1] === "*") {
      depth += 1;
      cursor += TWO;
    } else if (source[cursor] === "*" && source[cursor + 1] === "/") {
      depth -= 1;
      cursor += TWO;
    } else {
      cursor += 1;
    }
  }
  return cursor;
}

function rawStringEnd(source: string, index: number): number | null {
  let cursor = index + 1;
  while (source[cursor] === "#") {
    cursor += 1;
  }
  if (source[cursor] !== '"') {
    return null;
  }
  const hashes = cursor - index - 1;
  const closing = `"${"#".repeat(hashes)}`;
  const end = source.indexOf(closing, cursor + 1);
  return end === NOT_FOUND ? source.length : end + closing.length;
}

function stringEnd(source: string, index: number): number {
  let cursor = index + 1;
  while (cursor < source.length) {
    if (source[cursor] === "\\") {
      cursor += TWO;
    } else if (source[cursor] === '"') {
      return cursor + 1;
    } else {
      cursor += 1;
    }
  }
  return cursor;
}

function charLiteralEnd(source: string, index: number): number | null {
  const next = source[index + 1];
  if (next === "\\") {
    const end = source.indexOf("'", index + TWO);
    if (end !== NOT_FOUND && end - index <= SIX) {
      return end + 1;
    }
    return null;
  }
  if (source[index + TWO] === "'") {
    return index + THREE;
  }
  return null;
}

/// Replaces comments, strings and character literals with spaces while keeping
/// every index and newline in place, so brace matching stays aligned.
export function stripRustNoise(source: string): string {
  const output = source.split("");
  let index = 0;
  while (index < source.length) {
    const char = source[index];
    const next = source[index + 1];
    if (char === "/" && next === "/") {
      const end = lineCommentEnd(source, index);
      blankRange(output, index, end);
      index = end;
    } else if (char === "/" && next === "*") {
      const end = blockCommentEnd(source, index);
      blankRange(output, index, end);
      index = end;
    } else if (char === "r" && (next === '"' || next === "#")) {
      const end = rawStringEnd(source, index);
      if (end !== null) {
        blankRange(output, index, end);
        index = end;
      } else {
        index += 1;
      }
    } else if (char === '"') {
      const end = stringEnd(source, index);
      blankRange(output, index, end);
      index = end;
    } else if (char === "'") {
      const end = charLiteralEnd(source, index);
      if (end !== null) {
        blankRange(output, index, end);
        index = end;
      } else {
        index += 1;
      }
    } else {
      index += 1;
    }
  }
  return output.join("");
}

function functionPattern(name: string): RegExp {
  return new RegExp(`\\bfn\\s+${escapeRegExp(name)}\\s*[<(]`);
}

export function hasFunction(source: string, name: string): boolean {
  return functionPattern(name).test(stripRustNoise(source));
}

export function hasType(source: string, name: string): boolean {
  const clean = stripRustNoise(source);
  const declaration = new RegExp(`\\b(?:struct|enum|trait|union)\\s+${escapeRegExp(name)}\\b`);
  if (declaration.test(clean)) {
    return true;
  }
  return new RegExp(`\\bimpl\\b[^{}]{0,300}\\b${escapeRegExp(name)}\\b`).test(clean);
}

export function declaredTypes(source: string): string[] {
  const names: string[] = [];
  const clean = stripRustNoise(source);
  for (const match of clean.matchAll(DECLARATION)) {
    const name = match[1];
    if (name !== undefined) {
      names.push(name);
    }
  }
  return names;
}

/// Returns the cleaned body of the first `fn name` in the source, or null.
export function functionBody(source: string, name: string): string | null {
  const clean = stripRustNoise(source);
  const match = functionPattern(name).exec(clean);
  if (match === null) {
    return null;
  }
  const open = clean.indexOf("{", match.index + match[0].length);
  if (open === NOT_FOUND) {
    return null;
  }
  let depth = 0;
  for (let index = open; index < clean.length; index += 1) {
    const char = clean[index];
    if (char === "{") {
      depth += 1;
    } else if (char === "}") {
      depth -= 1;
      if (depth === 0) {
        return clean.slice(open + 1, index);
      }
    }
  }
  return null;
}

export function hasWait(body: string, kind: WaitKind): boolean {
  return WAIT_PATTERNS[kind].test(body);
}

export function readSource(root: string, file: string): string {
  return readFileSync(join(root, file), "utf8");
}

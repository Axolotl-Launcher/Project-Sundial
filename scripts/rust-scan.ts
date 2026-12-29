// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

// Lightweight Rust scanning for the pull request guardrails: public function
// spans, test and trait regions, and the `// no-trace:` annotation.

import { stripRustNoise } from "./lifecycle-rust.ts";

export interface RustFunction {
  readonly name: string;
  readonly startLine: number;
  readonly endLine: number;
  readonly body: string;
  readonly isPublic: boolean;
  readonly inTrait: boolean;
  readonly inTest: boolean;
}

export type LineRange = readonly [number, number];

const TWO = 2;
const NONE = -1;
const FN_DECL =
  /\b(?:(pub(?:\(crate\))?)\s+)?(?:const\s+)?(?:async\s+)?(?:unsafe\s+)?(?:extern\s+(?:"[^"]*"\s+)?)?fn\s+([A-Za-z_][A-Za-z0-9_]*)/g;
const CFG_TEST = /#\[\s*cfg\s*\(\s*test\s*\)\s*\]/g;
const TEST_ATTR = /#\[\s*(?:[a-z_][a-z0-9_]*::)*test\s*\]/g;
const TRAIT_DECL = /\b(?:pub(?:\([^)]*\))?\s+)?(?:unsafe\s+)?trait\s+[A-Za-z_][A-Za-z0-9_]*/g;
const NO_TRACE = /^\s*\/\/\s*no-trace:\s*(.*)$/;

function lineStarts(text: string): number[] {
  const starts = [0];
  for (let index = 0; index < text.length; index += 1) {
    if (text[index] === "\n") {
      starts.push(index + 1);
    }
  }
  return starts;
}

function lineAt(starts: readonly number[], offset: number): number {
  let low = 0;
  let high = starts.length - 1;
  while (low < high) {
    const mid = Math.ceil((low + high) / TWO);
    if ((starts[mid] ?? 0) <= offset) {
      low = mid;
    } else {
      high = mid - 1;
    }
  }
  return low + 1;
}

function braceEnd(clean: string, open: number): number {
  let depth = 0;
  for (let index = open; index < clean.length; index += 1) {
    const char = clean[index];
    if (char === "{") {
      depth += 1;
    } else if (char === "}") {
      depth -= 1;
      if (depth === 0) {
        return index;
      }
    }
  }
  return clean.length - 1;
}

/// Finds the first `{` or `;` after `from`; returns the brace index or -1.
function itemOpen(clean: string, from: number): number {
  for (let index = from; index < clean.length; index += 1) {
    const char = clean[index];
    if (char === "{") {
      return index;
    }
    if (char === ";") {
      return NONE;
    }
  }
  return NONE;
}

function attributeRanges(clean: string, pattern: RegExp): LineRange[] {
  const starts = lineStarts(clean);
  const ranges: LineRange[] = [];
  for (const match of clean.matchAll(pattern)) {
    const from = match.index + match[0].length;
    const open = itemOpen(clean, from);
    const end = open < 0 ? from : braceEnd(clean, open);
    ranges.push([lineAt(starts, match.index), lineAt(starts, end)]);
  }
  return ranges;
}

/// Line ranges of `#[cfg(test)]` and `#[test]` items.
export function testLineRanges(source: string): LineRange[] {
  const clean = stripRustNoise(source);
  return [...attributeRanges(clean, CFG_TEST), ...attributeRanges(clean, TEST_ATTR)];
}

function traitRanges(clean: string): LineRange[] {
  return attributeRanges(clean, TRAIT_DECL);
}

function inRanges(ranges: readonly LineRange[], line: number): boolean {
  return ranges.some(([start, end]) => line >= start && line <= end);
}

export function isTestLine(ranges: readonly LineRange[], line: number): boolean {
  return inRanges(ranges, line);
}

/// Lists every function with a body; `isPublic` marks `pub` and `pub(crate)`.
export function rustFunctions(source: string): RustFunction[] {
  const clean = stripRustNoise(source);
  const starts = lineStarts(clean);
  const traits = traitRanges(clean);
  const tests = testLineRanges(source);
  const functions: RustFunction[] = [];
  for (const match of clean.matchAll(FN_DECL)) {
    const name = match[2];
    if (name === undefined) {
      continue;
    }
    const open = itemOpen(clean, match.index + match[0].length);
    if (open < 0) {
      continue;
    }
    const end = braceEnd(clean, open);
    const startLine = lineAt(starts, match.index);
    functions.push({
      name,
      startLine,
      endLine: lineAt(starts, end),
      body: clean.slice(open + 1, end),
      isPublic: match[1] !== undefined,
      inTrait: inRanges(traits, startLine),
      inTest: inRanges(tests, startLine),
    });
  }
  return functions;
}

export function escapeRegExp(text: string): string {
  return text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

/// True when a `// no-trace: <reason>` comment sits directly above `startLine`,
/// optionally separated by attributes or other comment lines.
export function hasNoTraceAbove(lines: readonly string[], startLine: number): boolean {
  for (let index = startLine - TWO; index >= 0; index -= 1) {
    const line = lines[index] ?? "";
    const trace = NO_TRACE.exec(line);
    if (trace !== null) {
      const reason = (trace[1] ?? "").trim();
      return reason.length > 0 && reason !== "<reason>";
    }
    const trimmed = line.trim();
    if (!trimmed.startsWith("#[") && !trimmed.startsWith("//")) {
      return false;
    }
  }
  return false;
}

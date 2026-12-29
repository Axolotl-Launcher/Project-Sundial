// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

// Rust lexing and span helpers for the parameter registry scanner.
//
// One pass builds two views of a file with stable offsets: `code` has comments
// and string literals blanked, `uncommented` keeps string literals so a
// constant's value can be compared with the source expression. Helpers here
// find `#[cfg(test)]` item spans and the offsets of top-level tokens.

const QUOTE = '"';
const APOSTROPHE = "'";
const SLASH = "/";
const STAR = "*";
const BACKSLASH = "\\";
const NEWLINE = "\n";
const SPACE = " ";
const EMPTY = "";
const HASH = "#";
const NEXT = 1;
const TWO = 2;
const OPENING_QUOTE = 1;
const NOT_FOUND = -1;
const HEX_ESCAPE_LENGTH = 3;
const DOC_PREFIX = "///";
const DOC_PREFIX_LENGTH = 3;
const WHITESPACE_RUN = /\s+/g;
const LINE_SPLIT = "\n";
const BYTE_PREFIXES = ["b", "c"];
const CFG_TEST = /#\[\s*cfg\s*\(\s*test\s*\)\s*\]/g;

export interface Span {
  readonly start: number;
  readonly end: number;
}

export interface StringLiteral {
  readonly start: number;
  readonly end: number;
  readonly value: string;
}

export interface Lexed {
  readonly code: string;
  readonly uncommented: string;
  readonly strings: StringLiteral[];
}

function charAt(text: string, index: number): string {
  return text.charAt(index);
}

function isIdentifierChar(char: string): boolean {
  return char !== EMPTY && /[A-Za-z0-9_]/.test(char);
}

export function blankRange(chars: string[], from: number, to: number): void {
  for (let index = from; index < to; index += 1) {
    if (chars[index] !== NEWLINE) {
      chars[index] = SPACE;
    }
  }
}

/// Splits a raw string starting at `start` into its inner text and end offset.
function rawStringParts(
  text: string,
  start: number,
): { contentStart: number; end: number; value: string } | null {
  if (isIdentifierChar(charAt(text, start - NEXT))) {
    return null;
  }
  let cursor = start;
  const first = charAt(text, cursor);
  if (BYTE_PREFIXES.includes(first)) {
    cursor += NEXT;
  }
  if (charAt(text, cursor) !== "r") {
    return null;
  }
  cursor += NEXT;
  let hashes = 0;
  while (charAt(text, cursor) === HASH) {
    hashes += 1;
    cursor += NEXT;
  }
  if (charAt(text, cursor) !== QUOTE) {
    return null;
  }
  const contentStart = cursor + OPENING_QUOTE;
  const closing = QUOTE + HASH.repeat(hashes);
  const close = text.indexOf(closing, contentStart);
  if (close === NOT_FOUND) {
    return { contentStart, end: text.length, value: text.slice(contentStart) };
  }
  return {
    contentStart,
    end: close + closing.length,
    value: text.slice(contentStart, close),
  };
}

function stringEnd(text: string, start: number): number {
  let cursor = start + OPENING_QUOTE;
  while (cursor < text.length) {
    const char = charAt(text, cursor);
    if (char === BACKSLASH) {
      cursor += TWO;
      continue;
    }
    if (char === QUOTE) {
      return cursor + OPENING_QUOTE;
    }
    cursor += 1;
  }
  return text.length;
}

function blockCommentEnd(text: string, start: number): number {
  let depth = 1;
  let cursor = start + TWO;
  while (cursor < text.length) {
    const char = charAt(text, cursor);
    const next = charAt(text, cursor + NEXT);
    if (char === SLASH && next === STAR) {
      depth += 1;
      cursor += TWO;
      continue;
    }
    if (char === STAR && next === SLASH) {
      depth -= 1;
      cursor += TWO;
      if (depth === 0) {
        return cursor;
      }
      continue;
    }
    cursor += 1;
  }
  return text.length;
}

/// The end offset of a character literal, or `null` for a lifetime.
function charLiteralEnd(text: string, start: number): number | null {
  let cursor = start + OPENING_QUOTE;
  if (cursor >= text.length) {
    return null;
  }
  if (charAt(text, cursor) === BACKSLASH) {
    cursor += 1;
    const escape = charAt(text, cursor);
    if (escape === "u" && charAt(text, cursor + NEXT) === "{") {
      const close = text.indexOf("}", cursor + TWO);
      if (close === NOT_FOUND) {
        return null;
      }
      cursor = close + 1;
    } else if (escape === "x") {
      cursor += HEX_ESCAPE_LENGTH;
    } else {
      cursor += 1;
    }
  } else {
    const codePoint = text.codePointAt(cursor);
    if (codePoint === undefined) {
      return null;
    }
    cursor += String.fromCodePoint(codePoint).length;
  }
  return charAt(text, cursor) === APOSTROPHE ? cursor + OPENING_QUOTE : null;
}

function commentEnd(text: string, start: number): number {
  const newline = text.indexOf(NEWLINE, start);
  return newline === NOT_FOUND ? text.length : newline;
}

export function lexRust(text: string): Lexed {
  const code = text.split(EMPTY);
  const uncommented = text.split(EMPTY);
  const strings: StringLiteral[] = [];
  let cursor = 0;
  while (cursor < text.length) {
    const char = charAt(text, cursor);
    const next = charAt(text, cursor + NEXT);
    if (char === SLASH && (next === SLASH || next === STAR)) {
      const end = next === SLASH ? commentEnd(text, cursor) : blockCommentEnd(text, cursor);
      blankRange(code, cursor, end);
      blankRange(uncommented, cursor, end);
      cursor = end;
      continue;
    }
    const raw = rawStringParts(text, cursor);
    if (raw !== null) {
      strings.push({ start: cursor, end: raw.end, value: raw.value });
      blankRange(code, cursor, raw.end);
      cursor = raw.end;
      continue;
    }
    if (char === QUOTE) {
      const end = stringEnd(text, cursor);
      strings.push({
        start: cursor,
        end,
        value: text.slice(cursor + OPENING_QUOTE, end - OPENING_QUOTE),
      });
      blankRange(code, cursor, end);
      cursor = end;
      continue;
    }
    if (char === APOSTROPHE) {
      const end = charLiteralEnd(text, cursor);
      if (end !== null) {
        blankRange(code, cursor, end);
        blankRange(uncommented, cursor, end);
        cursor = end;
        continue;
      }
    }
    cursor += 1;
  }
  return { code: code.join(EMPTY), uncommented: uncommented.join(EMPTY), strings };
}

export function mergeSpans(spans: Span[]): Span[] {
  const sorted = [...spans].sort((left, right) => left.start - right.start);
  const merged: Span[] = [];
  for (const span of sorted) {
    const last = merged.at(NOT_FOUND);
    if (last !== undefined && span.start <= last.end) {
      merged[merged.length - 1] = { start: last.start, end: Math.max(last.end, span.end) };
      continue;
    }
    merged.push(span);
  }
  return merged;
}

/// The offset just after the `{...}` block that opens at `open`.
function matchingBrace(code: string, open: number): number {
  let depth = 0;
  for (let cursor = open; cursor < code.length; cursor += 1) {
    const char = charAt(code, cursor);
    if (char === "{") {
      depth += 1;
    } else if (char === "}") {
      depth -= 1;
      if (depth === 0) {
        return cursor;
      }
    }
  }
  return code.length;
}

/// The end offset of the item that follows an attribute ending at `from`.
function itemEnd(code: string, from: number): number {
  let parens = 0;
  let brackets = 0;
  for (let cursor = from; cursor < code.length; cursor += 1) {
    const char = charAt(code, cursor);
    if (char === "(") {
      parens += 1;
    } else if (char === ")") {
      parens -= 1;
    } else if (char === "[") {
      brackets += 1;
    } else if (char === "]") {
      brackets -= 1;
    } else if (parens === 0 && brackets === 0 && char === ";") {
      return cursor + OPENING_QUOTE;
    } else if (parens === 0 && brackets === 0 && char === "{") {
      return Math.min(matchingBrace(code, cursor) + OPENING_QUOTE, code.length);
    }
  }
  return code.length;
}

export function testSpans(code: string): Span[] {
  const spans: Span[] = [];
  for (const match of code.matchAll(CFG_TEST)) {
    spans.push({ start: match.index, end: itemEnd(code, match.index + match[0].length) });
  }
  return mergeSpans(spans);
}

export function inSpans(spans: readonly Span[], offset: number): boolean {
  return spans.some((span) => offset >= span.start && offset < span.end);
}

export function lineAt(text: string, index: number): number {
  let line = 1;
  for (let cursor = 0; cursor < index; cursor += 1) {
    if (charAt(text, cursor) === NEWLINE) {
      line += 1;
    }
  }
  return line;
}

export function normalizeExpression(expression: string): string {
  return expression.replace(WHITESPACE_RUN, " ").trim();
}

/// The offset of `target` at bracket depth zero at or after `from`.
export function topLevel(code: string, from: number, target: string): number {
  let depth = 0;
  for (let cursor = from; cursor < code.length; cursor += 1) {
    const char = charAt(code, cursor);
    if (char === "(" || char === "[" || char === "{") {
      depth += 1;
    } else if (char === ")" || char === "]" || char === "}") {
      depth -= 1;
    } else if (depth === 0 && char === target) {
      return cursor;
    }
  }
  return NOT_FOUND;
}

/// The `///` lines directly above `line`, skipping attributes in between.
export function docComment(text: string, line: number): string {
  const lines = text.split(LINE_SPLIT);
  const parts: string[] = [];
  for (let index = line - TWO; index >= 0; index -= 1) {
    const trimmed = (lines[index] ?? EMPTY).trim();
    if (trimmed.startsWith(DOC_PREFIX)) {
      parts.unshift(trimmed.slice(DOC_PREFIX_LENGTH).trim());
      continue;
    }
    if (trimmed.startsWith("#[")) {
      continue;
    }
    break;
  }
  return normalizeExpression(parts.join(" "));
}

export function isGenericConst(code: string, offset: number): boolean {
  let cursor = offset - NEXT;
  while (cursor >= 0 && /\s/.test(charAt(code, cursor))) {
    cursor -= 1;
  }
  const previous = charAt(code, cursor);
  return previous === "<" || previous === ",";
}

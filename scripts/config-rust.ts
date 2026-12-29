// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

// Rust source scanning for the parameter registry.
//
// `config-rust-lexer.ts` provides the two blanked views of a file and the
// span helpers. Test-only items (`#[cfg(test)]`) are blanked from both views
// before constants and inline literals are collected here.

import {
  type Lexed,
  type Span,
  type StringLiteral,
  blankRange,
  docComment,
  inSpans,
  isGenericConst,
  lexRust,
  lineAt,
  mergeSpans,
  normalizeExpression,
  testSpans,
  topLevel,
} from "./config-rust-lexer.ts";

const EMPTY = "";
const NOT_FOUND = -1;
const OPENING_QUOTE = 1;

export type ParameterKind = "duration" | "number" | "url" | "text" | "array";

export const PARAMETER_KINDS: readonly ParameterKind[] = [
  "duration",
  "number",
  "url",
  "text",
  "array",
];

/// Underscore-separated name parts that mark a constant as a tunable parameter.
export const PARAMETER_TOKENS: ReadonlySet<string> = new Set([
  "TIMEOUT", "TIMEOUTS", "INTERVAL", "INTERVALS", "DELAY", "DELAYS", "TTL",
  "TICK", "DEBOUNCE", "COOLDOWN", "POLL", "POLLS", "PERIOD", "PERIODS",
  "FREQUENCY", "DURATION", "DURATIONS", "DEADLINE", "EXPIRY", "WAIT", "WAITS",
  "BACKOFF", "SECONDS", "MILLISECONDS", "MICROS", "NANOS", "MS", "SECS",
  "GRACE", "HOLD", "LIMIT", "LIMITS", "MAX", "MAXIMUM", "MIN", "MINIMUM",
  "CAP", "CAPS", "SIZE", "SIZES", "BYTES", "CAPACITY", "WINDOW", "WINDOWS",
  "THRESHOLD", "THRESHOLDS", "QUOTA", "CHUNK", "CHUNKS", "BUFFER", "BUFFERS",
  "PAGE", "PAGES", "LENGTH", "LINES", "ITEMS", "COUNT", "COUNTS", "DEPTH",
  "MIB", "KIB", "GIB", "CHARS", "FILES", "BATCH", "BATCHES", "URL", "URLS",
  "HOST", "HOSTS", "PORT", "PORTS", "ENDPOINT", "ENDPOINTS", "DOMAIN",
  "ORIGIN", "AGENT", "USER_AGENT", "CONNECTIONS", "CONCURRENCY", "THREADS",
  "WORKERS", "PARALLEL", "SAMPLE", "SAMPLES", "PROBES", "HANDSHAKES", "RETRY",
  "RETRIES", "RECOVERIES", "ATTEMPTS", "RATE", "RATES", "SPEED", "SPEEDS",
  "SLOTS", "BUDGET", "CACHE", "FACTOR", "SCALE", "RATIO", "STEP", "DIVISOR",
  "NUMERATOR", "DENOMINATOR", "FLOOR", "MARGIN",
]);

const DURATION_TYPES: ReadonlySet<string> = new Set([
  "Duration",
  "std::time::Duration",
  "core::time::Duration",
]);

const NUMBER_TYPES: ReadonlySet<string> = new Set([
  "u8", "u16", "u32", "u64", "u128", "usize",
  "i8", "i16", "i32", "i64", "i128", "isize",
  "f32", "f64",
  "NonZeroU8", "NonZeroU16", "NonZeroU32", "NonZeroU64", "NonZeroU128",
  "NonZeroUsize", "NonZeroI8", "NonZeroI16", "NonZeroI32", "NonZeroI64",
  "NonZeroI128", "NonZeroIsize",
  "AtomicU8", "AtomicU16", "AtomicU32", "AtomicU64", "AtomicUsize",
  "AtomicI8", "AtomicI16", "AtomicI32", "AtomicI64", "AtomicIsize",
]);

const NUMBER_ARRAY_TYPE =
  /^\[\s*(?:u8|u16|u32|u64|usize|i32|i64|f32|f64)\s*;\s*\d+\s*\]$/;
const STRING_TYPES = /^(?:&(?:\s*'static\s+)?str|String)$/;
const RAW_STRING = /^(?:b|c)?r(#*)"([\s\S]*)"\1$/;
const STRING_LITERAL = /^b?"([\s\S]*)"$/;
const CONST_PATTERN = /\bconst\s+([A-Za-z_][A-Za-z0-9_]*)\s*:/g;
const DURATION_CALL =
  /\b(?:(?:std|core)::time::)?Duration::from_(?:secs_f32|secs_f64|millis_f32|millis_f64|secs|millis|micros|nanos|mins|hours|days|weeks)\(\s*(\d[\d_]*(?:\.\d[\d_]*)?)\s*\)/g;
const SEMAPHORE_CALL = /\bSemaphore::(?:const_)?new\(\s*(\d[\d_]*)\s*\)/g;
const BARE_SCHEMES: ReadonlySet<string> = new Set(["http://", "https://"]);

export interface RustConstant {
  readonly file: string;
  readonly name: string;
  readonly type: string;
  readonly value: string;
  readonly line: number;
  readonly doc: string;
}

export interface InlineLiteral {
  readonly file: string;
  readonly line: number;
  readonly text: string;
  /// The enclosing `const` item when the literal sits in its initializer.
  readonly constName: string | null;
}

export interface RustScan {
  readonly constants: RustConstant[];
  readonly durations: InlineLiteral[];
  readonly semaphores: InlineLiteral[];
  readonly urls: InlineLiteral[];
}

interface ConstSpan extends Span {
  readonly name: string;
}

function collectConstants(
  file: string,
  original: string,
  lexed: Lexed,
): { constants: RustConstant[]; spans: ConstSpan[] } {
  const constants: RustConstant[] = [];
  const spans: ConstSpan[] = [];
  for (const match of lexed.code.matchAll(CONST_PATTERN)) {
    if (isGenericConst(lexed.code, match.index)) {
      continue;
    }
    const name = match[1] ?? EMPTY;
    const typeStart = match.index + match[0].length;
    const equals = topLevel(lexed.code, typeStart, "=");
    const valueEnd = equals === NOT_FOUND ? NOT_FOUND : topLevel(lexed.code, equals + 1, ";");
    if (equals === NOT_FOUND || valueEnd === NOT_FOUND) {
      continue;
    }
    const type = normalizeExpression(lexed.code.slice(typeStart, equals));
    const value = normalizeExpression(lexed.uncommented.slice(equals + 1, valueEnd));
    if (value === EMPTY) {
      continue;
    }
    const line = lineAt(original, match.index);
    constants.push({
      file,
      name,
      type,
      value,
      line,
      doc: docComment(original, line),
    });
    spans.push({ start: match.index, end: valueEnd + OPENING_QUOTE, name });
  }
  return { constants, spans };
}

function isUrlText(content: string): boolean {
  const hasScheme = content.startsWith("http://") || content.startsWith("https://");
  return hasScheme && !BARE_SCHEMES.has(content);
}

function isUrlLiteral(value: string): boolean {
  const match = RAW_STRING.exec(value) ?? STRING_LITERAL.exec(value);
  return isUrlText(match?.[1] ?? EMPTY);
}

export function isParameterName(name: string): boolean {
  return name.split("_").some((part) => PARAMETER_TOKENS.has(part));
}

/// Durations, numeric arrays, and URL strings are parameters by type or value;
/// other numbers and strings need a parameter-shaped name.
export function classifyConstant(
  constant: Pick<RustConstant, "name" | "type" | "value">,
): ParameterKind | null {
  if (DURATION_TYPES.has(constant.type)) {
    return "duration";
  }
  if (NUMBER_ARRAY_TYPE.test(constant.type)) {
    return "array";
  }
  if (STRING_TYPES.test(constant.type)) {
    if (isUrlLiteral(constant.value)) {
      return "url";
    }
    return constant.name.includes("USER_AGENT") ? "text" : null;
  }
  if (!isParameterName(constant.name)) {
    return null;
  }
  return NUMBER_TYPES.has(constant.type) ? "number" : null;
}

function enclosingConst(spans: readonly ConstSpan[], offset: number): string | null {
  let found: string | null = null;
  let width = Number.POSITIVE_INFINITY;
  for (const span of spans) {
    if (offset > span.start && offset < span.end && span.end - span.start < width) {
      found = span.name;
      width = span.end - span.start;
    }
  }
  return found;
}

function literalMatches(
  file: string,
  text: string,
  code: string,
  pattern: RegExp,
  skip: readonly Span[],
  constSpans: readonly ConstSpan[],
): InlineLiteral[] {
  const matches: InlineLiteral[] = [];
  for (const match of code.matchAll(pattern)) {
    if (inSpans(skip, match.index)) {
      continue;
    }
    matches.push({
      file,
      line: lineAt(text, match.index),
      text: normalizeExpression(match[0]),
      constName: enclosingConst(constSpans, match.index),
    });
  }
  return matches;
}

function inlineUrls(
  file: string,
  text: string,
  strings: readonly StringLiteral[],
  skip: readonly Span[],
): InlineLiteral[] {
  const urls: InlineLiteral[] = [];
  for (const literal of strings) {
    const content = literal.value;
    if (isUrlText(content) && !inSpans(skip, literal.start)) {
      urls.push({ file, line: lineAt(text, literal.start), text: `"${content}"`, constName: null });
    }
  }
  return urls;
}

/// Scans one Rust source file for constants and inline tunable literals.
export function scanRust(file: string, text: string): RustScan {
  const lexed = lexRust(text);
  const spans = testSpans(lexed.code);
  const chars = lexed.code.split(EMPTY);
  for (const span of spans) {
    blankRange(chars, span.start, span.end);
  }
  const production = chars.join(EMPTY);
  const { constants, spans: constSpans } = collectConstants(
    file,
    text,
    { code: production, uncommented: lexed.uncommented, strings: lexed.strings },
  );
  const constSpanList: Span[] = constSpans.map(({ start, end }) => ({ start, end }));
  const urlSkip = mergeSpans([...spans, ...constSpanList]);
  return {
    constants,
    durations: literalMatches(file, text, production, DURATION_CALL, spans, constSpans),
    semaphores: literalMatches(file, text, production, SEMAPHORE_CALL, spans, constSpans),
    urls: inlineUrls(file, text, lexed.strings, urlSkip),
  };
}

/// The content of a string literal expression, or `null` when it is not one.
export function stringContent(value: string): string | null {
  const match = RAW_STRING.exec(value) ?? STRING_LITERAL.exec(value);
  return match?.[1] ?? null;
}

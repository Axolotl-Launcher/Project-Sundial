// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

// Counting primitives shared by the ratchet catalogue.
//
// These functions answer "how many" and "where"; the catalogue decides which
// of them are ceilings, floors or coverage placeholders.

import { findLines } from "./ratchet-rust.ts";
import {
  filesWithExtension,
  productionRustFiles,
  rustFilesUnder,
} from "./ratchet-snapshot.ts";
import type { RepositorySnapshot } from "./ratchet-snapshot.ts";
import type { MetricValue, Offender } from "./ratchet-types.ts";

const EMPTY: MetricValue = { actual: 0, offenders: [] };
const NEWLINE = "\n";
const EMPTY_STRING = "";
const COMMENT_PREFIX = "#";
const SKILLS_PREFIX = ".agents/skills/";
const LOCKFILES = new Set(["Cargo.lock", "pnpm-lock.yaml"]);
export const DESLOP_FILE = ".deslop-please.allow";

export const TEST_ATTRIBUTE = "#\\[(?:tokio::|gpui::)?test\\b";
export const COMPAT_ATTRIBUTE =
  "#\\s*\\[\\s*(?:(?:::\\s*)?axlauncher_attributes\\s*::\\s*)?compat\\s*\\(";
export const ALLOW_EXPECT = "#\\s*!?\\[[^\\]]*\\b(?:allow|expect)\\s*\\(";
export const EXPECT_ATTRIBUTE = "#\\s*!?\\[[^\\]]*\\bexpect\\s*\\(";
export const IGNORE_ATTRIBUTE = "#\\[ignore";
export const UNSAFE_TOKEN = "\\bunsafe\\b";
export const UNSAFE_ATTRIBUTE = "#\\[unsafe\\s*\\(";
export const UNSAFE_BLOCK = "\\bunsafe\\s*\\{";
export const UNSAFE_SIGNATURE = "\\bunsafe\\s+(?:fn|impl|trait|extern)\\b";
export const UNWRAP_CALL = "\\.unwrap\\s*\\(";
export const EXPECT_CALL = "\\.expect\\s*\\(";
export const PANIC_CALL = "\\bpanic!\\s*\\(";
export const TODO_CALL = "\\btodo!\\s*\\(";
export const UNIMPLEMENTED_CALL = "\\bunimplemented!\\s*\\(";
export const UNREACHABLE_CALL = "\\bunreachable!\\s*\\(";
export const DEBT_MARKERS =
  "\\b(?:" +
  ["TO" + "DO", "FIX" + "ME", "HA" + "CK", "X" + "XX"].join("|") +
  ")\\b";
export const FRONTEND_CLIPPING_CALL =
  "\\.(?:overflow_hidden|overflow_y_scrollbar|overflow_y_scroll|overflow_x_scrollbar|overflow_x_scroll|overflow_scroll)\\s*\\(";
/// Method syntax (.open_dialog() and qualified trait-function syntax
/// (WindowExt::open_dialog() both open a raw dialog.
export const RAW_DIALOG_OPEN =
  "(?:\\.|::)\\s*(?:open_dialog|open_alert_dialog)\\s*\\(";
/// The only functions allowed to open a raw dialog: the quiet dialog
/// helpers themselves and the fullscreen image preview. Raw calls elsewhere
/// in these files still count, matching the ui_focus_rings policy test.
const RAW_DIALOG_SITES: ReadonlyMap<string, readonly string[]> = new Map([
  [
    "frontend/ui/src/overlays.rs",
    ["open_quiet_dialog", "open_quiet_confirmation"],
  ],
  ["frontend/content-render/src/image_preview.rs", ["open"]],
]);

export const FILE_THRESHOLD_400 = 400;
export const FILE_THRESHOLD_450 = 450;
export const FILE_THRESHOLD_480 = 480;
const QUALIFIER_SEPARATOR_LENGTH = 2;

function scan(
  snapshot: RepositorySnapshot,
  files: readonly string[],
  source: string,
  stripped: boolean,
): MetricValue {
  const offenders: Offender[] = [];
  let actual = 0;
  for (const file of files) {
    const text = stripped ? snapshot.strippedRust(file) : snapshot.readText(file);
    const lines = findLines(text, source);
    actual += lines.length;
    offenders.push(...lines.map((line) => ({ path: file, line })));
  }
  return { actual, offenders };
}

export function allRust(snapshot: RepositorySnapshot): readonly string[] {
  return filesWithExtension(snapshot, ".rs");
}

export function testRust(snapshot: RepositorySnapshot): readonly string[] {
  return allRust(snapshot).filter((file) => file.startsWith("tests/"));
}

export function scanMetric(
  selector: (snapshot: RepositorySnapshot) => readonly string[],
  source: string,
  stripped: boolean,
): (snapshot: RepositorySnapshot) => MetricValue {
  return (snapshot) => scan(snapshot, selector(snapshot), source, stripped);
}

export function productMetric(
  source: string,
): (snapshot: RepositorySnapshot) => MetricValue {
  return (snapshot) => scan(snapshot, productionRustFiles(snapshot), source, true);
}

export function frontendClippingCalls(
  snapshot: RepositorySnapshot,
): MetricValue {
  const files = productionRustFiles(snapshot).filter((file) =>
    file.startsWith("frontend/"),
  );
  return scan(snapshot, files, FRONTEND_CLIPPING_CALL, true);
}

export function rawDialogOpens(snapshot: RepositorySnapshot): MetricValue {
  return callsOutside(snapshot, ["frontend/"], RAW_DIALOG_OPEN, RAW_DIALOG_SITES);
}

function callsOutside(
  snapshot: RepositorySnapshot,
  roots: readonly string[],
  calls: string,
  exceptions: ReadonlyMap<string, readonly string[]>,
): MetricValue {
  const offenders: Offender[] = [];
  for (const file of productionRustFiles(snapshot).filter((file) => roots.some((root) => file.startsWith(root)))) {
    const text = snapshot.strippedRust(file);
    const allowed = allowedFunctionRanges(text, exceptions.get(file));
    for (const line of findLines(text, calls)) {
      if (!allowed.some(([start, end]) => line >= start && line <= end)) {
        offenders.push({ path: file, line });
      }
    }
  }
  return { actual: offenders.length, offenders };
}

const DESKTOP_CORE = "backend/core/src/desktop.rs";
const DESKTOP_LIFECYCLE = "backend/core/src/desktop/events/lifecycle.rs";
const FRONTEND_APP = "frontend/app/src/";
const HOST_ENTRY = "host/entry/src/";
const CALL = String.raw`(?:\.|::)\s*`;

export function desktopRawRuntimeWaits(snapshot: RepositorySnapshot): MetricValue {
  return callsOutside(snapshot, ["backend/core/src/", FRONTEND_APP, HOST_ENTRY],
    CALL + String.raw`block_on\s*(?:::<[^>]*>\s*)?\(`,
    new Map([
      [DESKTOP_CORE, ["drive_owner_work", "on_current_runtime", "on_test_runtime"]],
      [DESKTOP_LIFECYCLE, ["Dispatch::drain"]],
      ["backend/core/src/desktop/events/content/adapters.rs", ["run_remote"]],
    ]));
}

export function nativeUnboundedWaits(snapshot: RepositorySnapshot): MetricValue {
  return callsOutside(snapshot, [FRONTEND_APP, HOST_ENTRY],
    CALL + String.raw`(?:join\s*\(\s*\)|wait_while\s*\()`,
    new Map([[`${FRONTEND_APP}lib.rs`, ["prepare_ui"]]]));
}

export function desktopHandleHookBypasses(snapshot: RepositorySnapshot): MetricValue {
  return callsOutside(snapshot, [FRONTEND_APP],
    String.raw`(?:\bRegistration\s*::\s*(?:post_hook|subscriber)|` + CALL
      + String.raw`(?:register_handle_hook|register_terminal_hook))\s*(?:::<[^>]*>\s*)?\(`,
    new Map([[`${FRONTEND_APP}event_subscriptions/inbox.rs`, ["subscribe_latest", "subscribe_event", "subscribe_mapped"]]]));
}

export function shutdownOwnersMissingDeadlines(snapshot: RepositorySnapshot): MetricValue {
  const owners = [
    [DESKTOP_LIFECYCLE, "DesktopShutdown::join", "recv_timeout"],
    [DESKTOP_LIFECYCLE, "Dispatch::drain", "shutdown_timeout"],
    ["backend/owners/minecraft/accounts/src/runtime.rs", "thread_main", "shutdown_timeout"],
  ] as const;
  const offenders: Offender[] = [];
  for (const [path, owner, method] of owners) {
    if (!snapshot.has(path)) {
      offenders.push({ path, detail: `${owner} file is missing` });
      continue;
    }
    const text = snapshot.strippedRust(path);
    const ranges = allowedFunctionRanges(text, [owner]);
    if (!findLines(text, CALL + method + String.raw`\s*\(`).some((line) =>
      ranges.some(([start, end]) => line >= start && line <= end),
    )) {
      const line = ranges[0]?.[0];
      offenders.push({ path, ...(line === undefined ? {} : { line }), detail: `${owner} must call ${method}` });
    }
  }
  return { actual: offenders.length, offenders };
}

/// Line ranges (1-based, inclusive) spanned by the named functions' bodies,
/// minus any nested function bodies inside them: only calls directly in an
/// approved helper are exempt, matching the ui_focus_rings policy test.
/// Brace counting is safe here because the input is comment/string-stripped.
function allowedFunctionRanges(
  text: string,
  functions: readonly string[] | undefined,
): readonly (readonly [number, number])[] {
  if (functions === undefined) {
    return [];
  }
  const lines = text.split(NEWLINE);
  const ranges: (readonly [number, number])[] = [];
  for (const name of functions) {
    const range = functionRange(lines, name);
    if (range !== undefined) {
      ranges.push(...withoutNestedFunctions(lines, range));
    }
  }
  return ranges;
}

const ANY_FUNCTION = /\bfn\s+\w+\s*[(<]/;

function withoutNestedFunctions(
  lines: readonly string[],
  [start, end]: readonly [number, number],
): readonly (readonly [number, number])[] {
  const segments: (readonly [number, number])[] = [];
  let segmentStart = start;
  for (let line = start + 1; line <= end; line += 1) {
    if (!ANY_FUNCTION.test(lines[line - 1] ?? EMPTY_STRING)) {
      continue;
    }
    const nested = braceRange(lines, line - 1);
    if (nested === undefined || nested[1] > end) {
      continue;
    }
    if (segmentStart < nested[0]) {
      segments.push([segmentStart, nested[0] - 1]);
    }
    segmentStart = Math.max(segmentStart, nested[1] + 1);
    line = nested[1];
  }
  if (segmentStart <= end) {
    segments.push([segmentStart, end]);
  }
  return segments;
}

/// Brace-matched line range starting at the 0-based signature line.
function braceRange(
  lines: readonly string[],
  start: number,
): readonly [number, number] | undefined {
  let depth = 0;
  let opened = false;
  for (let index = start; index < lines.length; index += 1) {
    for (const char of lines[index] ?? EMPTY_STRING) {
      if (char === "{") {
        depth += 1;
        opened = true;
      } else if (char === "}") {
        depth -= 1;
      }
    }
    if (opened && depth === 0) {
      return [start + 1, index + 1];
    }
  }
  return undefined;
}

function functionRange(
  lines: readonly string[],
  qualifiedName: string,
): readonly [number, number] | undefined {
  const separator = qualifiedName.indexOf("::");
  const implementation = separator < 0 ? undefined : qualifiedName.slice(0, separator);
  const name =
    separator < 0 ? qualifiedName : qualifiedName.slice(separator + QUALIFIER_SEPARATOR_LENGTH);
  const signature = new RegExp(`\\bfn\\s+${name}\\s*[(<]`);
  const implementations: (readonly [number, number])[] = [];
  if (implementation !== undefined) {
    const header = new RegExp(`\\bimpl(?:<[^>]*>)?\\s+${implementation}\\b`);
    for (let index = 0; index < lines.length; index += 1) {
      if (!header.test(lines[index] ?? EMPTY_STRING)) {
        continue;
      }
      const range = braceRange(lines, index);
      if (range !== undefined) {
        implementations.push(range);
      }
    }
  }
  const start = lines.findIndex((line, index) => signature.test(line)
    && (implementation === undefined
      || implementations.some(([first, last]) => index + 1 >= first && index + 1 <= last)));
  return start < 0 ? undefined : braceRange(lines, start);
}

export function panicFamily(snapshot: RepositorySnapshot): MetricValue {
  const parts = [
    productMetric(UNWRAP_CALL)(snapshot),
    productMetric(EXPECT_CALL)(snapshot),
    productMetric(PANIC_CALL)(snapshot),
    productMetric(TODO_CALL)(snapshot),
    productMetric(UNIMPLEMENTED_CALL)(snapshot),
  ];
  return {
    actual: parts.reduce((total, part) => total + part.actual, 0),
    offenders: parts.flatMap((part) => part.offenders),
  };
}

export function filesAtLeast(
  snapshot: RepositorySnapshot,
  threshold: number,
): MetricValue {
  const files = snapshot
    .codeFiles()
    .filter((file) => snapshot.lineCount(file) >= threshold);
  return { actual: files.length, offenders: files.map((path) => ({ path })) };
}

export function filesOver(
  snapshot: RepositorySnapshot,
  limit: number,
): MetricValue {
  const files = snapshot
    .codeFiles()
    .filter((file) => snapshot.lineCount(file) > limit);
  return { actual: files.length, offenders: files.map((path) => ({ path })) };
}

export function nonCommentLines(
  snapshot: RepositorySnapshot,
  file: string,
): MetricValue {
  if (!snapshot.has(file)) {
    return EMPTY;
  }
  const offenders: Offender[] = [];
  const lines = snapshot.readText(file).split(NEWLINE);
  for (const [index, line] of lines.entries()) {
    const trimmed = line.trim();
    if (trimmed !== EMPTY_STRING && !trimmed.startsWith(COMMENT_PREFIX)) {
      offenders.push({ path: file, line: index + 1 });
    }
  }
  return { actual: offenders.length, offenders };
}

export function todoMarkers(snapshot: RepositorySnapshot): MetricValue {
  const offenders: Offender[] = [];
  for (const file of snapshot.files) {
    if (
      file.startsWith(SKILLS_PREFIX) ||
      LOCKFILES.has(file) ||
      snapshot.isBinary(file)
    ) {
      continue;
    }
    const lines = findLines(snapshot.readText(file), DEBT_MARKERS);
    offenders.push(...lines.map((line) => ({ path: file, line })));
  }
  return { actual: offenders.length, offenders };
}

export function rustTestsUnder(
  snapshot: RepositorySnapshot,
  ...prefixes: string[]
): MetricValue {
  const files = prefixes.flatMap((prefix) => rustFilesUnder(snapshot, prefix));
  return scan(snapshot, files, TEST_ATTRIBUTE, true);
}

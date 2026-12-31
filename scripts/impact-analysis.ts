// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only


import type {
  ChangedFile,
  ChangedFileKind,
  ImpactReport,
  TestGroup,
} from "./impact-report.ts";
import { modulesForPaths } from "./pull-request-labels.ts";

export const ANALYZER = "codegraph@1.6.4";

export const TRAVERSAL_DEPTH = 5;


export const MAX_LISTED_CYCLES = 5;


const TESTS_DIRECTORY = "tests";
const TEST_ROOT = `${TESTS_DIRECTORY}/`;
const CRATE_ROOTS: readonly string[] = ["backend", "frontend", "host", "shared"];

const SOURCE_EXTENSIONS = [
  ".rs",
  ".ts",
  ".tsx",
  ".js",
  ".jsx",
  ".mjs",
  ".cjs",
  ".vue",
  ".svelte",
] as const;

const MIRRORED_FIRST = -1;
const DEPENDENT_FIRST = 1;

const GENERATED_DIRECTORIES = ["node_modules/", "target/", "dist/"] as const;

export interface AnalysisContext {
  readonly repository: string;
  readonly pullRequest: number;
  readonly headSha: string;
  readonly baseSha: string;
  readonly analyzedAt: string;
  readonly analyzer: string;
  readonly traversalDepth: number;
}

export interface IndexSummary {
  readonly fileCount: number;
  readonly nodeCount: number;
  readonly languages: readonly string[];
  readonly filesWithParseErrors: number;
}

export type Cycle = readonly string[];

export interface BuildReportInput {
  readonly context: AnalysisContext;
  readonly changedFiles: readonly string[];
  readonly affectedTests: readonly string[];
  readonly affectedLookupOmitted: number;
  readonly cycles: readonly Cycle[];
  readonly index: IndexSummary;
  readonly note: string | null;
}

function isSourceFile(path: string): boolean {
  return SOURCE_EXTENSIONS.some((extension) => path.endsWith(extension));
}

export function directoryOf(path: string): string {
  const separator = path.lastIndexOf("/");
  return separator < 0 ? "" : path.slice(0, separator + 1);
}

export function changedFileKind(path: string): ChangedFileKind {
  if (!isSourceFile(path)) {
    return "other";
  }
  return path.startsWith(TEST_ROOT) ? "test" : "source";
}

export function crateDirectory(path: string): string | undefined {
  const segments = path.split("/");
  const rootIndex = segments[0] === TESTS_DIRECTORY ? 1 : 0;
  const root = segments[rootIndex];
  const firstCrateSegment = rootIndex + 1;
  if (root === undefined || !CRATE_ROOTS.includes(root) || !segments[firstCrateSegment]) {
    return undefined;
  }
  const end = segments.findIndex(
    (segment, index) => index > firstCrateSegment && CRATE_TREE_MARKERS.has(segment),
  );
  const last = end < 0 ? segments.length : end;
  return segments.slice(0, last).join("/");
}

const CRATE_TREE_MARKERS = new Set(["src", "tests", "examples", "benches"]);

export function moduleOf(path: string): string {
  const sourcePath = mirroredSourcePath(path) ?? path;
  return modulesForPaths([sourcePath])[0] ?? "repository";
}

export function mirroredCrate(path: string): string | undefined {
  const sourcePath = mirroredSourcePath(path);
  return sourcePath === undefined ? undefined : crateDirectory(sourcePath);
}

const MIRRORED_SOURCE_ROOTS = CRATE_ROOTS.map((root) => `${TEST_ROOT}${root}/`);

function mirroredSourcePath(path: string): string | undefined {
  return MIRRORED_SOURCE_ROOTS.some((root) => path.startsWith(root))
    ? path.slice(TEST_ROOT.length)
    : undefined;
}

export function groupTests(
  changedFiles: readonly string[],
  affectedTests: readonly string[],
): readonly TestGroup[] {
  const mirrors = new Set<string>();
  for (const changed of changedFiles) {
    const crate = crateDirectory(changed);
    if (crate !== undefined && !changed.startsWith(TEST_ROOT)) {
      mirrors.add(crate);
    }
  }
  type Group = { module: string; mirrored: boolean; crate: string; tests: string[] };
  const groups = new Map<string, Group>();
  for (const test of affectedTests) {
    const crate = mirroredCrate(test);
    const mirrored = crate !== undefined && mirrors.has(crate);
    const testDirectory = directoryOf(test).replace(/\/$/, "");
    const key = crate ?? (testDirectory.length === 0 ? test : testDirectory);
    const group = groups.get(key) ?? {
      module: moduleOf(test),
      mirrored,
      crate: key,
      tests: [],
    };
    group.tests.push(test);
    groups.set(key, group);
  }
  return [...groups.values()]
    .map((group) => ({
      module: group.module,
      mirrored: group.mirrored,
      directory: group.mirrored ? `${group.crate.replace(/\/$/, "")}/` : group.crate,
      tests: [...group.tests].sort(),
    }))
    .sort((left, right) => {
      if (left.mirrored !== right.mirrored) {
        return left.mirrored ? MIRRORED_FIRST : DEPENDENT_FIRST;
      }
      if (left.tests.length !== right.tests.length) {
        return right.tests.length - left.tests.length;
      }
      return left.module.localeCompare(right.module) || left.directory.localeCompare(right.directory);
    });
}

function kindCountsOf(paths: readonly string[]): Readonly<Record<ChangedFileKind, number>> {
  return paths.reduce<Record<ChangedFileKind, number>>(
    (counts, path) => ({
      ...counts,
      [changedFileKind(path)]: counts[changedFileKind(path)] + 1,
    }),
    { source: 0, test: 0, other: 0 },
  );
}

export function touchedCycles(
  cycles: readonly Cycle[],
  changedFiles: readonly string[],
): readonly Cycle[] {
  const changed = new Set(changedFiles);
  return cycles.filter(
    (cycle) =>
      cycle.every(
        (path) => !GENERATED_DIRECTORIES.some((directory) => path.startsWith(directory)),
      ) && cycle.some((path) => changed.has(path)),
  );
}

export function buildReport(input: BuildReportInput): ImpactReport {
  const kindCounts = kindCountsOf(input.changedFiles);
  const codeFiles = kindCounts.source + kindCounts.test;
  const cycles = touchedCycles(input.cycles, input.changedFiles).map((cycle) => [...cycle].sort());
  const notes = [
    input.note,
    codeFiles === 0
      ? "No changed file is indexed source code, so the test and cycle sections stay empty."
      : null,
    input.index.filesWithParseErrors > 0
      ? `${String(input.index.filesWithParseErrors)} indexed file(s) failed to parse, so the results can be incomplete.`
      : null,
  ].filter((note): note is string => note !== null);
  return {
    ...input.context,
    changedFileCount: input.changedFiles.length,
    sourceFiles: kindCounts.source,
    testFiles: kindCounts.test,
    otherFiles: kindCounts.other,
    changedFiles: input.changedFiles.map(
      (path): ChangedFile => ({ path, kind: changedFileKind(path) }),
    ),
    affectedTestCount: input.affectedTests.length,
    affectedLookupOmitted: input.affectedLookupOmitted,
    testGroups: groupTests(input.changedFiles, input.affectedTests),
    touchedCycleCount: cycles.length,
    touchedCycleFileCount: new Set(cycles.flat()).size,
    cycleListingLimit: MAX_LISTED_CYCLES,
    cycles: cycles.slice(0, MAX_LISTED_CYCLES),
    index: {
      fileCount: input.index.fileCount,
      nodeCount: input.index.nodeCount,
      languages: input.index.languages,
      filesWithParseErrors: input.index.filesWithParseErrors,
    },
    truncatedCycles: cycles.length > MAX_LISTED_CYCLES,
    note: notes.join("\n\n") || null,
  };
}

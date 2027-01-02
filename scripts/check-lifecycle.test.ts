// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { checkRepository, type RepositoryReport } from "./check-lifecycle.ts";
import { parseRegistry } from "./lifecycle-registry.ts";
import { functionBody } from "./lifecycle-rust.ts";

const DESKTOP_OWNER = "backend/core/src/desktop.rs";

const PARAMETERS = [
  "version = 1",
  "[[parameter]]",
  'name = "STEP_TIMEOUT"',
  'owner = "src/lib.rs"',
  'kind = "duration"',
  'value = "Duration::from_secs(1)"',
  'summary = "A timeout."',
].join("\n");

const DESKTOP_SOURCE = [
  "pub struct Widget;",
  "pub struct WidgetEvent;",
  "impl Widget {",
  "    fn start() {}",
  "    fn run(&self) {}",
  "    fn cancel(&self) {}",
  "    fn stop(&self) {}",
  "    fn finish(&self) {}",
  "    async fn drain(&self) {",
  "        other.await;",
  "    }",
  "}",
].join("\n");

function serviceBlock(fields: Record<string, string> = {}): string {
  const base: Record<string, string> = {
    name: '"widget"',
    modules: '["desktop.rs"]',
    owner: `"${DESKTOP_OWNER}"`,
    scope: '["System"]',
    events: '["WidgetEvent"]',
    startup: '["Widget::start"]',
    run: '["Widget::run"]',
    cancel: '["Widget::cancel"]',
    shutdown: '["Widget::stop"]',
    terminal: '["Widget::finish"]',
    deadline: '["STEP_TIMEOUT"]',
    status: '"wired"',
    residency: '"resident"',
  };
  const lines = ["[[service]]"];
  for (const [key, value] of Object.entries({ ...base, ...fields })) {
    lines.push(`${key} = ${value}`);
  }
  return lines.join("\n");
}

function excludedBlock(fields: Record<string, string> = {}): string {
  const base: Record<string, string> = {
    name: '"legacy"',
    modules: '["legacy.rs"]',
    owner: '"backend/core/src/desktop/legacy.rs"',
    reason: '"Pure types."',
  };
  const lines = ["[[excluded]]"];
  for (const [key, value] of Object.entries({ ...base, ...fields })) {
    lines.push(`${key} = ${value}`);
  }
  return lines.join("\n");
}

function waitBlock(fields: Record<string, string> = {}): string {
  const base: Record<string, string> = {
    name: '"widget-drain"',
    service: '"widget"',
    owner: `"${DESKTOP_OWNER}"`,
    symbol: '"Widget::drain"',
    wait: '"await"',
    summary: '"Drains without a deadline."',
  };
  const lines = ["[[unbounded_wait]]"];
  for (const [key, value] of Object.entries({ ...base, ...fields })) {
    lines.push(`${key} = ${value}`);
  }
  return lines.join("\n");
}

function manifest(...blocks: string[]): string {
  return `version = 1\n${blocks.join("\n\n")}\n`;
}

function check(registry: string, files: Record<string, string> = {}): RepositoryReport {
  const root = mkdtempSync(join(tmpdir(), "lifecycle-registry-"));
  try {
    const all: Record<string, string> = {
      "config/lifecycle.toml": registry,
      "config/parameters.toml": PARAMETERS,
      [DESKTOP_OWNER]: DESKTOP_SOURCE,
      ...files,
    };
    for (const [file, content] of Object.entries(all)) {
      const target = join(root, file);
      mkdirSync(dirname(target), { recursive: true });
      writeFileSync(target, content);
    }
    execFileSync("git", ["init", "-q"], { cwd: root });
    execFileSync("git", ["add", "."], { cwd: root });
    return checkRepository(root);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}

function hasProblem(report: RepositoryReport, text: string): boolean {
  return report.problems.some((problem) => problem.includes(text));
}

void test("parseRegistry accepts a valid manifest and rejects structural mistakes", () => {
  assert.deepEqual(parseRegistry(manifest(serviceBlock())).problems, []);
  const unsorted = parseRegistry(
    manifest(serviceBlock({ name: '"beta"' }), serviceBlock({ name: '"alpha"', modules: '["other.rs"]' })),
  );
  assert.ok(unsorted.problems.some((problem) => problem.includes("must be sorted")));
  const duplicateModule = parseRegistry(
    manifest(serviceBlock({ name: '"beta"' }), serviceBlock({ name: '"alpha"' })),
  );
  assert.ok(duplicateModule.problems.some((problem) => problem.includes("is claimed by")));
  assert.ok(
    parseRegistry(manifest(serviceBlock({ extra: '"x"' }))).problems.some((problem) =>
      problem.includes("unknown field"),
    ),
  );
  assert.ok(
    parseRegistry(manifest(serviceBlock({ status: '"done"' }))).problems.some((problem) =>
      problem.includes("status must be"),
    ),
  );
  assert.ok(
    parseRegistry(manifest(serviceBlock({ status: '"gap"' }))).problems.some((problem) =>
      problem.includes("needs a gap explanation"),
    ),
  );
  const missingResidency = parseRegistry(
    manifest(serviceBlock()).replace('residency = "resident"\n', ""),
  );
  assert.ok(missingResidency.problems.some((problem) => problem.includes("needs a residency")));
  const badResidency = parseRegistry(manifest(serviceBlock({ residency: '"cached"' })));
  assert.ok(badResidency.problems.some((problem) => problem.includes("residency must be")));
});

void test("checkRepository accepts a wired service with matching source", () => {
  const report = check(manifest(serviceBlock()));
  assert.deepEqual(report.problems, []);
  assert.equal(report.services, 1);
  assert.equal(report.exclusions, 0);
  assert.equal(report.unboundedWaits, 0);
  assert.deepEqual(report.residency, { resident: 1, "on-demand": 0, transient: 0 });
});

void test("checkRepository requires releasing hooks for on-demand services", () => {
  const onDemand = { residency: '"on-demand"' };
  const released = check(
    manifest(serviceBlock({ ...onDemand, status: '"partial"', gap: '"Loads on demand."', terminal: "[]" })),
  );
  assert.deepEqual(released.problems, []);
  assert.equal(released.residency["on-demand"], 1);
  const unreleased = check(
    manifest(
      serviceBlock({
        ...onDemand,
        status: '"partial"',
        gap: '"Loads on demand."',
        cancel: "[]",
        shutdown: "[]",
        terminal: "[]",
      }),
    ),
  );
  assert.ok(hasProblem(unreleased, "is on-demand but has no shutdown or terminal hook"));
});

void test("checkRepository rejects on-demand services started from the startup path", () => {
  const onDemand = serviceBlock({ residency: '"on-demand"' });
  const bootstrapped = check(manifest(onDemand), {
    "backend/core/src/bootstrap.rs": "pub fn initialize() {\n    Widget::start();\n}\n",
  });
  assert.ok(hasProblem(bootstrapped, "is called from the desktop startup path"));
  const unrelated = check(manifest(onDemand), {
    "backend/core/src/bootstrap.rs": "pub fn initialize() {\n    other();\n}\n",
  });
  assert.deepEqual(unrelated.problems, []);
});

void test("checkRepository requires a terminal hook for transient services", () => {
  const transient = { residency: '"transient"', status: '"partial"', gap: '"One-shot task."' };
  const withoutTerminal = check(manifest(serviceBlock({ ...transient, terminal: "[]" })));
  assert.ok(hasProblem(withoutTerminal, "is transient but has no terminal hook"));
  const withTerminal = check(manifest(serviceBlock(transient)));
  assert.deepEqual(withTerminal.problems, []);
  assert.equal(withTerminal.residency.transient, 1);
});

void test("checkRepository rejects missing owners and uncovered desktop modules", () => {
  const missingOwner = check(manifest(serviceBlock({ owner: '"backend/core/src/desktop/missing.rs"' })));
  assert.ok(hasProblem(missingOwner, "is not a tracked file"));
  const uncovered = check(manifest(serviceBlock()), {
    "backend/core/src/desktop/gadget.rs": "pub struct Gadget;\n",
    "backend/core/src/desktop/events/orphan.rs": "pub struct Orphan;\n",
  });
  assert.ok(hasProblem(uncovered, "desktop/gadget.rs is not covered"));
  assert.ok(hasProblem(uncovered, "events/orphan is not covered"));
});

void test("checkRepository validates hook symbols against source", () => {
  const missingFn = check(manifest(serviceBlock({ startup: '["Widget::missing"]' })));
  assert.ok(hasProblem(missingFn, "has no fn missing"));
  const missingType = check(manifest(serviceBlock({ startup: '["Missing::start"]' })));
  assert.ok(hasProblem(missingType, "has no type Missing"));
  const malformed = check(manifest(serviceBlock({ startup: '["Widget::"]' })));
  assert.ok(hasProblem(malformed, "must be fn"));
  const freeFunction = check(manifest(serviceBlock({ startup: '["free_start"]' })), {
    [DESKTOP_OWNER]: `${DESKTOP_SOURCE}\npub fn free_start() {}\n`,
  });
  assert.deepEqual(freeFunction.problems, []);
  const prefixed = check(
    manifest(serviceBlock({ modules: '["desktop.rs", "other.rs"]', startup: '["backend/core/src/desktop/other.rs::Other::start"]' })),
    { "backend/core/src/desktop/other.rs": "pub struct Other;\nimpl Other { fn start() {} }\n" },
  );
  assert.deepEqual(prefixed.problems, []);
});

void test("checkRepository validates event declarations and scopes", () => {
  const missingEvent = check(manifest(serviceBlock({ events: '["MissingEvent"]' })));
  assert.ok(hasProblem(missingEvent, "has no struct or enum declaration"));
  const badScope = check(manifest(serviceBlock({ scope: '["Nope"]' })));
  assert.ok(hasProblem(badScope, "is not an EventScope variant"));
});

void test("checkRepository requires duration deadlines from parameters", () => {
  const missing = check(manifest(serviceBlock({ deadline: '["MISSING_TIMEOUT"]' })));
  assert.ok(hasProblem(missing, "is not registered in config/parameters.toml"));
  const wrongKind = check(manifest(serviceBlock({ deadline: '["COUNT"]' })), {
    "config/parameters.toml": [
      "version = 1",
      "[[parameter]]",
      'name = "COUNT"',
      'owner = "src/lib.rs"',
      'kind = "number"',
      'value = "4"',
      'summary = "A count."',
    ].join("\n"),
  });
  assert.ok(hasProblem(wrongKind, "must be a duration parameter"));
});

void test("checkRepository enforces status and gap consistency", () => {
  const emptyHook = check(manifest(serviceBlock({ shutdown: "[]" })));
  assert.ok(hasProblem(emptyHook, "is wired but has no shutdown hook"));
  const wiredGap = check(manifest(serviceBlock({ gap: '"Why."' })));
  assert.ok(hasProblem(wiredGap, "is wired but declares a gap"));
  const noCause = check(manifest(serviceBlock({ status: '"gap"', gap: '"Why."' })));
  assert.ok(hasProblem(noCause, "is gap but has every hook and deadline"));
  const realGap = check(manifest(serviceBlock({ status: '"gap"', gap: '"Why."', shutdown: "[]" })));
  assert.deepEqual(realGap.problems, []);
  const partialWait = check(
    manifest(serviceBlock({ status: '"partial"', gap: '"Why."' }), waitBlock()),
  );
  assert.ok(hasProblem(partialWait, "is partial but has [[unbounded_wait]] entries"));
  const wiredWait = check(manifest(serviceBlock(), waitBlock()));
  assert.ok(hasProblem(wiredWait, "is wired but has [[unbounded_wait]] entries"));
});

void test("checkRepository validates unbounded wait entries against function bodies", () => {
  const gap = serviceBlock({ status: '"gap"', gap: '"Drains without a deadline."' });
  assert.deepEqual(check(manifest(gap, waitBlock())).problems, []);
  const unknownService = check(manifest(gap, waitBlock({ service: '"ghost"' })));
  assert.ok(hasProblem(unknownService, "names unknown service"));
  const missingFn = check(manifest(gap, waitBlock({ symbol: '"Widget::missing"' })));
  assert.ok(hasProblem(missingFn, "has no fn missing"));
  const wrongWait = check(manifest(gap, waitBlock({ wait: '"join"' })));
  assert.ok(hasProblem(wrongWait, "has no join wait"));
  const badKind = parseRegistry(manifest(gap, waitBlock({ wait: '"sleep"' })));
  assert.ok(badKind.problems.some((problem) => problem.includes("wait must be join")));
});

void test("checkRepository validates exclusions and their module coverage", () => {
  const files = { "backend/core/src/desktop/legacy.rs": "pub struct Legacy;\n" };
  const covered = check(manifest(serviceBlock(), excludedBlock()), files);
  assert.deepEqual(covered.problems, []);
  assert.equal(covered.exclusions, 1);
  const missingOwner = check(
    manifest(serviceBlock(), excludedBlock({ owner: '"backend/core/src/desktop/gone.rs"' })),
    files,
  );
  assert.ok(hasProblem(missingOwner, "is not a tracked file"));
  const missingModule = check(
    manifest(serviceBlock(), excludedBlock({ modules: '["gone"]' })),
    files,
  );
  assert.ok(hasProblem(missingModule, "does not resolve to a tracked path"));
});

void test("functionBody ignores braces inside strings and comments", () => {
  const source = 'impl A { fn go(&self) { let _ = "{"; // }\n other.await; } }';
  const body = functionBody(source, "go");
  assert.ok(body?.includes(".await"));
});

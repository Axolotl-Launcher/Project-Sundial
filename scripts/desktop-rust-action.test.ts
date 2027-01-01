// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { parse } from "yaml";

const CI_WORKFLOW = new URL("../.github/workflows/ci.yml", import.meta.url);
const SETUP_RUST = new URL("../.github/actions/setup-desktop-rust/action.yml", import.meta.url);

interface Step {
  readonly id?: string;
  readonly name?: string;
  readonly if?: string;
  readonly run?: string;
}

interface Job {
  readonly steps?: readonly Step[];
}

function ciJobs(): Readonly<Record<string, Job>> {
  const parsed = parse(readFileSync(CI_WORKFLOW, "utf8")) as {
    readonly jobs: Readonly<Record<string, Job>>;
  };
  return parsed.jobs;
}

function setupSteps(): readonly Step[] {
  const parsed = parse(readFileSync(SETUP_RUST, "utf8")) as {
    readonly runs?: { readonly steps?: readonly Step[] };
  };
  return parsed.runs?.steps ?? [];
}

void test("desktop Rust keeps workspace tests on every OS and Linux-only lint and smoke steps on Linux", () => {
  const jobs = ciJobs();
  for (const id of ["rust-ubuntu", "rust-windows", "rust-macos"]) {
    const action = jobs[id]?.steps ?? [];
    const workspace = action.find(({ name }) => name === "Run desktop workspace tests");
    assert.ok(workspace);
    assert.match(workspace.run ?? "", /nextest run --workspace/u, id);
    assert.equal(workspace.if, undefined, id);
    for (const name of [
      "Lint the Rust workspace",
      "Exercise offscreen rendering on Mesa Vulkan",
      "Run opt-in developer tools tests",
      "Exercise embedded worker libraries",
    ]) {
      const step = action.find((candidate) => candidate.name === name);
      assert.ok(step?.run, `${id}: ${name}`);
      assert.equal(step.if, "runner.os == 'Linux'", `${id}: ${name}`);
    }
  }
});

void test("setup desktop Rust does not re-enable incremental compilation", () => {
  const action = setupSteps();
  assert.equal(action.some(({ run }) => run?.includes("CARGO_INCREMENTAL") === true), false);
});

// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { test } from "node:test";
import { labelChanges, workspaceVersion } from "../../scripts/apply-pull-request-labels.ts";

void test("takes the workspace package version from the target manifest", () => {
  assert.equal(workspaceVersion(`
[package]
version = "1.0.0"

[workspace.package]
version = "2.1.0-rc.1"

[workspace.dependencies]
example = "3.0.0"
`), "2.1.0-rc.1");
  assert.equal(workspaceVersion('[package]\nversion = "1.0.0"\n'), undefined);
});

void test("removes retired status labels and superseded versions, keeps the rest", () => {
  assert.deepEqual(labelChanges(
    ["status: reviewed", "status: unreviewed", "version: 1.0.0", "keep"],
    ["state"], "version: 2.0.0",
  ), {
    add: ["module: state", "version: 2.0.0"],
    remove: ["status: reviewed", "status: unreviewed", "version: 1.0.0"],
  });
});

void test("never adds a review status label", () => {
  assert.deepEqual(labelChanges([], []), { add: [], remove: [] });
  assert.deepEqual(labelChanges(["module: state", "version: 2.0.0"], ["state"], "version: 2.0.0"), {
    add: [], remove: [],
  });
});

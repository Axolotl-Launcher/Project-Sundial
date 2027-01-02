// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { test } from "node:test";

import { formatReleaseNotes } from "./format-release-notes.ts";

const PR = "https://github.com/Axolotl-Launcher/Project-Sundial/pull";
const COMPARE = "**Full Changelog**: https://github.com/Axolotl-Launcher/Project-Sundial/compare/v0.1.0...v0.2.0";

void test("cleans generated PR entries while keeping legacy titles, credits and links", () => {
  const footer = ["", "## New Contributors", `* @contributor made their first contribution in ${PR}/2`, "", COMPARE, ""];
  const notes = [
    "## What's Changed",
    `* feat(lab): add a seed preview by @contributor in ${PR}/1`,
    `* ci: Update runners by @contributor in ${PR}/2`,
    `* chore(deps): Update tooling by @contributor in ${PR}/3`,
    `* test: Cover a new input by @contributor in ${PR}/4`,
    `* chore!: remove an obsolete flag by @contributor in ${PR}/5`,
    `* Add a legacy entry by @contributor in ${PR}/6`,
    ...footer,
  ];
  assert.equal(formatReleaseNotes(notes.join("\r\n")), [
    "## What's Changed",
    `* add a seed preview by @contributor in ${PR}/1`,
    `* **Breaking:** remove an obsolete flag by @contributor in ${PR}/5`,
    `* Add a legacy entry by @contributor in ${PR}/6`,
    ...footer,
  ].join("\n"));
});

void test("omits the change heading when the release contains only maintenance entries", () => {
  assert.equal(formatReleaseNotes([
    "## What's Changed", `* test: Exercise the updater by @contributor in ${PR}/1`, "", COMPARE,
  ].join("\n")), `${COMPARE}\n`);
});

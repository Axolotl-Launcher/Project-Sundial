// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { parse } from "yaml";

const DEPENDABOT = fileURLToPath(new URL("../.github/dependabot.yml", import.meta.url));
const WORKSPACE = fileURLToPath(new URL("../pnpm-workspace.yaml", import.meta.url));
const MINUTES_PER_DAY = 1440;
const ECOSYSTEMS = ["cargo", "npm", "github-actions"] as const;
const GROUP_UPDATE_TYPES = ["minor", "patch"] as const;

interface Cooldown {
  readonly "default-days"?: number;
}

interface Group {
  readonly "update-types"?: readonly string[];
}

interface IgnoreRule {
  readonly "dependency-name"?: string;
  readonly "update-types"?: readonly string[];
  readonly versions?: readonly string[];
}

interface CommitMessage {
  readonly prefix?: string;
  readonly include?: string;
}

interface Update {
  readonly "package-ecosystem"?: string;
  readonly cooldown?: Cooldown;
  readonly "commit-message"?: CommitMessage;
  readonly groups?: Readonly<Record<string, Group>>;
  readonly ignore?: readonly IgnoreRule[];
}

interface DependabotConfig {
  readonly updates?: readonly Update[];
}

interface WorkspaceConfig {
  readonly minimumReleaseAge?: number;
}

function readConfig(): { readonly updates: readonly Update[]; readonly minimumReleaseAge: number } {
  const dependabot = parse(readFileSync(DEPENDABOT, "utf8")) as DependabotConfig;
  const workspace = parse(readFileSync(WORKSPACE, "utf8")) as WorkspaceConfig;
  const minimumReleaseAge = workspace.minimumReleaseAge;
  assert.ok(typeof minimumReleaseAge === "number" && minimumReleaseAge > 0);
  return { updates: dependabot.updates ?? [], minimumReleaseAge };
}

function updateFor(updates: readonly Update[], ecosystem: string): Update {
  const update = updates.find((candidate) => candidate["package-ecosystem"] === ecosystem);
  assert.ok(update, ecosystem);
  return update;
}

void test("covers all three ecosystems with cooldown at least pnpm's minimum release age", () => {
  const { updates, minimumReleaseAge } = readConfig();
  assert.deepEqual(
    updates.map((update) => update["package-ecosystem"]).sort(),
    [...ECOSYSTEMS].sort(),
  );
  for (const update of updates) {
    const days = update.cooldown?.["default-days"] ?? 0;
    assert.ok(
      days * MINUTES_PER_DAY >= minimumReleaseAge,
      update["package-ecosystem"] ?? "",
    );
    const message = update["commit-message"];
    assert.ok(message);
    assert.equal(message.prefix, "build");
    assert.equal(message.include, "scope");
  }
});

void test("limits every update group to minor and patch updates", () => {
  for (const update of readConfig().updates) {
    const groups = Object.values(update.groups ?? {});
    assert.ok(groups.length > 0, update["package-ecosystem"] ?? "");
    for (const group of groups) {
      assert.deepEqual(
        [...(group["update-types"] ?? [])].sort(),
        [...GROUP_UPDATE_TYPES].sort(),
      );
    }
  }
});

void test("keeps the documented dependency ignore rules", () => {
  const { updates } = readConfig();
  const cargoIgnore = updateFor(updates, "cargo").ignore ?? [];
  assert.ok(cargoIgnore.some((rule) => rule["dependency-name"] === "vstd"));
  assert.ok(
    cargoIgnore.some(
      (rule) =>
        rule["dependency-name"] === "wgpu" &&
        (rule["update-types"] ?? []).includes("version-update:semver-major"),
    ),
  );
  const npmIgnore = updateFor(updates, "npm").ignore ?? [];
  assert.ok(
    npmIgnore.some(
      (rule) =>
        rule["dependency-name"] === "typescript" &&
        (rule.versions ?? []).includes(">=7.0.0"),
    ),
  );
});

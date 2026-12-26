// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { mkdtempDisposableSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { configureBuildMode } from "../../scripts/desktop.ts";

const prefix = join(tmpdir(), "axolotl-desktop-");

void test("both desktop builds import only the literal CurseForge key from .env.prod", () => {
  using root = mkdtempDisposableSync(prefix);
  writeFileSync(join(root.path, ".env.prod"), [
    '\uFEFFexport CURSEFORGE_API_KEY="test$literal#value" # comment',
    "CARGO_PROFILE_RELEASE_LTO=off",
    "UNRELATED_SECRET=ignored",
  ].join("\r\n"));
  const inherited = { CARGO_NET_OFFLINE: "true" };
  const build = configureBuildMode("build", root.path, inherited);
  assert.deepEqual(build, {
    mode: "build",
    env: { CARGO_NET_OFFLINE: "true", CURSEFORGE_API_KEY: "test$literal#value" },
  });
  assert.deepEqual(configureBuildMode("build:release", root.path, inherited), {
    mode: "build",
    env: { ...build.env, CARGO_PROFILE_RELEASE_LTO: "fat", CARGO_PROFILE_RELEASE_CODEGEN_UNITS: "1" },
  });
  assert.deepEqual(inherited, { CARGO_NET_OFFLINE: "true" });
});

void test("a nonblank environment key wins and each build reads the current file", () => {
  using root = mkdtempDisposableSync(prefix);
  const file = join(root.path, ".env.prod");
  writeFileSync(file, "CURSEFORGE_API_KEY=first");
  const build = (key: string): string | undefined =>
    configureBuildMode("build", root.path, { CURSEFORGE_API_KEY: key }).env.CURSEFORGE_API_KEY;
  assert.equal(build("explicit"), "explicit");
  assert.equal(build("  "), "first");
  writeFileSync(file, "CURSEFORGE_API_KEY=second");
  assert.equal(build(""), "second");
  writeFileSync(file, "CURSEFORGE_API_KEY=   ");
  assert.equal(build(""), undefined);
});

void test("runtime files never supply a build key and other commands ignore .env.prod", () => {
  using root = mkdtempDisposableSync(prefix);
  for (const name of [".env", ".env.local", ".env.production", ".env.production.local"]) {
    writeFileSync(join(root.path, name), "CURSEFORGE_API_KEY=runtime");
  }
  assert.deepEqual(configureBuildMode("build", root.path, {}).env, {});
  writeFileSync(join(root.path, ".env.prod"), "CURSEFORGE_API_KEY=production");
  for (const mode of ["dev", "test", "lint", "exec", "smoke"]) {
    assert.deepEqual(configureBuildMode(mode, root.path, {}), { mode, env: {} });
  }
});

void test("an invalid build key is rejected without printing its value", () => {
  using root = mkdtempDisposableSync(prefix);
  writeFileSync(join(root.path, ".env.prod"), 'CURSEFORGE_API_KEY="private value"');
  assert.throws(() => configureBuildMode("build", root.path, {}), {
    message: "CURSEFORGE_API_KEY must contain only visible ASCII characters",
  });
});

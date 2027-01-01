// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { resolve } from "node:path";
import { test } from "node:test";

import { desktopEnvironment } from "../../scripts/desktop.ts";
import { prepareTask } from "../../scripts/turbo.ts";

const root = resolve("repo");

void test("development shells use the repository's isolated data root", () => {
  const inherited = { CARGO_NET_OFFLINE: "true", AXLAUNCHER_DATA_DIR: "" };
  const invocation = prepareTask("dev", [], inherited, root);
  assert.deepEqual(invocation.args, []);
  assert.deepEqual(invocation.env, {
    CARGO_NET_OFFLINE: "true",
    AXLAUNCHER_DATA_DIR: resolve(root, "target", "dev-data"),
  });
  assert.equal(inherited.AXLAUNCHER_DATA_DIR, "");
});

void test("an explicit data-root override wins over the isolated root", () => {
  const invocation = prepareTask("dev", [], { AXLAUNCHER_DATA_DIR: "from-shell" }, root);
  assert.deepEqual(invocation.args, []);
  assert.deepEqual(invocation.env, { AXLAUNCHER_DATA_DIR: "from-shell" });
});

void test("--no-isolated-data keeps the inherited data roots", () => {
  const invocation = prepareTask("dev", ["--no-isolated-data"], { AXLAUNCHER_DATA_DIR: "from-shell" }, root);
  assert.deepEqual(invocation.args, []);
  assert.deepEqual(invocation.env, { AXLAUNCHER_DATA_DIR: "from-shell" });
});

void test("feature arguments after the separator reach the development shell", () => {
  const invocation = prepareTask("dev", ["--", "--features", "dev-tools"], {}, root);
  assert.deepEqual(invocation.args, ["--", "--features", "dev-tools"]);
  assert.equal(invocation.env.AXLAUNCHER_DATA_DIR, resolve(root, "target", "dev-data"));
});

void test("dev:verify uses the isolated development data root too", () => {
  const invocation = prepareTask("dev:verify", [], { AXLAUNCHER_DATA_DIR: "" }, root);
  assert.deepEqual(invocation.args, []);
  assert.deepEqual(invocation.env, {
    AXLAUNCHER_DATA_DIR: resolve(root, "target", "dev-data"),
  });
  const override = prepareTask("dev:verify", [], { AXLAUNCHER_DATA_DIR: "from-shell" }, root);
  assert.deepEqual(override.args, []);
  assert.deepEqual(override.env, { AXLAUNCHER_DATA_DIR: "from-shell" });
  const unisolated = prepareTask("dev:verify", ["--no-isolated-data"], {}, root);
  assert.deepEqual(unisolated.args, []);
  assert.deepEqual(unisolated.env, {});
  assert.deepEqual(desktopEnvironment("dev:verify", unisolated.env, root), {});
  assert.deepEqual(desktopEnvironment("dev:verify", invocation.env, root), {
    AXLAUNCHER_DATA_DIR: resolve(root, "target", "dev-data"),
  });
});

void test("other tasks keep their arguments and environment", () => {
  const invocation = prepareTask("test", ["--", "--no-isolated-data"], { CARGO_NET_OFFLINE: "true" }, root);
  assert.deepEqual(invocation.args, ["--", "--no-isolated-data"]);
  assert.deepEqual(invocation.env, { CARGO_NET_OFFLINE: "true" });
});

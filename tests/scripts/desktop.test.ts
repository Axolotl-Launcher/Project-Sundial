// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { mkdtempDisposableSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { test } from "node:test";

import {
  configureBuildMode,
  desktopBuildPlan,
  desktopEnvironment,
  isolatedDataDirectory,
} from "../../scripts/desktop.ts";
import {
  LOG_TAIL_BYTES,
  LOG_TAIL_LINES,
  probeFailureReason,
  readLogTail,
  startupProbeMarker,
  startupProbePassed,
} from "../../scripts/desktop-verify.ts";

const prefix = join(tmpdir(), "axolotl-desktop-");
const windows = "axlauncher_platform_windows";
const platforms = ["windows", "linux", "macos"] as const;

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
  for (const mode of ["dev", "dev:verify", "test", "lint", "exec", "smoke"]) {
    assert.deepEqual(configureBuildMode(mode, root.path, {}), { mode, env: {} });
  }
});

void test("test and verify build modes share release settings without the release LTO overrides", () => {
  using root = mkdtempDisposableSync(prefix);
  writeFileSync(join(root.path, ".env.prod"), "CURSEFORGE_API_KEY=production");
  for (const mode of ["build:test", "build:verify"]) {
    assert.deepEqual(configureBuildMode(mode, root.path, {}), {
      mode: "build",
      env: { CURSEFORGE_API_KEY: "production" },
    });
  }
});

void test("isolated modes use their repository data root unless the shell exports one", () => {
  const repo = resolve("repo");
  assert.equal(isolatedDataDirectory("build", {}, repo), resolve(repo, "target", "build-data"));
  assert.equal(isolatedDataDirectory("build:verify", {}, repo), resolve(repo, "target", "build-data"));
  assert.equal(isolatedDataDirectory("dev:verify", { AXLAUNCHER_DATA_DIR: "" }, repo),
    resolve(repo, "target", "dev-data"));
  assert.equal(isolatedDataDirectory("build", { AXLAUNCHER_DATA_DIR: "from-shell" }, repo), undefined);
  for (const mode of ["build:test", "build:release", "dev:test", "test", undefined]) {
    assert.equal(isolatedDataDirectory(mode, {}, repo), undefined);
  }
});

void test("desktop launch isolation applies only to isolated build modes", () => {
  const repo = resolve("repo");
  assert.deepEqual(desktopEnvironment("build", {}, repo), {
    AXLAUNCHER_DATA_DIR: resolve(repo, "target", "build-data"),
  });
  assert.deepEqual(desktopEnvironment("build:verify", {}, repo), {
    AXLAUNCHER_DATA_DIR: resolve(repo, "target", "build-data"),
  });
  assert.deepEqual(desktopEnvironment("build", { AXLAUNCHER_DATA_DIR: "from-shell" }, repo), {
    AXLAUNCHER_DATA_DIR: "from-shell",
  });
  for (const mode of ["build:test", "build:release", "dev", "dev:verify", "test", undefined]) {
    assert.deepEqual(desktopEnvironment(mode, {}, repo), {});
  }
});

void test("build plans add the startup probe only to verify modes and launch only requested runs", () => {
  const build = ["build", "--locked", "--release", "-p", windows];
  assert.deepEqual(desktopBuildPlan("build", "windows", []), { args: build, behavior: "interactive" });
  assert.deepEqual(desktopBuildPlan("build:test", "windows", ["--bin", "axlauncher"]), {
    args: [...build, "--bin", "axlauncher"],
    behavior: "interactive",
  });
  assert.deepEqual(desktopBuildPlan("build:verify", "windows", []), {
    args: [...build, "--target-dir", "target/verify", "--features", "startup-probe"],
    behavior: "verify",
  });
  assert.deepEqual(desktopBuildPlan("build:release", "windows", []), {
    args: build,
    behavior: "build-only",
  });
  assert.deepEqual(desktopBuildPlan("dev:verify", "windows", []), {
    args: [
      "build", "--locked", "-p", windows,
      "--target-dir", "target/verify", "--features", "startup-probe",
    ],
    behavior: "verify",
  });
  assert.equal(desktopBuildPlan("dev", "windows", []), undefined);
  assert.equal(desktopBuildPlan("lint", "windows", []), undefined);
});

void test("the startup probe passes only after a clean exit with the ready marker", () => {
  assert.equal(startupProbePassed({ code: 0, timedOut: false }, true), true);
  assert.equal(startupProbePassed({ code: 0, timedOut: false }, false), false);
  assert.equal(startupProbePassed({ code: 1, timedOut: false }, true), false);
  assert.equal(startupProbePassed({ code: null, timedOut: false }, true), false);
  assert.equal(startupProbePassed({ code: 0, timedOut: true }, true), false);
  assert.equal(startupProbeMarker("repo", process.pid),
    resolve("repo", "target", `startup-probe-${String(process.pid)}.ready`));
});

void test("probe failure reasons distinguish timeout, spawn, signal, exit code and missing marker", () => {
  assert.match(probeFailureReason({ code: null, signal: null, timedOut: true, error: undefined }),
    /did not exit/u);
  assert.match(probeFailureReason({ code: null, signal: null, timedOut: false, error: new Error("boom") }),
    /could not start: boom/u);
  assert.match(probeFailureReason({ code: null, signal: "SIGKILL", timedOut: false, error: undefined }),
    /terminated by signal SIGKILL/u);
  assert.match(probeFailureReason({ code: 1, signal: null, timedOut: false, error: undefined }),
    /exited with code 1/u);
  assert.match(probeFailureReason({ code: 0, signal: null, timedOut: false, error: undefined }),
    /without writing the startup probe marker/u);
});

void test("probe log tails are bounded to the configured byte window and line count", () => {
  using root = mkdtempDisposableSync(prefix);
  const path = join(root.path, "app.log");
  const lines = Array.from(
    { length: LOG_TAIL_LINES + LOG_TAIL_LINES },
    (_, index) => `line-${String(index)}`,
  );
  writeFileSync(path, lines.join("\n"));
  const tail = readLogTail(path);
  assert.ok(tail !== undefined);
  assert.equal(tail.length, LOG_TAIL_LINES);
  assert.equal(tail[0], `line-${String(LOG_TAIL_LINES)}`);
  assert.equal(tail[LOG_TAIL_LINES - 1],
    `line-${String(LOG_TAIL_LINES + LOG_TAIL_LINES - 1)}`);
  const marker = "last-line";
  writeFileSync(path, `${"x".repeat(LOG_TAIL_BYTES)}\n${marker}`);
  const capped = readLogTail(path);
  assert.ok(capped !== undefined);
  assert.equal(capped[capped.length - 1], marker);
  assert.ok(capped.join("\n").length <= LOG_TAIL_BYTES);
});

void test("Turbo platform build scripts stay on the build-only release mode", () => {
  for (const platform of platforms) {
    const manifest = JSON.parse(
      readFileSync(new URL(`../../host/${platform}/package.json`, import.meta.url), "utf8"),
    ) as { scripts?: Record<string, string> };
    assert.equal(manifest.scripts?.build, "node ../../scripts/desktop.ts build:release");
  }
});

void test("an invalid build key is rejected without printing its value", () => {
  using root = mkdtempDisposableSync(prefix);
  writeFileSync(join(root.path, ".env.prod"), 'CURSEFORGE_API_KEY="private value"');
  assert.throws(() => configureBuildMode("build", root.path, {}), {
    message: "CURSEFORGE_API_KEY must contain only visible ASCII characters",
  });
});

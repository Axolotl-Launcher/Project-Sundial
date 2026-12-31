// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { test } from "node:test";

import { baseFiles, createRepository, removeRepository } from "./ratchet-fixtures.ts";
import { computeMetrics } from "./ratchet-metrics.ts";
import { RepositorySnapshot } from "./ratchet-snapshot.ts";

const CORE = "backend/core/src/desktop.rs";
const LIFECYCLE = "backend/core/src/desktop/events/lifecycle.rs";
const ADAPTERS = "backend/core/src/desktop/events/content/adapters.rs";
const ACCOUNT = "backend/owners/minecraft/accounts/src/runtime.rs";
const FRONTEND = "frontend/app/src/lib.rs";
const INBOX = "frontend/app/src/event_subscriptions/inbox.rs";

const CORE_SOURCE = [
  "fn drive_owner_work() {",
  "    handle.block_on(work);",
  "}",
  "fn wait_background() {",
  "    futures::executor::block_on(work);",
  "}",
  "fn bypass() {",
  "    Handle::block_on(&handle, work);",
  "}",
].join("\n");
const ADAPTERS_SOURCE = [
  "fn run_remote() {",
  "    runtime.block_on(work);",
  "}",
  "fn bypass() {",
  "    runtime.block_on(work);",
  "}",
].join("\n");
const LIFECYCLE_SOURCE = [
  "fn join() {",
  "    finished.recv_timeout(timeout);",
  "}",
  "fn drain() {",
  "    runtime.shutdown_timeout(timeout);",
  "}",
  "impl DesktopShutdown {",
  "    fn join(self) {",
  "        finished.recv_timeout(timeout);",
  "    }",
  "}",
  "impl Dispatch {",
  "    fn drain(self) {",
  "        // runtime.shutdown_timeout(timeout);",
  "    }",
  "}",
].join("\n");
const FRONTEND_SOURCE = [
  "fn prepare_ui() { worker.join(); }",
  "fn finish() { reaper.join(); }",
  "fn direct() { events.register_handle_hook::<Sample>(scope, label, hook); }",
  "// Registration::post_hook(options, hook);",
].join("\n");

void test("desktop lifecycle ratchets isolate ownership and detect missing deadlines", () => {
  const root = createRepository({
    ...baseFiles(),
    [CORE]: CORE_SOURCE,
    [ADAPTERS]: ADAPTERS_SOURCE,
    [LIFECYCLE]: LIFECYCLE_SOURCE,
    [ACCOUNT]: "fn thread_main() { runtime.shutdown_timeout(timeout); }",
    [FRONTEND]: FRONTEND_SOURCE,
    [INBOX]: "fn subscribe_latest() { events.register_handle_hook(scope, label, hook); }",
  });
  try {
    const metrics = computeMetrics(new RepositorySnapshot(root));
    assert.deepEqual(metrics.get("desktop_raw_runtime_waits")?.offenders, [
      { path: CORE, line: 5 },
      { path: CORE, line: 8 },
      { path: ADAPTERS, line: 5 },
    ]);
    assert.deepEqual(metrics.get("native_unbounded_waits")?.offenders, [{ path: FRONTEND, line: 2 }]);
    assert.deepEqual(metrics.get("desktop_handle_hook_bypasses")?.offenders, [{ path: FRONTEND, line: 3 }]);
    assert.deepEqual(metrics.get("shutdown_owners_missing_deadlines")?.offenders, [
      { path: LIFECYCLE, line: 13, detail: "Dispatch::drain must call shutdown_timeout" },
    ]);
  } finally {
    removeRepository(root);
  }
});
void test("desktop shutdown ratchet reports missing owner files", () => {
  const lifecycle = "backend/core/src/desktop/events/lifecycle.rs";
  const account = "backend/owners/minecraft/accounts/src/runtime.rs";
  const root = createRepository(baseFiles());
  try {
    const metrics = computeMetrics(new RepositorySnapshot(root));
    assert.deepEqual(metrics.get("shutdown_owners_missing_deadlines")?.offenders, [
      { path: lifecycle, detail: "DesktopShutdown::join file is missing" },
      { path: lifecycle, detail: "Dispatch::drain file is missing" },
      { path: account, detail: "thread_main file is missing" },
    ]);
  } finally {
    removeRepository(root);
  }
});

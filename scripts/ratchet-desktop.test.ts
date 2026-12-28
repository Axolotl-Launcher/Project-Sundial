// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { test } from "node:test";

import { baseFiles, createRepository, removeRepository } from "./ratchet-fixtures.ts";
import { computeMetrics } from "./ratchet-metrics.ts";
import { RepositorySnapshot } from "./ratchet-snapshot.ts";

void test("desktop lifecycle ratchets isolate ownership and detect missing deadlines", () => {
  const core = "backend/core/src/desktop.rs";
  const lifecycle = "backend/core/src/desktop/events/lifecycle.rs";
  const account = "backend/owners/minecraft/accounts/src/runtime.rs";
  const frontend = "frontend/app/src/lib.rs";
  const inbox = "frontend/app/src/event_subscriptions/inbox.rs";
  const root = createRepository({
    ...baseFiles(),
    [core]: [
      "fn drive_owner_work() {",
      "    handle.block_on(work);",
      "}",
      "fn bypass() {",
      "    Handle::block_on(&handle, work);",
      "}",
    ].join("\n"),
    [lifecycle]: [
      "fn join() {",
      "    finished.recv_timeout(timeout);",
      "}",
      "fn drain() {",
      "    // runtime.shutdown_timeout(timeout);",
      "}",
    ].join("\n"),
    [account]: "fn thread_main() { runtime.shutdown_timeout(timeout); }",
    [frontend]: [
      "fn prepare_ui() { worker.join(); }",
      "fn finish() { reaper.join(); }",
      "fn direct() { events.register_handle_hook::<Sample>(scope, label, hook); }",
      "// Registration::post_hook(options, hook);",
    ].join("\n"),
    [inbox]: "fn subscribe_latest() { events.register_handle_hook(scope, label, hook); }",
  });
  try {
    const metrics = computeMetrics(new RepositorySnapshot(root));
    assert.deepEqual(metrics.get("desktop_raw_runtime_waits")?.offenders, [{ path: core, line: 5 }]);
    assert.deepEqual(metrics.get("native_unbounded_waits")?.offenders, [{ path: frontend, line: 2 }]);
    assert.deepEqual(metrics.get("desktop_handle_hook_bypasses")?.offenders, [{ path: frontend, line: 3 }]);
    assert.deepEqual(metrics.get("shutdown_owners_missing_deadlines")?.offenders, [
      { path: lifecycle, line: 4, detail: "drain must call shutdown_timeout" },
    ]);
  } finally {
    removeRepository(root);
  }
});

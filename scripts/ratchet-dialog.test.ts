// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { test } from "node:test";

import {
  baseFiles,
  createRepository,
  removeRepository,
} from "./ratchet-fixtures.ts";
import { computeMetrics } from "./ratchet-metrics.ts";
import { RepositorySnapshot } from "./ratchet-snapshot.ts";

void test("raw dialog opens count outside the helper functions", () => {
  const root = createRepository({
    ...baseFiles(),
    "frontend/ui/src/overlays.rs": [
      "pub fn open_quiet_dialog(window: &mut Window, cx: &mut App) {",
      "    window.open_dialog(cx, |_, _, _| {});",
      "}",
      "pub fn sneaky(window: &mut Window, cx: &mut App) {",
      "    window.open_alert_dialog(cx, |_, _, _| {});",
      "}",
      "",
    ].join("\n"),
    "frontend/content-render/src/image_preview.rs": [
      "pub(super) fn open(window: &mut Window, cx: &mut App) {",
      "    window.open_dialog(cx, |_, _, _| {});",
      "}",
      "",
    ].join("\n"),
  });
  try {
    const metrics = computeMetrics(new RepositorySnapshot(root));
    assert.equal(metrics.get("ui_raw_dialog_opens")?.actual, 1);
    assert.deepEqual(metrics.get("ui_raw_dialog_opens")?.offenders, [
      { path: "frontend/ui/src/overlays.rs", line: 5 },
    ]);
  } finally {
    removeRepository(root);
  }
});

void test("raw dialog opens in nested functions count", () => {
  const root = createRepository({
    ...baseFiles(),
    "frontend/ui/src/overlays.rs": [
      "pub fn open_quiet_dialog(window: &mut Window, cx: &mut App) {",
      "    fn sneaky(window: &mut Window, cx: &mut App) {",
      "        window.open_dialog(cx, |_, _, _| {});",
      "    }",
      "    sneaky(window, cx);",
      "    window.open_dialog(cx, |_, _, _| {});",
      "}",
      "",
    ].join("\n"),
  });
  try {
    const metrics = computeMetrics(new RepositorySnapshot(root));
    assert.equal(metrics.get("ui_raw_dialog_opens")?.actual, 1);
    assert.deepEqual(metrics.get("ui_raw_dialog_opens")?.offenders, [
      { path: "frontend/ui/src/overlays.rs", line: 3 },
    ]);
  } finally {
    removeRepository(root);
  }
});

void test("qualified raw dialog opens count outside the helpers", () => {
  const root = createRepository({
    ...baseFiles(),
    "frontend/ui/src/overlays.rs": [
      "pub fn open_quiet_dialog(window: &mut Window, cx: &mut App) {",
      "    WindowExt::open_dialog(window, cx, |_, _, _| {});",
      "}",
      "pub fn sneaky(window: &mut Window, cx: &mut App) {",
      "    WindowExt::open_alert_dialog(window, cx, |_, _, _| {});",
      "}",
      "",
    ].join("\n"),
  });
  try {
    const metrics = computeMetrics(new RepositorySnapshot(root));
    assert.equal(metrics.get("ui_raw_dialog_opens")?.actual, 1);
    assert.deepEqual(metrics.get("ui_raw_dialog_opens")?.offenders, [
      { path: "frontend/ui/src/overlays.rs", line: 5 },
    ]);
  } finally {
    removeRepository(root);
  }
});

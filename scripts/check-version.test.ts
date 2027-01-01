// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only
import assert from "node:assert/strict";
import { test } from "node:test";
import { mismatches, packageManifestVersion, plistVersions, workspaceVersion } from "./check-version.ts";
const CARGO = `[workspace]
members = ["host/linux"]
[workspace.package]
version = "0.2.0"
edition = "2024"
[profile.release]
lto = true
`;
void test("reads the workspace version from its own table", () => {
  assert.equal(workspaceVersion(CARGO), "0.2.0");
  assert.equal(workspaceVersion("[workspace]\nmembers = []\n"), undefined);
  assert.equal(workspaceVersion("[workspace.package]\nedition = \"2024\"\n"), undefined);
});
void test("reads package.json and Info.plist declarations", () => {
  assert.deepEqual(packageManifestVersion('{"name": "axlauncher", "version": "0.2.0"}', "package.json version"), {
    source: "package.json version",
    value: "0.2.0",
  });
  assert.equal(packageManifestVersion('{"name": "axlauncher"}', "x").value, undefined);
  assert.equal(packageManifestVersion("not json", "x").value, undefined);
  const plist = `<dict>
    <key>CFBundleVersion</key>
    <string>0.2.0</string>
    <key>CFBundleShortVersionString</key>
    <string>0.1.0</string>
  </dict>`;
  assert.deepEqual(plistVersions(plist, "Info.plist"), [
    { source: "Info.plist CFBundleVersion", value: "0.2.0" },
    { source: "Info.plist CFBundleShortVersionString", value: "0.1.0" },
  ]);
});
void test("reports every mismatch and missing field", () => {
  assert.deepEqual(mismatches("0.2.0", [{ source: "a", value: "0.2.0" }]), []);
  assert.deepEqual(mismatches("0.2.0", [
    { source: "a", value: "0.1.0" },
    { source: "b", value: undefined },
    { source: "c", value: "0.2.0" },
  ]), [
    "a is 0.1.0; expected 0.2.0",
    "b is missing; expected 0.2.0",
  ]);
  assert.deepEqual(mismatches(undefined, []), ["Cargo.toml [workspace.package] version is missing or empty"]);
});

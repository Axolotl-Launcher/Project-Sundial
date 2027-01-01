// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import type { SpawnSyncReturns } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const PACKER = fileURLToPath(new URL("./pack-lab-minecraft.ts", import.meta.url));
const DIGEST_HEX = /^[0-9a-f]{64}$/;

interface Manifest {
  readonly archive_sha256: string;
  readonly files: readonly { readonly path: string }[];
}

const FIXTURE_FILES: readonly (readonly [string, string])[] = [
  ["texture-atlas.json", "{}"],
  ["texture-atlas.webp", "webp"],
  ["items/26.3.json", '{"items":[]}'],
  ["tags/26.3.json", "{}"],
  ["vanilla/item-name-index.json", '{"en_us":{},"zh_cn":{}}'],
  ["vanilla/potion-items.json", "[]"],
  ["vanilla/potions.json", "[]"],
];

function writeFixture(root: string): void {
  for (const [path, content] of FIXTURE_FILES) {
    const target = join(root, path);
    mkdirSync(dirname(target), { recursive: true });
    writeFileSync(target, content);
  }
}

function runPacker(source: string, output: string): SpawnSyncReturns<string> {
  return spawnSync(process.execPath, [PACKER, source, output], { encoding: "utf8" });
}

function withFixture(run: (source: string, output: string) => void): void {
  const workspace = mkdtempSync(join(tmpdir(), "pack-lab-minecraft-"));
  const source = join(workspace, "assets");
  const output = join(workspace, "out");
  mkdirSync(source, { recursive: true });
  writeFixture(source);
  try {
    run(source, output);
  } finally {
    rmSync(workspace, { recursive: true, force: true });
  }
}

void test("packs a complete asset tree deterministically", () => {
  withFixture((source, output) => {
    const first = runPacker(source, output);
    assert.equal(first.status, 0, first.stderr);
    const manifest = JSON.parse(readFileSync(join(output, "manifest.json"), "utf8")) as Manifest;
    assert.match(manifest.archive_sha256, DIGEST_HEX);
    assert.deepEqual(
      manifest.files.map((file) => file.path),
      FIXTURE_FILES.map(([path]) => path).sort(),
    );
    const archive = readFileSync(join(output, "minecraft-data.tar.gz"));
    const second = runPacker(source, join(output, "again"));
    assert.equal(second.status, 0, second.stderr);
    assert.deepEqual(readFileSync(join(output, "again", "minecraft-data.tar.gz")), archive);
  });
});

void test("rejects a missing required file", () => {
  withFixture((source, output) => {
    rmSync(join(source, "texture-atlas.webp"));
    const result = runPacker(source, output);
    assert.equal(result.status, 1);
    assert.match(result.stderr, /Missing required asset file: texture-atlas\.webp/);
  });
});

void test("rejects a missing required directory", () => {
  withFixture((source, output) => {
    rmSync(join(source, "items"), { recursive: true });
    const result = runPacker(source, output);
    assert.equal(result.status, 1);
    assert.match(result.stderr, /Missing required asset directory: items/);
  });
});

void test("rejects an unexpected asset file", () => {
  withFixture((source, output) => {
    writeFileSync(join(source, "notes.txt"), "unexpected");
    const result = runPacker(source, output);
    assert.equal(result.status, 1);
    assert.match(result.stderr, /Unexpected asset file: notes\.txt/);
  });
});

// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import type { SpawnSyncReturns } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { gunzipSync } from "node:zlib";

const PACKER = fileURLToPath(new URL("./pack-lab-minecraft.ts", import.meta.url));
const COMMITTED_ASSETS = fileURLToPath(
  new URL("../shared/lab-minecraft/assets/", import.meta.url),
);
const DIGEST_HEX = /^[0-9a-f]{64}$/;
const BLOCK = 512;
const NAME_LIMIT = 100;
const SIZE_OFFSET = 124;
const SIZE_WIDTH = 12;
const OCTAL_RADIX = 8;

interface Manifest {
  readonly archive_sha256: string;
  readonly files: readonly { readonly path: string; readonly bytes: number; readonly sha256: string }[];
}

interface TarEntry {
  readonly path: string;
  readonly data: Buffer;
}

function readTarEntries(stream: Buffer): TarEntry[] {
  const entries: TarEntry[] = [];
  let offset = 0;
  while (offset + BLOCK <= stream.length) {
    const header = stream.subarray(offset, offset + BLOCK);
    if (header.every((byte) => byte === 0)) {
      break;
    }
    const name = header.subarray(0, NAME_LIMIT).toString("utf8").replace(/\0.*$/s, "");
    const sizeText = header
      .subarray(SIZE_OFFSET, SIZE_OFFSET + SIZE_WIDTH)
      .toString("utf8")
      .replace(/\0.*$/s, "")
      .trim();
    const size = Number.parseInt(sizeText, OCTAL_RADIX);
    assert.ok(name.length > 0 && Number.isSafeInteger(size) && size >= 0, `bad tar header at ${String(offset)}`);
    const start = offset + BLOCK;
    entries.push({ path: name, data: stream.subarray(start, start + size) });
    offset = start + Math.ceil(size / BLOCK) * BLOCK;
  }
  return entries;
}

function digest(bytes: Buffer): string {
  return createHash("sha256").update(bytes).digest("hex");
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

void test("the committed archive matches the manifest digest and file list", () => {
  const archive = readFileSync(join(COMMITTED_ASSETS, "minecraft-data.tar.gz"));
  const manifest = JSON.parse(
    readFileSync(join(COMMITTED_ASSETS, "manifest.json"), "utf8"),
  ) as Manifest;
  assert.equal(digest(archive), manifest.archive_sha256);
  const entries = readTarEntries(gunzipSync(archive));
  assert.deepEqual(
    entries.map((entry) => entry.path),
    manifest.files.map((file) => file.path),
  );
  for (const [index, entry] of entries.entries()) {
    const expected = manifest.files[index];
    assert.ok(expected !== undefined && expected.path === entry.path);
    assert.equal(entry.data.length, expected.bytes, entry.path);
    assert.equal(digest(entry.data), expected.sha256, entry.path);
  }
});

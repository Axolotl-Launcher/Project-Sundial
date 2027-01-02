// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, join } from "node:path";
import { test } from "node:test";

import {
  gitInitArgs,
  patchStackReserve,
  prependAnalyzerPath,
  resolveRustAnalyzer,
  stageRustAnalyzer,
} from "./architecture.ts";

const DOS_MAGIC = 0x5a4d;
const PE_SIGNATURE = 0x00004550;
const TEST_IMAGE_SIZE = 0x200;
const TEST_PE_OFFSET = 0x80;
const PE_POINTER_OFFSET = 0x3c;
const TEST_OPTIONAL_OFFSET = 0x98;
const PE32_PLUS_MAGIC = 0x20b;
const PE32_MAGIC = 0x10b;
const ORIGINAL_STACK_RESERVE = 0x100000n;
const ORIGINAL_STACK_COMMIT = 0x1000n;
const EXPECTED_STACK_RESERVE = 0x800000n;
const EXPECTED_STACK_COMMIT = 0x10000n;
const STACK_RESERVE_OFFSET = 72;
const STACK_COMMIT_OFFSET = 80;
const PE32_STACK_COMMIT_OFFSET = 76;
const EXPECTED_WARNINGS = 3;

function peImage(magic: number): Buffer {
  const image = Buffer.alloc(TEST_IMAGE_SIZE);
  image.writeUInt16LE(DOS_MAGIC, 0);
  image.writeUInt32LE(TEST_PE_OFFSET, PE_POINTER_OFFSET);
  image.writeUInt32LE(PE_SIGNATURE, TEST_PE_OFFSET);
  image.writeUInt16LE(magic, TEST_OPTIONAL_OFFSET);
  if (magic === PE32_PLUS_MAGIC) {
    image.writeBigUInt64LE(ORIGINAL_STACK_RESERVE, TEST_OPTIONAL_OFFSET + STACK_RESERVE_OFFSET);
    image.writeBigUInt64LE(ORIGINAL_STACK_COMMIT, TEST_OPTIONAL_OFFSET + STACK_COMMIT_OFFSET);
  } else {
    image.writeUInt32LE(Number(ORIGINAL_STACK_RESERVE), TEST_OPTIONAL_OFFSET + STACK_RESERVE_OFFSET);
    image.writeUInt32LE(Number(ORIGINAL_STACK_COMMIT), TEST_OPTIONAL_OFFSET + PE32_STACK_COMMIT_OFFSET);
  }
  return image;
}

void test("the pinned architecture tool clone always uses SHA-1 objects", () => {
  const directory = mkdtempSync(join(tmpdir(), "architecture-git-"));
  try {
    const args = gitInitArgs(directory);
    assert.ok(args.includes("--object-format=sha1"));
    execFileSync("git", ["-c", "init.defaultObjectFormat=sha256", ...args], {
      stdio: "ignore",
    });
    const format = execFileSync("git", ["rev-parse", "--show-object-format"], {
      cwd: directory,
      encoding: "utf8",
    });
    assert.equal(format.trim(), "sha1");
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
});

void test("the cached rust-analyzer copy gets an 8 MiB Windows stack reserve", () => {
  for (const magic of [PE32_PLUS_MAGIC, PE32_MAGIC]) {
    const image = peImage(magic);
    patchStackReserve(image);
    if (magic === PE32_PLUS_MAGIC) {
      assert.equal(
        image.readBigUInt64LE(TEST_OPTIONAL_OFFSET + STACK_RESERVE_OFFSET),
        EXPECTED_STACK_RESERVE,
      );
      assert.equal(
        image.readBigUInt64LE(TEST_OPTIONAL_OFFSET + STACK_COMMIT_OFFSET),
        EXPECTED_STACK_COMMIT,
      );
    } else {
      assert.equal(
        image.readUInt32LE(TEST_OPTIONAL_OFFSET + STACK_RESERVE_OFFSET),
        Number(EXPECTED_STACK_RESERVE),
      );
      assert.equal(
        image.readUInt32LE(TEST_OPTIONAL_OFFSET + PE32_STACK_COMMIT_OFFSET),
        Number(EXPECTED_STACK_COMMIT),
      );
    }
  }
});

void test("the analyzer cache is immutable and changes when its DLLs change", () => {
  const directory = mkdtempSync(join(tmpdir(), "architecture-analyzer-"));
  try {
    const sourceDirectory = join(directory, "toolchain");
    mkdirSync(sourceDirectory);
    const source = join(sourceDirectory, "rust-analyzer.exe");
    const dll = join(sourceDirectory, "rustc_driver-test.dll");
    const cacheRoot = join(directory, "cache");
    writeFileSync(source, peImage(PE32_PLUS_MAGIC));
    writeFileSync(dll, "driver-v1");

    const first = stageRustAnalyzer(source, cacheRoot);
    assert.ok(existsSync(join(first, "rust-analyzer.exe")));
    const staged = readFileSync(join(first, "rust-analyzer.exe"));
    assert.equal(
      staged.readBigUInt64LE(TEST_OPTIONAL_OFFSET + STACK_RESERVE_OFFSET),
      EXPECTED_STACK_RESERVE,
    );
    assert.equal(readFileSync(join(first, "rustc_driver-test.dll"), "utf8"), "driver-v1");
    assert.equal(stageRustAnalyzer(source, cacheRoot), first);

    writeFileSync(dll, "driver-v2-updated");
    const second = stageRustAnalyzer(source, cacheRoot);
    assert.notEqual(second, first);
    assert.equal(readFileSync(join(second, "rustc_driver-test.dll"), "utf8"), "driver-v2-updated");
    assert.equal(readFileSync(join(first, "rustc_driver-test.dll"), "utf8"), "driver-v1");
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
});

void test("the cached analyzer directory is prepended regardless of Path casing", () => {
  const analyzer = "C:\\cache\\rust-analyzer";
  const inherited = "C:\\Windows\\System32";
  const upper = prependAnalyzerPath({ PATH: inherited, KEEP: "yes" }, analyzer);
  assert.equal(upper.PATH, `${analyzer}${delimiter}${inherited}`);
  assert.equal(upper.KEEP, "yes");
  const mixed = prependAnalyzerPath({ Path: inherited }, analyzer);
  assert.equal(mixed.Path, `${analyzer}${delimiter}${inherited}`);
  assert.deepEqual(prependAnalyzerPath({ Path: inherited }, undefined), { Path: inherited });
});

void test("a failed rustup lookup warns before falling back to PATH", () => {
  const warnings: string[] = [];
  const original = console.warn;
  console.warn = (message: string): void => {
    warnings.push(message);
  };
  try {
    assert.equal(
      resolveRustAnalyzer(() => {
        throw new Error("rustup missing");
      }),
      undefined,
    );
    assert.equal(resolveRustAnalyzer(() => ""), undefined);
    assert.equal(resolveRustAnalyzer(() => join(tmpdir(), "missing-rust-analyzer.exe")), undefined);
    assert.equal(warnings.length, EXPECTED_WARNINGS);
    assert.ok(warnings.every((warning) => warning.includes("rustup which rust-analyzer")));
    assert.ok(warnings.every((warning) => warning.includes("stack-reserve patch")));
  } finally {
    console.warn = original;
  }
});

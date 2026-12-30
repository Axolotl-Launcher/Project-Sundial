// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

// Offline packer for the shared Lab Minecraft data bundle. Desktop builds read
// the checked-in archive and manifest; this script rebuilds both from an
// unpacked asset tree with the same layout as AXL1's lab/shared/minecraft/assets.
import { createHash } from "node:crypto";
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { gzipSync } from "node:zlib";

const BLOCK = 512;
const NAME_LIMIT = 100;
const NAME_OFFSET = 0;
const MODE_OFFSET = 100;
const UID_OFFSET = 108;
const GID_OFFSET = 116;
const SIZE_OFFSET = 124;
const MTIME_OFFSET = 136;
const CHKSUM_OFFSET = 148;
const TYPEFLAG_OFFSET = 156;
const MAGIC_OFFSET = 257;
const VERSION_OFFSET = 263;
const OCTAL_WIDTH = 8;
const SIZE_WIDTH = 12;
const TYPEFLAG_WIDTH = 1;
const MAGIC_WIDTH = 6;
const VERSION_WIDTH = 2;
const DEFAULT_MODE = 0o644;
const TRAILING_BLOCKS = 2;
const OCTAL_RADIX = 8;
const ARGUMENTS_OFFSET = 2;
const SORT_BEFORE = -1;
const JSON_INDENT = 2;
const ALLOWED_FILES = new Set(["texture-atlas.json", "texture-atlas.webp"]);
const ALLOWED_DIRECTORIES = new Set(["items", "tags", "vanilla"]);
const REQUIRED_FILES = new Set([
  "texture-atlas.json",
  "texture-atlas.webp",
  "vanilla/item-name-index.json",
  "vanilla/potion-items.json",
  "vanilla/potions.json",
]);
const REQUIRED_DIRECTORIES = ["items", "tags"];

function sha256(bytes: Uint8Array): string {
  return createHash("sha256").update(bytes).digest("hex");
}

function field(header: Buffer, offset: number, width: number, value: string): void {
  if (Buffer.byteLength(value) > width) throw new Error(`Tar field overflows: ${value}`);
  header.write(value, offset, width, "utf8");
}

function octal(value: number, width: number): string {
  const digits = value.toString(OCTAL_RADIX);
  if (digits.length > width - 1) {
    throw new Error(`Value does not fit in ${String(width)} octal digits`);
  }
  return digits.padStart(width - 1, "0") + "\0";
}

function header(path: string, bytes: number): Buffer {
  const result = Buffer.alloc(BLOCK);
  field(result, NAME_OFFSET, NAME_LIMIT, path);
  field(result, MODE_OFFSET, OCTAL_WIDTH, octal(DEFAULT_MODE, OCTAL_WIDTH));
  field(result, UID_OFFSET, OCTAL_WIDTH, octal(0, OCTAL_WIDTH));
  field(result, GID_OFFSET, OCTAL_WIDTH, octal(0, OCTAL_WIDTH));
  field(result, SIZE_OFFSET, SIZE_WIDTH, octal(bytes, SIZE_WIDTH));
  field(result, MTIME_OFFSET, SIZE_WIDTH, octal(0, SIZE_WIDTH));
  field(result, CHKSUM_OFFSET, OCTAL_WIDTH, "        ");
  field(result, TYPEFLAG_OFFSET, TYPEFLAG_WIDTH, "0");
  field(result, MAGIC_OFFSET, MAGIC_WIDTH, "ustar\0");
  field(result, VERSION_OFFSET, VERSION_WIDTH, "00");
  const checksum = result.reduce((sum, byte) => sum + byte, 0);
  field(result, CHKSUM_OFFSET, OCTAL_WIDTH, octal(checksum, OCTAL_WIDTH));
  return result;
}

interface Entry {
  readonly path: string;
  readonly data: Buffer;
}

function collect(directory: string, prefix: string, entries: Entry[]): void {
  for (const name of readdirSync(directory, { withFileTypes: true })) {
    const path = join(directory, name.name);
    const relativePath = prefix === "" ? name.name : `${prefix}/${name.name}`;
    if (name.isDirectory()) {
      if (prefix !== "" || !ALLOWED_DIRECTORIES.has(name.name)) {
        throw new Error(`Unexpected asset directory: ${relativePath}`);
      }
      collect(path, relativePath, entries);
      continue;
    }
    if (!name.isFile()) throw new Error(`Asset is not a regular file: ${relativePath}`);
    const allowed =
      (prefix === "" && ALLOWED_FILES.has(name.name)) ||
      ((prefix === "items" || prefix === "tags" || prefix === "vanilla") &&
        name.name.endsWith(".json"));
    if (!allowed) throw new Error(`Unexpected asset file: ${relativePath}`);
    entries.push({ path: relativePath, data: readFileSync(path) });
  }
}

function archive(entries: readonly Entry[]): Buffer {
  const parts: Buffer[] = [];
  for (const entry of entries) {
    if (Buffer.byteLength(entry.path) > NAME_LIMIT) {
      throw new Error(`Asset path is too long for a ustar name: ${entry.path}`);
    }
    parts.push(header(entry.path, entry.data.length));
    parts.push(entry.data);
    const padding = (BLOCK - (entry.data.length % BLOCK)) % BLOCK;
    if (padding > 0) parts.push(Buffer.alloc(padding));
  }
  parts.push(Buffer.alloc(BLOCK * TRAILING_BLOCKS));
  return Buffer.concat(parts);
}

function validateRequired(entries: readonly Entry[]): void {
  const paths = new Set(entries.map((entry) => entry.path));
  for (const required of REQUIRED_FILES) {
    if (!paths.has(required)) throw new Error(`Missing required asset file: ${required}`);
  }
  for (const directory of REQUIRED_DIRECTORIES) {
    const prefix = `${directory}/`;
    if (!entries.some((entry) => entry.path.startsWith(prefix))) {
      throw new Error(`Missing required asset directory: ${directory}`);
    }
  }
}

function main(): number {
  const [sourceArgument, outputArgument] = process.argv.slice(ARGUMENTS_OFFSET);
  if (!sourceArgument) {
    console.error("Usage: node scripts/pack-lab-minecraft.ts <assets-dir> [output-dir]");
    return 1;
  }
  const source = resolve(sourceArgument);
  const output = resolve(outputArgument ?? join(import.meta.dirname, "../shared/lab-minecraft/assets"));
  const entries: Entry[] = [];
  collect(source, "", entries);
  entries.sort((left, right) =>
    left.path < right.path ? SORT_BEFORE : left.path > right.path ? 1 : 0,
  );
  validateRequired(entries);

  const packed = gzipSync(archive(entries), { level: 9 });
  const manifest = {
    archive_sha256: sha256(packed),
    files: entries.map((entry) => ({
      path: entry.path,
      bytes: entry.data.length,
      sha256: sha256(entry.data),
    })),
  };
  mkdirSync(output, { recursive: true });
  writeFileSync(join(output, "minecraft-data.tar.gz"), packed);
  writeFileSync(
    join(output, "manifest.json"),
    `${JSON.stringify(manifest, null, JSON_INDENT)}\n`,
  );
  console.log(
    `Packed ${entries.length.toString()} files into ${packed.length.toString()} bytes with sha256 ${manifest.archive_sha256}`,
  );
  return 0;
}

process.exit(main());

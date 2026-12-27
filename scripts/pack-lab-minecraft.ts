// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

/* eslint-disable no-magic-numbers -- ustar header offsets and field widths are fixed by the tar format */

// Offline packer for the shared Lab Minecraft data bundle. Desktop builds read
// the checked-in archive and manifest; this script rebuilds both from an
// unpacked asset tree with the same layout as AXL1's lab/shared/minecraft/assets.
import { createHash } from "node:crypto";
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { gzipSync } from "node:zlib";

const BLOCK = 512;
const NAME_LIMIT = 100;
const ALLOWED_FILES = new Set(["texture-atlas.json", "texture-atlas.webp"]);
const ALLOWED_DIRECTORIES = new Set(["items", "tags", "vanilla"]);

function sha256(bytes: Uint8Array): string {
  return createHash("sha256").update(bytes).digest("hex");
}

function field(header: Buffer, offset: number, width: number, value: string): void {
  if (Buffer.byteLength(value) > width) throw new Error(`Tar field overflows: ${value}`);
  header.write(value, offset, width, "utf8");
}

function octal(value: number, width: number): string {
  const digits = value.toString(8);
  if (digits.length > width - 1) {
    throw new Error(`Value does not fit in ${String(width)} octal digits`);
  }
  return digits.padStart(width - 1, "0") + "\0";
}

function header(path: string, bytes: number): Buffer {
  const result = Buffer.alloc(BLOCK);
  field(result, 0, 100, path);
  field(result, 100, 8, octal(0o644, 8));
  field(result, 108, 8, octal(0, 8));
  field(result, 116, 8, octal(0, 8));
  field(result, 124, 12, octal(bytes, 12));
  field(result, 136, 12, octal(0, 12));
  field(result, 148, 8, "        ");
  field(result, 156, 1, "0");
  field(result, 257, 6, "ustar\0");
  field(result, 263, 2, "00");
  let checksum = 0;
  for (const byte of result) checksum += byte;
  field(result, 148, 8, octal(checksum, 8));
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
  parts.push(Buffer.alloc(BLOCK * 2));
  return Buffer.concat(parts);
}

function main(): number {
  const [sourceArgument, outputArgument] = process.argv.slice(2);
  if (!sourceArgument) {
    console.error("Usage: node scripts/pack-lab-minecraft.ts <assets-dir> [output-dir]");
    return 1;
  }
  const source = resolve(sourceArgument);
  const output = resolve(outputArgument ?? join(import.meta.dirname, "../shared/lab-minecraft/assets"));
  const entries: Entry[] = [];
  collect(source, "", entries);
  entries.sort((left, right) => (left.path < right.path ? -1 : left.path > right.path ? 1 : 0));
  if (entries.length === 0) throw new Error(`No assets found under ${source}`);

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
  writeFileSync(join(output, "manifest.json"), `${JSON.stringify(manifest, null, 2)}\n`);
  console.log(
    `Packed ${entries.length.toString()} files into ${packed.length.toString()} bytes with sha256 ${manifest.archive_sha256}`,
  );
  return 0;
}

process.exit(main());

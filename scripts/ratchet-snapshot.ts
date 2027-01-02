// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only


import { execFileSync } from "node:child_process";
import { closeSync, lstatSync, mkdtempSync, openSync, readFileSync, readSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { countLines, isCodeFile } from "./check-file-length.ts";
import { stripRust } from "./ratchet-rust.ts";

const MAX_GIT_OUTPUT = 67_108_864;
const SCAN_CHUNK_BYTES = 65_536;
const NOT_FOUND = -1;
const NUL = "\0";
const NEWLINE = "\n";
const CARRIAGE_RETURN = "\r";
const BACKSLASH = "\\";
const FORWARD_SLASH = "/";
const BYTE_ZERO = 0;

export function normalizePath(file: string): string {
  return file.replaceAll(BACKSLASH, FORWARD_SLASH);
}

export function normalizeText(text: string): string {
  return text.replaceAll(CARRIAGE_RETURN + NEWLINE, NEWLINE);
}

export function compareUtf16(left: string, right: string): number {
  if (left < right) {
    return NOT_FOUND;
  }
  if (left > right) {
    return 1;
  }
  return 0;
}

function isRegularFile(path: string): boolean {
  return lstatSync(path, { throwIfNoEntry: false })?.isFile() ?? false;
}

const TREE_ENTRY = /^100(?:644|755) blob ([a-f0-9]+)\t([^]*)$/;

function containsZeroByte(file: number): boolean {
  const buffer = Buffer.alloc(SCAN_CHUNK_BYTES);
  let offset = 0;
  for (;;) {
    const count = readSync(file, buffer, 0, buffer.length, offset);
    if (count === 0) return false;
    if (buffer.subarray(0, count).includes(BYTE_ZERO)) return true;
    offset += count;
  }
}

function oversizedBinary(root: string, object: string): boolean {
  const directory = mkdtempSync(join(tmpdir(), "ratchet-blob-"));
  try {
    const file = openSync(join(directory, "blob"), "wx+");
    try {
      execFileSync("git", ["cat-file", "blob", object], { cwd: root, stdio: ["ignore", file, "pipe"] });
      return containsZeroByte(file);
    } finally {
      closeSync(file);
    }
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
}

function readBatch(root: string, objects: Map<string, number>, cache: Map<string, Buffer | null>): void {
  const data = execFileSync("git", ["cat-file", "--batch"], {
    cwd: root,
    input: [...objects.keys()].join(NEWLINE) + NEWLINE,
    maxBuffer: MAX_GIT_OUTPUT,
  });
  let offset = 0;
  for (const [object, size] of objects) {
    const end = data.indexOf(NEWLINE, offset);
    if (end < offset || data.toString("ascii", offset, end) !== `${object} blob ${String(size)}`) {
      throw new Error(`ratchet: unexpected object header for ${object}`);
    }
    offset = end + 1;
    const bytes = data.subarray(offset, offset + size);
    if (bytes.length !== size || data.toString("ascii", offset + size, offset + size + 1) !== NEWLINE) {
      throw new Error(`ratchet: incomplete blob ${object}`);
    }
    cache.set(object, bytes.includes(BYTE_ZERO) ? null : Buffer.from(bytes));
    offset += size + 1;
  }
}

function snapshotSources(root: string, revision: string | undefined): ReadonlyMap<string, string> {
  const args = revision === undefined ? ["ls-files", "-z"] : ["ls-tree", "-rz", "--full-tree", revision];
  const output = execFileSync("git", args, { cwd: root, encoding: "utf8", maxBuffer: MAX_GIT_OUTPUT });
  const sources = new Map<string, string>();
  for (const entry of output.split(NUL)) {
    const treeEntry = revision === undefined ? undefined : TREE_ENTRY.exec(entry);
    const path = revision === undefined ? entry : treeEntry?.[2];
    if (!path || (revision === undefined && !isRegularFile(join(root, path)))) {
      continue;
    }
    const file = normalizePath(path);
    if (sources.has(file) && (revision !== undefined || sources.get(file) !== path)) {
      throw new Error(`ratchet: tracked paths collide after normalisation at ${path}`);
    }
    sources.set(file, treeEntry?.[1] ?? path);
  }
  return sources;
}

export class RepositorySnapshot {
  readonly root: string;
  readonly files: readonly string[];
  private readonly fileSet: ReadonlySet<string>;
  private readonly sourcePaths: ReadonlyMap<string, string>;
  private readonly revision: string | undefined;
  private readonly textCache = new Map<string, string>();
  private readonly byteCache = new Map<string, Buffer>();
  private readonly binaryFiles = new Set<string>();
  private readonly strippedCache = new Map<string, string>();

  constructor(root: string, revision?: string) {
    this.root = root;
    this.revision = revision;
    this.sourcePaths = snapshotSources(root, revision);
    this.files = [...this.sourcePaths.keys()].sort(compareUtf16);
    this.fileSet = new Set(this.files);
  }

  has(file: string): boolean {
    return this.fileSet.has(file);
  }

  preload(): this {
    if (!this.revision || !this.files.length) return this;
    const objects = [...new Set(this.sourcePaths.values())];
    const sizes = execFileSync("git", ["cat-file", "--batch-check=%(objectsize)"], {
      cwd: this.root, input: objects.join(NEWLINE) + NEWLINE, encoding: "utf8", maxBuffer: MAX_GIT_OUTPUT,
    }).trimEnd().split(NEWLINE);
    const cache = new Map<string, Buffer | null>();
    const pending = new Map<string, number>();
    let bytes = 0;
    for (const [index, object] of objects.entries()) {
      const size = Number(sizes[index]);
      if (!Number.isSafeInteger(size) || size < 0) throw new Error(`ratchet: invalid blob size for ${object}`);
      const length = size + `${object} blob ${String(size)}\n\n`.length;
      if (length > MAX_GIT_OUTPUT) {
        if (!oversizedBinary(this.root, object)) throw new Error(`ratchet: oversized text blob ${object}`);
        cache.set(object, null);
        continue;
      }
      if (pending.size && bytes + length > MAX_GIT_OUTPUT) {
        readBatch(this.root, pending, cache);
        pending.clear();
        bytes = 0;
      }
      pending.set(object, size);
      bytes += length;
    }
    if (pending.size) readBatch(this.root, pending, cache);
    for (const [file, object] of this.sourcePaths) {
      const content = cache.get(object);
      if (content === undefined) throw new Error(`ratchet: missing blob ${object}`);
      if (content === null) this.binaryFiles.add(file);
      else this.byteCache.set(file, content);
    }
    return this;
  }

  readBytes(file: string): Buffer {
    const cached = this.byteCache.get(file);
    if (cached !== undefined) {
      return cached;
    }
    const source = this.sourcePaths.get(file);
    const bytes = this.revision === undefined
      ? this.readWorkingFile(file, source ?? file)
      : this.readBlob(file, source);
    this.byteCache.set(file, bytes);
    return bytes;
  }

  private readWorkingFile(file: string, source: string): Buffer {
    const path = join(this.root, source);
    if (!isRegularFile(path)) {
      throw new Error(`ratchet: refusing to read non-regular file ${file}`);
    }
    return readFileSync(path);
  }

  private readBlob(file: string, object: string | undefined): Buffer {
    if (object === undefined) {
      throw new Error(`ratchet: missing tracked file ${file}`);
    }
    return execFileSync("git", ["cat-file", "blob", object], { cwd: this.root, maxBuffer: MAX_GIT_OUTPUT });
  }

  readText(file: string): string {
    const cached = this.textCache.get(file);
    if (cached !== undefined) {
      return cached;
    }
    const text = normalizeText(this.readBytes(file).toString("utf8"));
    this.textCache.set(file, text);
    return text;
  }

  isBinary(file: string): boolean {
    return this.binaryFiles.has(file) || this.readBytes(file).includes(BYTE_ZERO);
  }

  codeFiles(): readonly string[] {
    return this.files.filter(isCodeFile);
  }

  lineCount(file: string): number {
    return countLines(this.readText(file));
  }

  strippedRust(file: string): string {
    const cached = this.strippedCache.get(file);
    if (cached !== undefined) {
      return cached;
    }
    const stripped = stripRust(this.readText(file));
    this.strippedCache.set(file, stripped);
    return stripped;
  }
}

export function filesWithExtension(
  snapshot: RepositorySnapshot,
  extension: string,
): readonly string[] {
  return snapshot.files.filter((file) => file.endsWith(extension));
}

export function productionRustFiles(
  snapshot: RepositorySnapshot,
): readonly string[] {
  return filesWithExtension(snapshot, ".rs").filter(
    (file) => !file.startsWith("tests/"),
  );
}

export function rustFilesUnder(
  snapshot: RepositorySnapshot,
  prefix: string,
): readonly string[] {
  return filesWithExtension(snapshot, ".rs").filter((file) =>
    file.startsWith(prefix),
  );
}

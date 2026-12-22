// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

// Offline transform for the five static TrueType faces produced by build-ui-fonts.ts.
// Only simple outlines with matching point counts share coordinate streams. All
// other bytes, including the original flags, offsets and checksums, stay verbatim.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";

const weights = 5;
const maxBytes = 67_108_864;
const word = 2;
const dword = 4;
const directoryStart = 12;
const recordSize = 16;
const tableOffset = 8;
const locaFormat = 50;
const glyphHeader = 10;
const repeatFlag = 0x08;
const shortX = 0x02;
const shortY = 0x04;
const sameOrPositiveShift = 3;
const maxShort = 255;
const byteBits = 8;

function at<T>(items: ArrayLike<T>, index: number): T {
  const value = items[index];
  if (value === undefined) throw new Error("Truncated font data");
  return value;
}

function table(font: Buffer, tag: string): number {
  const end = directoryStart + font.readUInt16BE(dword) * recordSize;
  for (let pos = directoryStart; pos < end; pos += recordSize) {
    if (font.toString("ascii", pos, pos + dword) === tag) return font.readUInt32BE(pos + tableOffset);
  }
  throw new Error(`Missing TrueType table ${tag}`);
}

function face(font: Buffer): { font: Buffer; offsets: number[]; cursor: number } {
  if (font.readInt16BE(table(font, "head") + locaFormat) !== 1) {
    throw new Error("Expected long TrueType glyph offsets");
  }
  const count = font.readUInt16BE(table(font, "maxp") + dword);
  const loca = table(font, "loca");
  const glyf = table(font, "glyf");
  const offsets = Array.from({ length: count + 1 }, (_, i) => glyf + font.readUInt32BE(loca + dword * i));
  return { font, offsets, cursor: 0 };
}

type Face = ReturnType<typeof face>;
type Outline = { start: number; end: number; axes: [number[], number[]] };

// The sign and width of each coordinate step are stored in the glyph's flags.
// Keep a glyph literal if its bytes use a longer encoding than necessary.
function outline({ font, offsets }: Face, index: number): Outline | undefined {
  const offset = at(offsets, index);
  const end = at(offsets, index + 1);
  if (end === offset) return undefined;
  const contours = font.readInt16BE(offset);
  if (contours <= 0) return undefined;
  const instructions = offset + glyphHeader + contours * word;
  const points = font.readUInt16BE(instructions - word) + 1;
  let cursor = instructions + word + font.readUInt16BE(instructions);
  const flags: number[] = [];
  while (flags.length < points) {
    const flag = font.readUInt8(cursor++);
    const repeats = flag & repeatFlag ? font.readUInt8(cursor++) : 0;
    for (let i = 0; i <= repeats; i++) flags.push(flag);
  }
  const start = cursor;
  const encoding = { canonical: true };
  function axis(short: number): number[] {
    const positive = short << sameOrPositiveShift;
    return flags.map((flag) => {
      if (flag & short) {
        const step = font.readUInt8(cursor++);
        if (!step) encoding.canonical = false;
        return flag & positive ? step : -step;
      }
      if (flag & positive) return 0;
      const step = font.readInt16BE(cursor);
      cursor += word;
      if (Math.abs(step) <= maxShort) encoding.canonical = false;
      return step;
    });
  }
  const axes: Outline["axes"] = [axis(shortX), axis(shortY)];
  return encoding.canonical && cursor === end ? { start, end, axes } : undefined;
}

function u16(value: number): Buffer {
  const bytes = Buffer.alloc(word);
  bytes.writeUInt16LE(value);
  return bytes;
}

function u32(value: number): Buffer {
  const bytes = Buffer.alloc(dword);
  bytes.writeUInt32LE(value);
  return bytes;
}

// Separate high and low bytes so the repeated high bytes compress together.
function planes(values: number[]): Buffer {
  const bytes = Buffer.alloc(values.length * word);
  for (const [i, value] of values.entries()) {
    bytes[i] = value;
    bytes[i + values.length] = value >> byteBits;
  }
  return bytes;
}

type Shift = { offsets: number[]; uses: number; id: number };

class FontPack {
  private readonly shifts = new Map<string, Shift>();
  private readonly steps: number[] = [];
  private readonly indices: Shift[] = [];
  private readonly literals: Buffer[] = [];

  // The same change in stroke width appears in many characters. Index offsets
  // from Regular at absolute points, before TrueType takes successive differences.
  private axis(axes: number[][]): void {
    const position = axes.map(() => 0);
    for (const [i, step] of at(axes, 0).entries()) {
      for (const [j, values] of axes.entries()) position[j] = at(position, j) + at(values, i);
      const offsets = position.slice(1).map((p) => p - at(position, 0));
      const key = offsets.join(",");
      let shift = this.shifts.get(key);
      if (!shift) {
        shift = { offsets, uses: 0, id: 0 };
        this.shifts.set(key, shift);
      }
      shift.uses++;
      this.steps.push(step);
      this.indices.push(shift);
    }
  }

  private literal(bytes: Buffer): void {
    this.literals.push(u32(bytes.length), bytes);
  }

  glyph(faces: Face[], index: number): void {
    const glyphs = faces.map((item) => outline(item, index)).filter((g) => g !== undefined);
    if (glyphs.length !== weights) return;
    const points = at(glyphs, 0).axes[0].length;
    if (glyphs.some((g) => g.axes[0].length !== points)) return;
    this.literals.push(u16(points));
    for (const [i, glyph] of glyphs.entries()) {
      const item = at(faces, i);
      this.literal(item.font.subarray(item.cursor, glyph.start));
      item.cursor = glyph.end;
    }
    this.axis(glyphs.map((g) => g.axes[0]));
    this.axis(glyphs.map((g) => g.axes[1]));
  }

  finish(faces: Face[]): Buffer {
    this.literals.push(u16(0));
    for (const item of faces) this.literal(item.font.subarray(item.cursor));
    const shifts = [...this.shifts.values()].sort((a, b) => b.uses - a.uses);
    const table = Buffer.alloc(shifts.length * (weights - 1) * word);
    let cursor = 0;
    for (const [i, shift] of shifts.entries()) {
      shift.id = i;
      for (const value of shift.offsets) cursor = table.writeInt16LE(value, cursor);
    }
    const data = Buffer.concat([
      u32(this.steps.length), u16(shifts.length), table, planes(this.steps),
      planes(this.indices.map((shift) => shift.id)), ...this.literals,
    ]);
    if (data.length > maxBytes) throw new Error("UI font pack exceeds the decoder limit");
    const compressed = execFileSync("xz", ["-8", "--threads=1", "--stdout"], {
      input: data, windowsHide: true, maxBuffer: maxBytes,
    });
    const hashes = faces.map(({ font }) => createHash("sha256").update(font).digest());
    return Buffer.concat([...hashes, compressed]);
  }
}

export function packUiFonts(fonts: Buffer[]): Buffer {
  const faces = fonts.map(face);
  const count = at(faces, 0).offsets.length - 1;
  if (faces.length !== weights || faces.some((item) => item.offsets.length !== count + 1)) {
    throw new Error("Expected five UI weights with matching glyph order");
  }
  const pack = new FontPack();
  for (let i = 0; i < count; i++) pack.glyph(faces, i);
  return pack.finish(faces);
}

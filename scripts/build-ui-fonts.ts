// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

// Offline asset preparation only. Desktop builds read the checked-in faces.
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempDisposableSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { packUiFonts } from "./pack-ui-fonts.ts";

const assets = resolve(import.meta.dirname, "../frontend/ui/assets");
const output = join(assets, "fonts");
const family = "Axolotl UI";
const weights = { Regular: 400, Medium: 500, SemiBold: 600, Bold: 700, ExtraBold: 800 };

function fonttools(dir: string, ...args: string[]): void {
  execFileSync("fonttools", args, {
    cwd: dir,
    env: { ...process.env, PYTHONHASHSEED: "0", SOURCE_DATE_EPOCH: "1797897600" },
    windowsHide: true,
    stdio: "inherit",
  });
}

function codepoints(dir: string, font: string): Set<string> {
  fonttools(dir, "ttx", "-q", "-f", "-t", "cmap", "-o", "cmap.ttx", font);
  const xml = readFileSync(join(dir, "cmap.ttx"), "utf8");
  const points = new Set<string>();
  for (const [, hex] of xml.matchAll(/<map code="0x([0-9a-f]+)"/gu)) {
    if (hex) points.add(hex);
  }
  if (!points.size) throw new Error(`No character map in ${font}`);
  return points;
}

function prepareCjk(dir: string): Set<string> {
  const latin = codepoints(dir, join(assets, "Onest.ttf"));
  const noto = join(assets, "NotoSansSC.ttf");
  const cjk = [...codepoints(dir, noto)].filter(point => !latin.has(point));
  // Otherwise the merger creates a Chinese 'locl' substitution that replaces
  // the Latin glyphs with Noto's when the operating system locale is zh-CN.
  writeFileSync(join(dir, "cjk.txt"), cjk.join("\n"));
  fonttools(dir, "subset", noto, "--unicodes-file=cjk.txt", "--layout-features=*",
    "--name-IDs=*", "--no-hinting", "--output-file=CJK.ttf");
  return new Set([...latin, ...cjk]);
}

function names(style: string): string {
  const linked = style === "Regular" || style === "Bold";
  const full = `${family} ${style}`;
  const records = {
    0: "Copyright 2021 The Onest Project Authors (https://github.com/googlefonts/onest). " +
       "Copyright 2014-2021 Adobe (http://www.adobe.com/), with Reserved Font Name 'Source'.",
    1: linked ? family : full,
    2: linked ? style : "Regular",
    3: `1.000;AxolotlUI-${style}`,
    4: full,
    5: "Version 1.000",
    6: `AxolotlUI-${style}`,
    10: "Onest and Noto Sans SC combined for Axolotl.",
    13: "Licensed under the SIL Open Font License, Version 1.1.",
    14: "https://openfontlicense.org",
    16: family,
    17: style,
  };
  const tags = Object.entries(records).map(([id, value]) =>
    `<namerecord nameID="${id}" platformID="3" platEncID="1" langID="0x409">${value}</namerecord>`);
  return `<?xml version="1.0" encoding="UTF-8"?>\n<ttFont><name>${tags.join("\n")}</name></ttFont>`;
}

function buildFace(dir: string, style: string, weight: number, expected: Set<string>): Buffer {
  for (const [input, file] of [[join(assets, "Onest.ttf"), "latin"], ["CJK.ttf", "cjk"]] as const) {
    fonttools(dir, "varLib.instancer", "--static", "--update-name-table", "-q", input,
      `wght=${String(weight)}`, "-o", `${file}-static.ttf`);
  }
  fonttools(dir, "merge", "--drop-tables=BASE,STAT,vhea,vmtx", "--output-file=merged.ttf",
    "latin-static.ttf", "cjk-static.ttf");
  writeFileSync(join(dir, "names.ttx"), names(style));
  fonttools(dir, "ttx", "-q", "-f", "--recalc-timestamp", "-m", "merged.ttf", "-o", "face.ttf", "names.ttx");
  const points = codepoints(dir, "face.ttf");
  if (points.size !== expected.size || [...expected].some(point => !points.has(point))) {
    throw new Error(`Character coverage changed in ${style}`);
  }
  console.log(`${style} (${String(weight)}): ${String(points.size)} codepoints`);
  return readFileSync(join(dir, "face.ttf"));
}

using staging = mkdtempDisposableSync(join(tmpdir(), "axolotl-fonts-"));
const expected = prepareCjk(staging.path);
const faces = Object.entries(weights).map(([style, weight]) => buildFace(staging.path, style, weight, expected));
const bundle = packUiFonts(faces);
mkdirSync(output, { recursive: true });
writeFileSync(join(output, "AxolotlUI.fontpack"), bundle);
console.log(`Packed ${String(bundle.length)} bytes`);

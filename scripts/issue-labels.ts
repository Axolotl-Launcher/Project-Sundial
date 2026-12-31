// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only


export const PREFIX = {
  platform: "platform: ",
  module: "module: ",
  version: "version: ",
  type: "type: ",
  status: "status: ",
} as const;

const PLATFORM_VALUES: ReadonlyMap<string, string> = new Map([
  ["windows", "windows"],
  ["linux", "linux"],
  ["macos", "macos"],
  ["all platforms", "all"],
]);

const MODULE_VALUES: ReadonlyMap<string, string> = new Map([
  ["domain", "domain"],
  ["content", "content"],
  ["install", "install"],
  ["launch", "launch"],
  ["state", "state"],
  ["storage", "storage"],
  ["network", "network"],
  ["telemetry", "telemetry"],
  ["scheduler", "scheduler"],
  ["resources", "resources"],
  ["mod metadata", "mod-metadata"],
  ["observability", "observability"],
  ["ui", "ui"],
  ["frontend", "frontend"],
  ["platform shells", "platforms"],
  ["build and tooling", "repository"],
  ["not sure", "unknown"],
]);

export interface Section {
  readonly heading: string;
  readonly value: string;
}

export function sections(body: string): Section[] {
  const lines = body.split("\n");
  const result: Section[] = [];
  let heading: string | null = null;
  let buffer: string[] = [];

  const flush = (): void => {
    if (heading !== null) {
      result.push({ heading, value: buffer.join("\n").trim() });
    }
    buffer = [];
  };

  for (const line of lines) {
    const match = /^###\s+(.+?)\s*$/.exec(line);
    if (match !== null) {
      flush();
      heading = match[1] ?? "";
      continue;
    }
    if (heading !== null) {
      buffer.push(line);
    }
  }
  flush();
  return result;
}

export function answer(body: string, name: string): string | undefined {
  const wanted = name.trim().toLowerCase();
  const found = sections(body).find(
    (section) => section.heading.trim().toLowerCase() === wanted,
  );
  const value = found?.value.trim();
  return value === undefined || value === "" ? undefined : value;
}

export function mapValue(
  table: ReadonlyMap<string, string>,
  value: string | undefined,
  prefix: string,
): string | undefined {
  if (value === undefined) {
    return undefined;
  }
  const key = value.trim().toLowerCase();
  const slug = table.get(key);
  return slug === undefined ? undefined : prefix + slug;
}

export const HEADING = {
  platform: "Platforms affected",
  module: "Affected module",
  version: "Version",
} as const;

export function platformLabels(body: string): string[] {
  const label = mapValue(PLATFORM_VALUES, answer(body, HEADING.platform), PREFIX.platform);
  return label === undefined ? [] : [label];
}

export function moduleLabels(body: string): string[] {
  const raw = answer(body, HEADING.module);
  const label = mapValue(MODULE_VALUES, raw, PREFIX.module);
  return label === undefined ? [] : [label];
}

export function versionLabels(body: string): string[] {
  const raw = answer(body, HEADING.version);
  if (raw === undefined) {
    return [];
  }
  const match = /^v?(\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)$/.exec(raw.trim());
  return match?.[1] === undefined ? [] : [PREFIX.version + match[1]];
}

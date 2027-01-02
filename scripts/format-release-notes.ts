// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import { readFileSync } from "node:fs";

const CHANGE = /^(?<bullet>[*-] )(?<title>.+?)(?<credit> by @\S+ in https:\/\/github\.com\/[^/\s]+\/[^/\s]+\/pull\/\d+\s*)$/u;
const CONVENTIONAL_TITLE = /^(?<type>feat|fix|docs|refactor|perf|test|build|ci|chore|revert|style)(?:\([a-z0-9._-]+\))?(?<breaking>!)?: (?<description>.+)$/u;
const MAINTENANCE_TYPES = new Set(["ci", "chore", "test"]);

export function formatReleaseNotes(notes: string): string {
  let inContributors = false;
  const lines = notes.split(/\r?\n/u).flatMap((line) => {
    if (/^#{1,6} /u.test(line)) inContributors = /^#{1,6} New Contributors\s*$/u.test(line);
    if (inContributors) return [line];
    const entry = CHANGE.exec(line)?.groups;
    if (entry?.title === undefined || entry.bullet === undefined || entry.credit === undefined) return [line];
    const subject = CONVENTIONAL_TITLE.exec(entry.title)?.groups;
    if (subject?.type === undefined || subject.description === undefined) return [line];
    const breaking = subject.breaking === "!";
    if (!breaking && MAINTENANCE_TYPES.has(subject.type)) return [];
    return [`${entry.bullet}${breaking ? "**Breaking:** " : ""}${subject.description}${entry.credit}`];
  });
  const body = lines.join("\n").replace(/^## What's Changed\n(?=\s*(?:## |\*\*Full Changelog\*\*|$))/mu, "");
  return `${body.trim()}\n`;
}

if (import.meta.main) {
  process.stdout.write(formatReleaseNotes(readFileSync(0, "utf8")));
}

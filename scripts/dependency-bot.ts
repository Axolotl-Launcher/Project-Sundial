// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

const AUTOMATED_DEPENDENCY_AUTHORS = new Set(["dependabot[bot]", "dependabot-preview[bot]"]);
const DEPENDENCY_BOT_HEADLINE = /^(?:Bumps?|Updates?)\b/iu;
const DEPENDENCY_BOT_LINK = /https:\/\/github\.com\/[^\s)]+/;

export interface AutomatedDependencyReport {
  readonly problems: readonly string[];
  readonly gates: number;
  readonly checked: number;
}

export function isAutomatedDependencyAuthor(author: string | undefined): boolean {
  return author !== undefined && AUTOMATED_DEPENDENCY_AUTHORS.has(author.trim().toLowerCase());
}

export function automatedDependencyBodyReport(body: string): AutomatedDependencyReport {
  const trimmed = body.trim();
  if (trimmed.length === 0) {
    return { problems: ["pull request body is empty"], gates: 0, checked: 0 };
  }
  if (!DEPENDENCY_BOT_HEADLINE.test(trimmed) || !DEPENDENCY_BOT_LINK.test(trimmed)) {
    return {
      problems: ["automated dependency pull request body must keep its update summary and upstream links"],
      gates: 0,
      checked: 0,
    };
  }
  return { problems: [], gates: 0, checked: 0 };
}

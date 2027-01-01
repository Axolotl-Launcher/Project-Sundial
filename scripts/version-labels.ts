// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only


import { execFileSync } from "node:child_process";

export const VERSION_COLOR = "bfd4f2";

export function ensureVersionLabel(label: string): void {
  execFileSync(
    "gh",
    [
      "label",
      "create",
      label,
      "--color",
      VERSION_COLOR,
      "--description",
      "Version a report or pull request belongs to",
      "--force",
    ],
    { stdio: "inherit" },
  );
}

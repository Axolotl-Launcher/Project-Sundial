// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import { join } from "node:path";

export const fontLicenses = ["NotoSansSC-OFL.txt", "Onest-OFL.txt"].map((name) => ({
  name,
  source: join(import.meta.dirname, "../frontend/ui/assets", name),
}));

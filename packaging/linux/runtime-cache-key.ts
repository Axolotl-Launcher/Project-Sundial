// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only


import { parseArchitecture, runtimeCacheKey } from "./appimage-runtime.ts";
import { argument } from "./package.ts";

const architecture = parseArchitecture(argument(process.argv[2], "architecture"));
console.log(runtimeCacheKey(architecture));

// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

export interface Offender {
  readonly path: string;
  readonly line?: number;
  readonly detail?: string;
  readonly subject?: string;
}

export interface MetricValue {
  readonly actual: number;
  readonly offenders: readonly Offender[];
}

export type Direction = "ceiling" | "floor";

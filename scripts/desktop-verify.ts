// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import { spawn, spawnSync, type ChildProcess } from "node:child_process";
import {
  closeSync,
  existsSync,
  fstatSync,
  mkdirSync,
  openSync,
  readdirSync,
  readSync,
  rmSync,
  type Dirent,
} from "node:fs";
import { dirname, join, resolve } from "node:path";

const PROBE_TIMEOUT_MS = 120_000;
const KILL_GRACE_MS = 5_000;
export const LOG_TAIL_LINES = 40;
export const LOG_TAIL_BYTES = 16_384;
const LOG_FILE_LIMIT = 8;
const LOG_DIRECTORY_DEPTH = 3;
const STARTUP_PROBE_VARIABLE = "AXLAUNCHER_STARTUP_PROBE";

export interface ProbeExit {
  readonly code: number | null;
  readonly signal: NodeJS.Signals | null;
  readonly timedOut: boolean;
  readonly error: Error | undefined;
}

export function startupProbeMarker(directory: string, pid: number): string {
  return resolve(directory, "target", `startup-probe-${String(pid)}.ready`);
}

export function startupProbePassed(
  outcome: Pick<ProbeExit, "code" | "timedOut">,
  ready: boolean,
): boolean {
  return !outcome.timedOut && outcome.code === 0 && ready;
}

function terminateChild(child: ChildProcess): void {
  if (child.pid === undefined) return;
  if (process.platform === "win32") {
    const killed = spawnSync("taskkill", ["/pid", String(child.pid), "/T", "/F"], { stdio: "ignore" });
    if (killed.error !== undefined || killed.status !== 0) child.kill();
    return;
  }
  try {
    process.kill(-child.pid, "SIGKILL");
  } catch (error) {
    if (!(error instanceof Error && "code" in error && error.code === "ESRCH")) {
      child.kill("SIGKILL");
    }
  }
}

function waitForProbe(child: ChildProcess): Promise<ProbeExit> {
  return new Promise((resolveExit) => {
    let settled = false;
    let timedOut = false;
    let spawnError: Error | undefined;
    let killFallback: NodeJS.Timeout | undefined;
    const deadline = setTimeout(() => {
      timedOut = true;
      terminateChild(child);
      killFallback = setTimeout(() => {
        terminateChild(child);
        finish(null, null);
      }, KILL_GRACE_MS);
    }, PROBE_TIMEOUT_MS);
    const finish = (code: number | null, signal: NodeJS.Signals | null): void => {
      if (settled) return;
      settled = true;
      clearTimeout(deadline);
      if (killFallback !== undefined) clearTimeout(killFallback);
      resolveExit({ code, signal, timedOut, error: spawnError });
    };
    child.once("error", (error) => {
      spawnError = error;
      finish(null, null);
    });
    child.once("close", (code, signal) => {
      finish(code, signal);
    });
  });
}

export function readLogTail(path: string): string[] | undefined {
  let descriptor: number;
  try {
    descriptor = openSync(path, "r");
  } catch {
    return undefined;
  }
  try {
    const size = fstatSync(descriptor).size;
    const length = Math.min(size, LOG_TAIL_BYTES);
    const buffer = Buffer.alloc(length);
    let read = 0;
    while (read < length) {
      const chunk = readSync(descriptor, buffer, read, length - read, size - length + read);
      if (chunk === 0) break;
      read += chunk;
    }
    const text = buffer.subarray(0, read).toString("utf8").replaceAll("\r\n", "\n");
    return text.split("\n").slice(-LOG_TAIL_LINES);
  } catch {
    return undefined;
  } finally {
    closeSync(descriptor);
  }
}

function printLogTail(path: string, remaining: { count: number }): void {
  if (remaining.count <= 0) return;
  const lines = readLogTail(path);
  if (lines === undefined) return;
  remaining.count -= 1;
  console.error(`--- ${path} ---`);
  console.error(lines.join("\n"));
}

function printLogDirectory(
  directory: string,
  depth: number,
  remaining: { count: number },
): void {
  if (depth > LOG_DIRECTORY_DEPTH || remaining.count <= 0) return;
  let entries: Dirent[];
  try {
    entries = readdirSync(directory, { withFileTypes: true });
  } catch {
    return;
  }
  for (const entry of entries) {
    if (remaining.count <= 0) return;
    const path = join(directory, entry.name);
    if (entry.isDirectory()) {
      printLogDirectory(path, depth + 1, remaining);
      continue;
    }
    if (entry.name.endsWith(".log")) printLogTail(path, remaining);
  }
}

function reportProbeLogs(dataDirectory: string): void {
  console.error(`Logs from the isolated data root ${dataDirectory}:`);
  const remaining = { count: LOG_FILE_LIMIT };
  printLogDirectory(resolve(dataDirectory, "logs"), 0, remaining);
}

export function probeFailureReason(outcome: ProbeExit): string {
  if (outcome.timedOut) return `did not exit within ${String(PROBE_TIMEOUT_MS)} ms`;
  if (outcome.error !== undefined) return `could not start: ${outcome.error.message}`;
  if (outcome.code === null) return `terminated by signal ${String(outcome.signal)}`;
  if (outcome.code !== 0) return `exited with code ${String(outcome.code)}`;
  return "exited without writing the startup probe marker";
}

function reportProbeFailure(
  outcome: ProbeExit,
  env: NodeJS.ProcessEnv,
  executable: string,
): void {
  const reason = probeFailureReason(outcome);
  console.error(`Startup verification failed: ${executable} ${reason}.`);
  const dataDirectory = env.AXLAUNCHER_DATA_DIR;
  if (dataDirectory !== undefined && dataDirectory.length > 0) reportProbeLogs(dataDirectory);
}

export async function verifyStartup(
  executable: string,
  env: NodeJS.ProcessEnv,
  directory: string,
): Promise<number> {
  const marker = startupProbeMarker(directory, process.pid);
  mkdirSync(dirname(marker), { recursive: true });
  rmSync(marker, { force: true });
  const child = spawn(executable, [], {
    cwd: directory,
    env: { ...env, [STARTUP_PROBE_VARIABLE]: marker },
    stdio: "inherit",
    detached: process.platform !== "win32",
  });
  const outcome = await waitForProbe(child);
  const ready = existsSync(marker);
  rmSync(marker, { force: true });
  if (startupProbePassed(outcome, ready)) {
    console.error("Startup verification passed: the main window opened and the launcher exited cleanly.");
    return 0;
  }
  reportProbeFailure(outcome, env, executable);
  return 1;
}

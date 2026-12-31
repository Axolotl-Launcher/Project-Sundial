import { spawn, spawnSync, type ChildProcess } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, type Dirent } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { parseEnv } from "node:util";

const root = resolve(import.meta.dirname, "..");
const NODE_ARGUMENT_OFFSET = 2;
const PROBE_TIMEOUT_MS = 120_000;
const KILL_GRACE_MS = 5_000;
const LOG_TAIL_LINES = 40;
const DESKTOP_BINARY = "axlauncher";
const STARTUP_PROBE_FEATURE = "startup-probe";
const STARTUP_PROBE_VARIABLE = "AXLAUNCHER_STARTUP_PROBE";
const ISOLATED_DATA_ROOTS: Readonly<Record<string, string>> = {
  build: "build-data",
  "build:verify": "build-data",
  dev: "dev-data",
  "dev:verify": "dev-data",
};
const DESKTOP_ISOLATED_MODES: ReadonlySet<string> = new Set(["build", "build:verify", "dev:verify"]);
const BUILD_MODES: ReadonlySet<string> = new Set(["build", "build:test", "build:verify", "build:release"]);
const platforms: Partial<Record<NodeJS.Platform, string>> = {
  win32: "windows",
  linux: "linux",
  darwin: "macos",
};
interface Artifact {
  reason?: string;
  env?: [string, string][];
  target?: { name?: string };
  executable?: string;
  message?: { rendered?: string };
}
export type BuildBehavior = "interactive" | "verify" | "build-only";
export interface DesktopBuildPlan {
  readonly args: string[];
  readonly behavior: BuildBehavior;
}
interface ProbeExit {
  readonly code: number | null;
  readonly signal: NodeJS.Signals | null;
  readonly timedOut: boolean;
  readonly error: Error | undefined;
}

export function isolatedDataDirectory(
  mode: string | undefined,
  inherited: NodeJS.ProcessEnv,
  directory: string,
): string | undefined {
  if (mode === undefined) return undefined;
  const name = ISOLATED_DATA_ROOTS[mode];
  if (name === undefined) return undefined;
  const override = inherited.AXLAUNCHER_DATA_DIR;
  if (override !== undefined && override.length > 0) return undefined;
  return resolve(directory, "target", name);
}

export function desktopBuildPlan(
  mode: string,
  platform: string,
  rest: readonly string[],
): DesktopBuildPlan | undefined {
  const desktop = `axlauncher_platform_${platform}`;
  if (BUILD_MODES.has(mode)) {
    const args = ["build", "--locked", "--release", "-p", desktop];
    if (mode === "build:verify") args.push("--features", STARTUP_PROBE_FEATURE);
    args.push(...rest);
    let behavior: BuildBehavior = "interactive";
    if (mode === "build:release") behavior = "build-only";
    else if (mode === "build:verify") behavior = "verify";
    return { args, behavior };
  }
  if (mode === "dev:verify") {
    return {
      args: ["build", "--locked", "-p", desktop, "--features", STARTUP_PROBE_FEATURE, ...rest],
      behavior: "verify",
    };
  }
  return undefined;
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

async function cargoArtifact(
  args: string[],
  name: string,
  output: (message: Artifact) => string | undefined,
  env: NodeJS.ProcessEnv = process.env,
  onBuildScript?: (message: Artifact) => void,
): Promise<string> {
  const cargo = spawn("cargo", [...args, "--message-format=json-render-diagnostics"], {
    cwd: root, env, stdio: ["inherit", "pipe", "inherit"],
  });
  const exit = new Promise<number | null>((resolveExit, reject) => {
    cargo.once("error", reject);
    cargo.once("close", resolveExit);
  });
  let artifact: string | undefined;
  const lines = createInterface({ input: cargo.stdout });
  for await (const line of lines) {
    const message = JSON.parse(line) as Artifact;
    if (message.message?.rendered) process.stderr.write(message.message.rendered);
    if (message.reason === "build-script-executed") onBuildScript?.(message);
    if (message.reason === "compiler-artifact" && message.target?.name === name) {
      artifact = output(message) ?? artifact;
    }
  }
  if (await exit !== 0 || !artifact) throw new Error(`Cargo did not produce ${name}`);
  return artifact;
}

function exec(program: string, args: string[], env = process.env): number {
  const result = spawnSync(program, args, { cwd: root, env, stdio: "inherit" });
  if (result.error) throw result.error;
  return result.status ?? 1;
}

function runEmbeddedSmoke(executable: string, env: NodeJS.ProcessEnv, rest: string[]): number {
  const selection = env.AXLAUNCHER_NATIVE_FORGE_SMOKE === "1" ? "--include-ignored" : "--ignored";
  return exec("cargo", [
    "test", "--locked", "-p", "axlauncher_policy_tests", "--test", "embedded_workers", "--", selection,
    "--test-threads=1",
    ...rest.filter((argument) => argument !== "--release"),
  ], { ...env, AXLAUNCHER_EXECUTABLE: executable, AXLAUNCHER_SMOKE_EXE: executable });
}

function productionKey(directory: string): string | undefined {
  let contents: string;
  try {
    contents = readFileSync(resolve(directory, ".env.prod"), "utf8");
  } catch (error) {
    if (error instanceof Error && "code" in error && error.code === "ENOENT") return undefined;
    throw error;
  }
  return parseEnv(contents.trimStart()).CURSEFORGE_API_KEY?.trim();
}

export function configureBuildMode(
  mode: string | undefined,
  directory: string,
  inherited: NodeJS.ProcessEnv,
): { mode: string | undefined; env: NodeJS.ProcessEnv } {
  if (mode === undefined || !BUILD_MODES.has(mode)) return { mode, env: inherited };
  const env = { ...inherited };
  if (mode === "build:release") {
    env.CARGO_PROFILE_RELEASE_LTO = "fat";
    env.CARGO_PROFILE_RELEASE_CODEGEN_UNITS = "1";
  }
  const override = inherited.CURSEFORGE_API_KEY?.trim();
  const key = override || productionKey(directory);
  if (key) {
    if (!/^[!-~]+$/.test(key)) throw new Error("CURSEFORGE_API_KEY must contain only visible ASCII characters");
    env.CURSEFORGE_API_KEY = key;
    console.error(`CurseForge build key supplied by ${override ? "the environment" : ".env.prod"}`);
  } else {
    delete env.CURSEFORGE_API_KEY;
    console.error("Building without a CurseForge key");
  }
  return { mode: "build", env };
}

function withDesktopIsolation(
  mode: string | undefined,
  env: NodeJS.ProcessEnv,
): NodeJS.ProcessEnv {
  if (mode === undefined || !DESKTOP_ISOLATED_MODES.has(mode)) return env;
  const directory = isolatedDataDirectory(mode, env, root);
  return directory === undefined ? env : { ...env, AXLAUNCHER_DATA_DIR: directory };
}

function terminateChild(child: ChildProcess): void {
  if (child.pid === undefined) return;
  if (process.platform === "win32") {
    const killed = spawnSync("taskkill", ["/pid", String(child.pid), "/T", "/F"], { stdio: "ignore" });
    if (killed.error !== undefined) child.kill();
    return;
  }
  child.kill("SIGKILL");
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

function printLogTail(path: string): void {
  let text: string;
  try {
    text = readFileSync(path, "utf8");
  } catch {
    return;
  }
  const lines = text.replaceAll("\r\n", "\n").split("\n");
  console.error(`--- ${path} ---`);
  console.error(lines.slice(-LOG_TAIL_LINES).join("\n"));
}

function printLogDirectory(directory: string): void {
  let entries: Dirent[];
  try {
    entries = readdirSync(directory, { withFileTypes: true });
  } catch {
    return;
  }
  for (const entry of entries) {
    const path = join(directory, entry.name);
    if (entry.isDirectory()) {
      printLogDirectory(path);
      continue;
    }
    if (entry.name.endsWith(".log")) printLogTail(path);
  }
}

function reportProbeLogs(dataDirectory: string): void {
  console.error(`Logs from the isolated data root ${dataDirectory}:`);
  printLogDirectory(resolve(dataDirectory, "logs"));
}

function reportProbeFailure(
  outcome: ProbeExit,
  env: NodeJS.ProcessEnv,
  executable: string,
): void {
  let reason = "exited without writing the startup probe marker";
  if (outcome.timedOut) reason = `did not exit within ${String(PROBE_TIMEOUT_MS)} ms`;
  else if (outcome.error !== undefined) reason = `could not start: ${outcome.error.message}`;
  else if (outcome.code === null) reason = `terminated by signal ${String(outcome.signal)}`;
  else if (outcome.code !== 0) reason = `exited with code ${String(outcome.code)}`;
  console.error(`Startup verification failed: ${executable} ${reason}.`);
  const dataDirectory = env.AXLAUNCHER_DATA_DIR;
  if (dataDirectory !== undefined && dataDirectory.length > 0) reportProbeLogs(dataDirectory);
}

async function verifyStartup(executable: string, env: NodeJS.ProcessEnv): Promise<number> {
  const marker = startupProbeMarker(root, process.pid);
  mkdirSync(dirname(marker), { recursive: true });
  rmSync(marker, { force: true });
  const child = spawn(executable, [], {
    cwd: root,
    env: { ...env, [STARTUP_PROBE_VARIABLE]: marker },
    stdio: "inherit",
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

async function main(args: string[]): Promise<number> {
  const [requestedMode, ...rest] = args;
  const configured = configureBuildMode(requestedMode, root, process.env);
  const mode = configured.mode;
  const env = withDesktopIsolation(requestedMode, configured.env);
  const platform = platforms[process.platform];
  if (!platform) throw new Error(`Unsupported desktop host: ${process.platform}`);
  const desktop = `axlauncher_platform_${platform}`;
  const profile = mode === "build" || rest.includes("--release") ? "release" : "dev";
  const buildPlan = requestedMode === undefined
    ? undefined
    : desktopBuildPlan(requestedMode, platform, rest);
  if (buildPlan !== undefined) {
    const executable = await cargoArtifact(
      buildPlan.args,
      DESKTOP_BINARY,
      (message) => message.executable,
      env,
    );
    if (buildPlan.behavior === "interactive") return exec(executable, [], env);
    if (buildPlan.behavior === "verify") return verifyStartup(executable, env);
    return 0;
  }
  const commands: Record<string, string[]> = {
    dev: ["run", "--locked", "-p", desktop],
    lint: ["clippy", "--locked", "-p", desktop, "--all-targets", "--", "-D", "warnings"],
    test: ["test", "--locked", "-p", desktop],
  };
  if (!mode || !(mode in commands || mode === "exec" || mode === "smoke")) {
    throw new Error(
      "Usage: node scripts/desktop.ts <build|build:test|build:verify|build:release|dev|dev:verify|lint|test|smoke|exec command ...>",
    );
  }
  if (mode === "exec") {
    const [command, ...parameters] = rest;
    if (!command) throw new Error("Provide the command to run for the desktop");
    return exec(command, parameters, env);
  }
  if (mode === "smoke") {
    let seedMap: string | undefined;
    const executable = await cargoArtifact(
      [
        "build", "--locked", "--profile", profile, "-p", desktop, "--bin", "axlauncher",
        "--features", "logging-smoke",
      ],
      "axlauncher",
      ({ executable }) => executable,
      env,
      (message) => {
        seedMap ??= message.env?.find(([key]) => key === "AXLAUNCHER_SEED_MAP_IMAGE")?.[1];
      },
    );
    if (!seedMap) throw new Error("Cargo did not report the embedded seed map image");
    return runEmbeddedSmoke(executable, { ...env, AXLAUNCHER_SMOKE_SEED_MAP: seedMap }, rest);
  }
  const command = commands[mode];
  if (!command) throw new Error(`Unknown desktop command: ${mode}`);
  return exec("cargo", [...command, ...rest], env);
}

if (import.meta.main) {
  main(process.argv.slice(NODE_ARGUMENT_OFFSET)).then((result) => {
    process.exitCode = result;
  }).catch((error: unknown) => {
    console.error(error);
    process.exitCode = 1;
  });
}

// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

import { execFileSync } from "node:child_process";
import { appendFileSync, readFileSync } from "node:fs";
import { setTimeout } from "node:timers/promises";

interface Run {
  readonly id: number;
  readonly run_attempt: number;
  readonly path: string;
  readonly event: string;
  readonly head_sha: string;
}

interface Step {
  readonly name: string;
  readonly number: number;
  readonly conclusion: string | null;
  readonly started_at?: string | null;
  readonly completed_at?: string | null;
}

interface Job {
  readonly id: number;
  readonly name: string;
  readonly steps?: readonly Step[];
}

interface Check {
  readonly name: string;
  readonly head_sha: string;
  readonly details_url: string;
  readonly external_id: string;
  readonly status: "completed";
  readonly conclusion: "success" | "failure" | "cancelled" | "timed_out";
  readonly output: { readonly title: string; readonly summary: string };
}

const SHA = /^[a-f0-9]{40}$/u;
const WRITE_INTERVAL_MS = 1000;
const REQUEST_TIMEOUT_MS = 30000;
// Never allow a PR to choose arbitrary check names or impersonate a required job.
const sources = new Map([
  [".github/workflows/ci.yml", "CI"],
  [".github/workflows/pr-standard.yml", "PR standard"],
  [".github/workflows/pr-impact-publish.yml", "PR impact"],
  [".github/workflows/coverage.yml", "Coverage"],
  [".github/workflows/canary.yml", "Canary"],
  [".github/workflows/release.yml", "Release"],
]);

const commitLabels = new Map([
  ["Check pull request commits", "DCO sign-off"],
  ["Check pushed commits", "DCO sign-off"],
  ["Check pull request co-authors", "Commit trailer identities"],
  ["Check pushed co-authors", "Commit trailer identities"],
  ["Check pull request commit subjects", "Commit subjects"],
  ["Check pushed commit subjects", "Commit subjects"],
]);

const desktop = [
  "Lint the Rust workspace",
  "Run desktop workspace tests",
  "Exercise offscreen rendering on Mesa Vulkan",
  "Run opt-in developer tools tests",
  "Exercise embedded worker libraries",
];
const newest = ["Build", "Exercise worker dispatch", "Archive the portable tree", "Upload the portable tree"];
const legacy = ["Build", "Check the ELF gate", "Upload the binary"];

const tasks = new Map<string, readonly string[]>([
  ["CI / Commit policy", [...commitLabels.keys()]],
  ["CI / Repository checks / Guardrails and hooks", [
    "Check spelling", "Check REUSE compliance", "Check script language", "Type-check scripts",
    "Check parameter registry", "Check lifecycle registry", "Check instrumentation of changed code",
    "Check log redaction", "Check development standard", "Check launcher versions", "Lint scripts",
    "Test scripts", "Check quality ratchets", "Validate hook configuration", "Run file and formatting checks",
    "Lint TOML",
  ]],
  ["CI / Repository checks / Rust dependency policy", ["Check unused dependencies", "Check dependency policy"]],
  ["CI / Nix newest / Newest binary", newest],
  ["CI / Nix legacy / Legacy binary", legacy],
  ["PR standard / Pull request standard", ["Check pull request body", "Check dependency change notes"]],
  ["PR impact / Analyze impact", [
    "Materialize the pull request as source data", "Build the code graph",
    "Analyze the pull request", "Upload the impact report",
  ]],
  ["PR impact / Publish impact artifact", ["Download this workflow's impact report", "Publish impact artifact"]],
  ["Coverage / coverage", [
    "Collect workspace library test coverage", "Export the expected sources and lines from the same profiles",
    "Report coverage and check enabled floors",
  ]],
  ["Release / Publish", ["Download the packages", "Checksum the packages", "Create the release"]],
]);

for (const os of ["ubuntu-24.04", "windows-2025", "macos-15"]) {
  tasks.set(`CI / Desktop Rust (${os})`, desktop);
}
for (const source of ["Canary", "Release"]) {
  tasks.set(`${source} / Windows x86_64 / Portable package`, [
    "Build the launcher", "Package the portable launcher", "Upload portable archive",
  ]);
  for (const arch of ["x86_64", "aarch64"]) {
    const linux = `${source} / Linux ${arch}`;
    tasks.set(`${linux} / newest / Newest binary`, ["Publish the newest crate dependencies", ...newest, "Publish the newest binary"]);
    tasks.set(`${linux} / legacy / Legacy binary`, ["Publish the legacy crate dependencies", ...legacy, "Publish the legacy binary"]);
    tasks.set(`${linux} / Packages`, ["Build the deb", "Build the rpm", "Build the AppImage", "Check the packages", "Upload the packages"]);
  }
}

function positive(value: number): boolean {
  return Number.isSafeInteger(value) && value > 0;
}

function target(run: Run, job: Job): { group: string; head: string } | undefined {
  const source = sources.get(run.path);
  if (!source) return undefined;
  if (source === "PR impact") {
    // Only this trusted workflow runs against main on behalf of a different SHA.
    if (run.event !== "workflow_run") return undefined;
    const match = /(?:^| \/ )(Analyze impact|Publish impact artifact) @ ([a-f0-9]{40})$/u.exec(job.name);
    const [, label, head] = match ?? [];
    return label && head ? { group: `${source} / ${label}`, head } : undefined;
  }
  return { group: `${source} / ${job.name}`, head: run.head_sha };
}

export function taskChecks(repository: string, run: Run, jobs: readonly Job[]): Check[] {
  if (!positive(run.id) || !positive(run.run_attempt) || !SHA.test(run.head_sha)) throw new Error("Invalid workflow run");
  const checks = new Map<string, Check>();
  for (const job of jobs) {
    const destination = target(run, job);
    if (!destination || !positive(job.id)) continue;
    const { group, head } = destination;
    const allowed = tasks.get(group);
    if (!allowed) continue;
    for (const step of job.steps ?? []) {
      const result = step.conclusion;
      if (!allowed.includes(step.name) || !positive(step.number)) continue;
      // The non-applicable push/PR variant and platform-specific steps are skipped.
      if (result !== "success" && result !== "failure" && result !== "cancelled" && result !== "timed_out") continue;
      const label = commitLabels.get(step.name) ?? step.name;
      const name = `Task / ${group} / ${label}`;
      const url = `https://github.com/${repository}/actions/runs/${String(run.id)}/job/${String(job.id)}#step:${String(step.number)}:1`;
      const timing = step.started_at && step.completed_at ? `\n\n${step.started_at} → ${step.completed_at}` : "";
      checks.set(`${head}:${name}`, {
        name, head_sha: head, status: "completed", conclusion: result,
        external_id: `task:${String(run.id)}:${String(run.run_attempt)}:${String(job.id)}:${String(step.number)}`,
        details_url: url,
        output: { title: `${label} · ${result}`, summary: `**${group}**\n\n[${step.name} — open step log](${url})${timing}` },
      });
    }
  }
  return [...checks.values()];
}

function pages<T>(path: string): T[] {
  const response = execFileSync("gh", ["api", path, "--paginate", "--slurp"], {
    encoding: "utf8", timeout: REQUEST_TIMEOUT_MS,
  });
  return JSON.parse(response) as T[];
}

async function publish(): Promise<void> {
  const { GITHUB_EVENT_PATH, GITHUB_REPOSITORY, GITHUB_STEP_SUMMARY } = process.env;
  if (!GITHUB_EVENT_PATH || !GITHUB_REPOSITORY || !GITHUB_STEP_SUMMARY) throw new Error("Missing publisher context");
  const { workflow_run: run } = JSON.parse(readFileSync(GITHUB_EVENT_PATH, "utf8")) as { workflow_run: Run };
  if (!sources.has(run.path) || !positive(run.id) || !positive(run.run_attempt)) throw new Error("Unexpected workflow");
  const repo = `repos/${GITHUB_REPOSITORY}`;
  const path = `${repo}/actions/runs/${String(run.id)}/attempts/${String(run.run_attempt)}/jobs?per_page=100`;
  const jobs = pages<{ jobs: Job[] }>(path).flatMap((page) => page.jobs);
  const checks = taskChecks(GITHUB_REPOSITORY, run, jobs);
  const existing = new Set<string>();
  for (const head of new Set(checks.map((check) => check.head_sha))) {
    const results = pages<{ check_runs: { external_id: string | null }[] }>(`${repo}/commits/${head}/check-runs?filter=all&per_page=100`);
    for (const check of results.flatMap((page) => page.check_runs)) {
      if (check.external_id) existing.add(check.external_id);
    }
  }
  let created = 0;
  for (const check of checks) {
    if (existing.has(check.external_id)) continue;
    if (created > 0) await setTimeout(WRITE_INTERVAL_MS);
    execFileSync("gh", ["api", `${repo}/check-runs`, "--method", "POST", "--input", "-", "--silent"], {
      input: JSON.stringify(check), timeout: REQUEST_TIMEOUT_MS,
    });
    created++;
  }
  appendFileSync(GITHUB_STEP_SUMMARY, `## Task checks\n\n${String(created)} published · ${String(checks.length - created)} already reported\n`);
}

if (import.meta.main) await publish();

<!-- SPDX-FileCopyrightText: 2026-2027 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->

# Contributing

This desktop Minecraft launcher uses Rust and [GPUI Kit](https://gpui-kit.com).
pnpm and Turbo orchestrate development tasks. Read [AGENTS.md](AGENTS.md)
before editing for code ownership and verification.

## Requirements

| Tool | Version | Notes |
|---|---|---|
| Rust | 1.100.0 | pinned by `rust-toolchain.toml`; `rustup` installs it automatically |
| Node | >= 26.0.0 | runs pnpm, Turbo, and the TypeScript scripts |
| pnpm | 12.18.0 | pinned by `packageManager` in `package.json` |
| Tombi | locked in `package.json` | installed by `pnpm install`; CI and local checks use the same version |
| nix | flakes enabled | optional; builds the artifact CI publishes for Linux |

| Platform | Build requirements | Desktop binary |
|---|---|---|
| Windows | MSVC toolchain for Win32, DirectWrite, and DirectX | `axlauncher.exe` |
| Linux | Fontconfig, FreeType, X11 and Wayland headers, Vulkan, D-Bus, and pkg-config. See the [CI setup](.github/actions/setup-desktop-rust/action.yml) for the Ubuntu package list. The flake declares the same set for `nix develop`. | ELF `axlauncher` |
| macOS | Xcode Command Line Tools for Metal. See the [packaging guide](packaging/macos/README.md) for the app bundle, signing, and notarisation. | Mach-O `axlauncher` |

Install the Cargo extensions used by the checks once:

```bash
cargo install cargo-nextest cargo-shear cargo-deny --locked
# typos is available from most package managers; tombi is installed by pnpm
```

## First build

From the repository root, install the script dependencies, then build and run
the launcher for your host platform:

```bash
git submodule update --init vendor/cubiomes
pnpm install --frozen-lockfile
pnpm build
pnpm dev
```

The seed map builds the pinned [Axolotl-Launcher/cubiomes](https://github.com/Axolotl-Launcher/cubiomes)
fork of [xpple/cubiomes](https://github.com/xpple/cubiomes). In an existing
checkout, run `git submodule sync -- vendor/cubiomes` before updating the
submodule. See [seed map resources](backend/owners/lab/seed_map/README.md)
for the preview data and engine update procedure. Windows builds require a
matching MinGW GCC on PATH or `AXOLOTL_CUBIOMES_CC` pointing to the compiler.

`pnpm build` runs [`scripts/desktop.ts`](scripts/desktop.ts) to build the
current OS's release launcher and start it against the isolated `target/build-data`
root unless the shell already exports `AXLAUNCHER_DATA_DIR`; closing the window
returns its exit code. `pnpm build:test` builds the same release launcher and
starts it without a data-root override, so the installed user roots apply.
`pnpm build:verify` and `pnpm dev:verify` build with the `startup-probe` feature
and verify without a terminal that the main window opens and the launcher exits
cleanly; they use `target/build-data` and `target/dev-data` respectively and build
into `target/verify` so they never replace the `target/release` launcher or
invalidate its build. `pnpm dev` uses [`scripts/turbo.ts`](scripts/turbo.ts) to
select the current OS's platform shell and points `AXLAUNCHER_DATA_DIR` at the
ignored `target/dev-data` root unless the shell already exports it;
`pnpm dev:test` runs the same shell without assigning `AXLAUNCHER_DATA_DIR`, so the
machine's installed roots apply when the shell leaves it unset. `pnpm debug`
forwards `--features dev-tools` to the development shell through Turbo. To start
a specific development shell on its matching OS, use a command such as
`pnpm dev:windows`. The three platform packages expose Turbo `build`, `dev` and
`dev:verify` tasks; their Turbo `build` task runs the build-only release packaging
mode. Cargo owns the Rust package dependencies, including the frontend, backend,
workers, and tools.

Use `pnpm build:release` to match the [Windows release workflow](.github/workflows/windows-release.yml).
It enables fat LTO and one codegen unit for the release build, which takes
longer than `pnpm build`, and only builds the launcher without starting it. Both
commands write to `target/release`. The workflow packages the portable ZIP in a
separate step. To embed a [CurseForge API key](#curseforge-catalog-and-modpack-imports),
configure `.env.prod` before building.

Direct Cargo invocations such as `cargo check --workspace --locked` build
the Seed Map worker and link the account library directly. The standalone
converter needs no worker image.
The Debug page and its diagnostic commands are not included by default. Use
`pnpm debug` to opt in on your platform. Downloads and Instance Content are
available in either build.
The workspace enables incremental Cargo builds in
[`.cargo/config.toml`](.cargo/config.toml).

Installed mode stores configuration in `%LOCALAPPDATA%\AXLauncher\settings`,
the default workspace in `%LOCALAPPDATA%\AXLauncher\.axolotl`, and rebuildable
files in the platform cache. On Windows, cache files use
`%LOCALAPPDATA%\AXLauncher\cache`. A real `.axolotl` directory beside the
executable selects Portable mode. Its configuration and workspace share that
directory while rebuildable files stay in the machine cache. Set
`AXLAUNCHER_DATA_DIR` for an isolated development root that contains configuration,
instances, cache and scratch; `pnpm dev`, `pnpm debug` and `pnpm dev:verify` set it to
`target/dev-data`, `pnpm build` and `pnpm build:verify` set it to `target/build-data`,
and `pnpm dev:test`, `pnpm build:test` and `pnpm build:release` never assign it;
`--no-isolated-data` on `pnpm dev:verify` also leaves it unset. The
[filesystem path policy](.agents/docs/filesystem-paths.md) documents directory
selection and session overrides.

### Nix

On Linux the flake builds the published artifact from a pinned toolchain.
`flake.nix` and `flake.lock` stay at the root; the derivations live in `nix/`,
and `nix/hash.nix` holds fixed-output hashes (empty until a fetch needs one).

```bash
nix develop                    # rust 1.100.0, node, and the native libraries
nix build .#axlauncher         # bin/axlauncher plus the desktop entry
nix run                        # build and launch
nix build .#axlauncher-legacy  # ELF for traditional distributions, see packaging/linux
```

Both binaries live under `__axlbin`: `newest` links against nixpkgs' glibc and
backs `packages.axlauncher` and the AppImage, while `legacy` links against glibc
2.35 and replaces the store interpreter and rpath for native packages. The
`legacy-elf` check fails when that ELF references the store or needs glibc newer
than 2.35 (Ubuntu 22.04). Both run for `x86_64-linux` and `aarch64-linux`; each
architecture builds and packages on a runner of its own, because the legacy
binary is linked by that architecture's 22.11 toolchain.

`newest` is a release artifact and goes to the release cache; `legacy` is a
packaging input and goes to the build cache only. The wrapper is not cached: it
is a symlink plus two files, cheaper to build locally than to download.
`packages.axlauncher-portable` bundles `newest` with the loader, the libraries it
links and the keymap data. It is the AppImage payload and stays inside the build:
a release publishes the image, not the tree.

Build products go to a second cache, `axlmc-cache`, because a cache evicts its
oldest entries once it exceeds its quota, and a burst of CI output would push a
release out. It holds two dependency stages, `axlauncher-newest-deps` and
`axlauncher-legacy-deps`: the two binaries share no compiler output, so each
compiles its dependencies once per lockfile and only rebuilds the workspace
afterwards. A user who trusts flake configuration gets the substituters from
`flake.nix`; otherwise pass the settings explicitly:

```bash
nix run --extra-substituters https://axlmc.cachix.org \
  --extra-trusted-public-keys 'axlmc.cachix.org-1:dmsRJqFQqLMfvRveerHV3DxDCW1wq1N+TX1+dryYWZU='
```

The workflows split by role: [`nix-cache.yml`](.github/workflows/nix-cache.yml)
builds one binary and owns every cache token, [`linux-release.yml`](.github/workflows/linux-release.yml)
calls it for both binaries, [`release.yml`](.github/workflows/release.yml) creates
the GitHub release, and [`canary.yml`](.github/workflows/canary.yml) builds both
binaries from `main` daily to keep both dependency stages warm. CI
calls `nix-cache` without secrets, so it builds and never publishes.

The canary keeps the build cache warm for the next release.

The nix build repeats the Cargo invocations that
[`scripts/desktop.ts`](scripts/desktop.ts) performs; changing the embedded worker
libraries means changing both, and [the Linux packaging
notes](packaging/linux/README.md) record why.

### Cargo registry mirrors

If your network blocks direct access to crates.io, configure a mirror in your
user-level `~/.cargo/config.toml` or specify it for a single build:

```bash
cargo build --locked --config 'source.crates-io.replace-with="mirror"' \
                     --config 'source.mirror.registry="sparse+<mirror-url>/index/"'
```

Keep the committed `Cargo.lock` and leave local mirror settings out of the
repository.

### Launcher download mirrors

The desktop launcher has built-in endpoints for BMCLAPI, Minecraft Mirror
(MCIM), Aliyun Maven, and Fallen-Proxy.

In the download source settings, **Automatic** uses upstream for
installation data without an independent digest. **Trust built-in mirror**
also permits those inputs from the mirror for that category.
MCIM still follows the upstream source. Fallen-Proxy has a separate opt-in.
A new mirror or CDN needs maintainer approval before it ships: an HTTPS origin,
a documented download path, and trusted SHA-1 or SHA-512 digests for the files
it serves. Mirror preference changes ranking only; verification, redirect
checks and quotas stay the same. Record the decision in the pull request that
adds the endpoint.

### CurseForge catalog and modpack imports

#### Build-time default

To embed a key, copy [`.env.example`](.env.example) to `.env.prod` in the
repository root and set `CURSEFORGE_API_KEY` there. Run `pnpm build` or
`pnpm build:release` again after changing or removing the key. Both commands
and the platform packages' `build` tasks use the same desktop script.
A nonblank `CURSEFORGE_API_KEY` in the build environment takes precedence.
The script reads only this variable from `.env.prod` and reports the source
without printing the value. If neither source supplies a key, the build
continues without one.

Anyone with the binary can extract the embedded key. Use a key intended for
distribution. Keep `.env.prod` out of version control and keep build artifacts
containing the key out of shared caches. In CI, supply the
`CURSEFORGE_API_KEY` secret only to the release compilation step.
Direct Cargo commands do not load `.env.prod`. The default pure Nix build
does not import the local file or the build environment.

#### Runtime overrides

Copy `.env.example` to `.env` in the launcher's working directory (the
workspace root for `pnpm dev`) or set `CURSEFORGE_API_KEY` in the launcher's
process environment. The desktop build script ignores these runtime files,
and the launcher does not read `.env.prod` at runtime. Restart the launcher
after changing a runtime setting. The first nonblank value wins, in this order:

1. The process environment.
2. `.env.development.local` (debug builds) or `.env.production.local` (release builds).
3. `.env.local`.
4. `.env.development` (debug builds) or `.env.production` (release builds).
5. `.env`.
6. The build-time default, if the release was built with `CURSEFORGE_API_KEY`.

Values in files are literal, including `$`; use quotes for values containing
`#`. A malformed nonblank override disables CurseForge rather than silently
using a different key. The old runtime setting `AXLAUNCHER_CURSEFORGE_API_KEY`
has been removed. Use `CURSEFORGE_API_KEY` instead. Builds without a key can
still use other providers and import CurseForge packs with only bundled files.

The launcher's own subprocess commands strip this variable, including game and
installer JVMs. Prefer `.env.local` to keep the key out of the process
environment altogether.

#### Modpack imports

The import waits for any files that need manual downloading. Use **Choose
file…** for those entries, then **Continue installation**. The same session
keeps its resolved file versions and the downloads already verified.

CurseForge data packs without a world target stay in the instance's
`datapacks/` folder. In vanilla Minecraft, add them through the new world's
Data Packs screen or copy them into `saves/<world>/datapacks/` for an existing
world. Files already bundled inside a world's directory keep that location.
[CurseForge data pack guide](https://support.curseforge.com/support/solutions/articles/9000267956)

### MultiMC exports with custom components

Use the standalone converter for a MultiMC export that includes an enabled
custom patch, a local library, a replacement client JAR, or JAR mods.

```sh
cargo run --locked -p axlauncher_mmc_convert -- path/to/export.zip path/to/AXLauncher
```

The second argument is the Axolotl-2.0 data directory shown in the desktop app.
The converter prepares the stock game and loader, applies supported patches
in component order, and publishes an instance under `profiles/`. Reopen the
launcher or reload its instance list to see it. The converted profile keeps
its private runtime under `.axl-runtime`.

Supported custom patch fields include the main class, flat game arguments,
a single Java major, dependency constraints, bundled Java libraries, a
bundled `mainJar`, and bundled ZIP or JAR entries in `jarMods`. A patch that
replaces a stock component or library, uses custom native libraries or
tweakers, or refers to an external artifact requires additional translation.

## Workspace layout

| Path | Responsibility |
|---|---|
| `backend/contracts` | Shared domain values and launcher, network, and download provider contracts |
| `backend/core` | Typed desktop facades, command coordination, and the Host bootstrap port |
| `backend/event` | In-process event envelopes and dispatch primitives |
| `backend/owners` | Crates that own installation, launch, persistence, networking, and other launcher resources |
| `backend/workers` | Seed Map worker host and native bridge |
| `frontend/ui` | Palette, theme installation, and the GPUI Kit components used by the launcher |
| `frontend/content-render` | Native Markdown and HTML rendering |
| `frontend/app` | Application state, layouts, windows, and provider selection |
| `shared/scheduler*` | Frontend-facing scheduling and the backend command pipeline |
| `shared/i18n`, `shared/attributes` | Embedded translation catalogs; `#[compat]` proc-macro markers |
| `frontend/lab`, `frontend/render` | Lab tool views; shared GPU device and offscreen targets |
| `host/{linux,macos,windows}`, `host/entry` | Thin executable entry points and shared process bootstrap |
| `tools/mmc-convert` | Standalone MultiMC export converter |
| `tests` | Repository policy and cross-crate contract tests |

New crates keep the existing depth and naming: owner crates live under
`backend/owners/<domain>/<name>`, contracts under `backend/contracts`, shared
libraries under `shared/<name>`, frontends under `frontend/<name>` and platform
shells under `host/<name>`. A new member inherits `version`, `edition`,
`rust-version`, `repository` and `license` from the workspace, uses
`[lints] workspace = true`, is added to the root `Cargo.toml` members and gets a
row in the [crate inventory](.agents/docs/crates.md).
Core callers use SPI ports such as `Network`, `Storage`, and `Launcher`.
The resource owners implement those ports and Core wires the providers.
Asynchronous ports use return-position `impl Trait` to avoid boxing
every call. The [SPI contract tests](tests/tests/spi_contract.rs) exercise
callers with interchangeable providers. See the
[crate ownership guide](.agents/docs/crates.md) for the full crate inventory,
permitted dependencies, and shared helpers.

## Before opening a pull request

Run `pnpm check`. It is the single list of local checks, and the
[repository checks](.github/workflows/repo-check.yml) run the same scripts. It
covers:

- lint and tests: `pnpm lint` runs Clippy on the workspace through
  `scripts/desktop.ts`, and `pnpm test` runs Nextest (`pnpm nextest`);
- dependency policy: `pnpm shear` and `pnpm deny`;
- formatting: `pnpm fmt:check` runs `cargo fmt --all --check` and
  `tombi format --check`, and `pnpm toml:check` runs `tombi lint`;
- spelling and licence headers: `pnpm spell` and `pnpm reuse`;
- scripts: `pnpm tsc`, `pnpm nojs`, `pnpm version:check`, `pnpm submodules:check`,
  `pnpm file-length`, `pnpm eslint`, and `pnpm test:scripts`;
- hooks and the ratchet: `prek run --all-files` and `pnpm ratchet:check`.

`pnpm architecture` is separate and is not part of `pnpm check`; run it when
the change touches Rust module structure. CI first classifies the changed
paths with the trusted classifier from the base revision, falling back to
every area when that revision has no classifier or git cannot diff it:
documentation and script-only pull requests skip the Rust, Verus, Nix and
architecture jobs, except documents embedded by Rust tests and the runner
scripts that those jobs invoke, and draft pull requests skip those heavy jobs
as well. Clippy and Nextest run on Ubuntu and Windows for a Rust change, while
macOS also runs on `main`, manual dispatch and shared Rust or macOS host and
build-input changes; Windows-only or Linux-only host changes and
documentation or script-only changes skip it. Clippy, developer-tools tests and
the embedded smoke run on Linux; the other operating systems run the workspace
tests. The
[architecture check](.github/workflows/ci.yml) runs on Ubuntu for Rust changes.
The [`CI result` job](.github/workflows/ci.yml) reports every stage, accepting
a skipped result only when the changed-path gate expected that stage to be
skipped. It tolerates one failed or cancelled required Desktop Rust OS once
the other required platforms pass: the job succeeds with a warning and marks
Desktop Rust neutral in its summary, while every other required check stays
strict. The standalone
[`Actionlint` workflow](.github/workflows/actionlint.yml) runs
automatically when workflow or action files change. To use larger runners
without changing the workflow, set the repository variables
`CI_LINUX_RUNNER`, `CI_WINDOWS_RUNNER` and `CI_MACOS_RUNNER` to their runner
labels; unset variables keep the default hosted labels.

### Quality ratchet

Leave `tests/ci-ratchet.toml` unchanged for ordinary improvements. CI measures
the PR base and GitHub's proposed merge with the same counters. Each metric
must meet both the base measurement and the declared limit. After a merge,
the next PR inherits the gain automatically. A push to `main` compares with
the pre-push commit.

Run `pnpm ratchet:check` to compare tracked working files with `HEAD`. Stage
new files first. To compare two commits, pass their full Git IDs with
`pnpm ratchet:check --base="$BASE_SHA" --candidate="$MERGE_SHA"`.

On an open PR targeting `main`, a collaborator with write access can post one
of these commands as the entire text of a new conversation comment.

| Command | Result |
| --- | --- |
| `/ratchet check` | Preview the merged metrics in a reply. Works for forks and leaves branches untouched. |
| `/ratchet` | Merge `main` into the same-repository PR branch if needed, resolve a generated baseline conflict using the `main` copy, then commit any recalculated limits separately and push to the PR branch. |

The [workflow](.github/workflows/ratchet.yml) runs the default branch scripts
against Git objects. Other conflicts, manual policy changes, regressions or
moved revisions stop the update. Resolve other conflicts first and retry on
the current PR. Only the write job needs the `ratchet` environment restricted
to `main` and its `RATCHET_APP_PRIVATE_KEY` for `axl-bot`.

For a deliberate local refresh, inspect `pnpm ratchet:update --dry-run`,
then run `pnpm ratchet:update` and commit the baseline separately.
The bot never uses `--allow-debt`.

### Rust line coverage

The [coverage workflow](.github/workflows/coverage.yml) runs weekly on Sunday
at 03:00 UTC and on manual dispatch. To reproduce it on Linux after the first
build setup, run:

```bash
rustup component add llvm-tools-preview
cargo install --locked cargo-llvm-cov --version 0.9.4
export NEXTEST_PROFILE=ci CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
node scripts/desktop.ts exec cargo llvm-cov nextest --locked --workspace --lib --no-tests=fail --lcov --output-path target/coverage.info
node scripts/desktop.ts exec cargo llvm-cov report --locked --lcov --skip-functions --output-path target/coverage.info.expected
pnpm ratchet:check --lcov=target/coverage.info
```

Use both files from the same checkout and test run. `cargo llvm-cov report`
reads the coverage profiles again and exports a compact line inventory without
rerunning tests. When investigating a subset, pass the same `-p` package
filters to both commands. Keep both files together in the coverage artifact. For
`--lcov=FILE`, the checker requires `FILE.expected`. Generate it directly
from the profiles. Copying or filtering `FILE` would also copy any omissions.

The checker compares tracked source records, line numbers, hit status and
the `LF` and `LH` totals before applying any floors. A missing file fails
even when its crate still has other records. For line-only records, the
totals must equal the distinct `DA` line and hit counts. When `FNF` reports
functions, LLVM's per-function accounting can differ from physical line
counts in either direction. In that case both exports must agree on the
function count, the totals and every line's hit status. The percentages
always use distinct `DA` lines. The comparison can
detect damage to one export. It cannot detect files missing from the
underlying test build or from both exports.

The job summary shows whole percentages rounded down. Overall coverage
counts each reported executable line in tracked Rust sources once, including
crates without their own floor. Mirrored tests and the i18n test file are
excluded. Each named crate counts only its own `src/` tree. A line hit in
any record counts as covered. Missing crate data fails the report.

Until a full run is reviewed, keep `coverage_measured = false`. To enable
floors, set the reviewed whole percentages and `coverage_measured = true`
together in `tests/ci-ratchet.toml`. A supplied report then fails below any
floor. A normal check without LCOV leaves coverage unmeasured. Neither
command rewrites the coverage floors.

## Architecture check

[deslop-please](https://github.com/deterministic-machines/deslop-please) enforces
the "deep modules, narrow interfaces" rule from *A Philosophy of Software
Design*. Install `rust-analyzer` with `rustup component add rust-analyzer`. The
architecture script applies the repository's field-leak and directory-width
patches to the pinned `deslop-please` 0.1.4 source, then builds it with
`cargo install --locked`. CI and `pnpm architecture` use the same script and patch.

The CI gate covers the Linux host target with default features. The local check
uses the current Cargo target and default features. Run it on Linux to reproduce
the CI scope. On Windows, the script runs a cached copy of `rust-analyzer.exe`
with an 8 MiB main-thread stack reserve so SCIP indexing does not overflow the
default 1 MiB stack; the installed toolchain is left untouched.

```bash
pnpm architecture             # Check against the baseline
node scripts/architecture.ts  # Show every finding, including existing debt
```

`.deslop-please.allow` records the findings that existed when the check was
introduced. For field leaks it records the field and the modules that access
it. A finding outside the baseline fails CI, including a new module accessing
an already listed field. Fix the cause and remove any resolved entries or
module names from the baseline.

The tool checks for module cycles, tangles, field leaks, shallow modules,
directories with too many Rust files or subdirectories, and long Rust files.
A regular named Rust module file and its same-stem child directory count as
one immediate directory entry. Both are still scanned individually.

## Dependency policy

[`deny.toml`](deny.toml) defines the Rust dependency policy:

- **Licences**: permissive licences plus MPL-2.0 and GPL-3.0-only (this
  workspace's own licence). Adding a copyleft dependency outside the allowlist
  requires an explicit decision.
- **Sources**: crates.io only. Git dependencies require an `allow-git` entry.
- **Advisories**: a yanked crate fails the build.
- Duplicate versions warn; they do not block.

`pnpm` applies a 2-day `minimumReleaseAge`, so a package published in the last
two days will not install. If `pnpm install` refuses a version, wait or choose a
version older than the cutoff. Dependabot covers Cargo, npm, and GitHub Actions.
Pin GitHub Actions to full commit SHAs.

Dependabot groups carry only minor and patch updates; major updates open
separate pull requests. Its configured cooldown must stay at least as long as
pnpm's `minimumReleaseAge`. The PR metadata checks accept Dependabot's generated
update report as the body for `dependabot[bot]` PRs, while the reviewing
maintainer evaluates the linked release notes and records the conclusion in the
review. Human-authored dependency PRs still require the `## Dependency change`
evaluation section.

### Adding a Rust dependency

- Check the "Deliberately absent" list at the end of `[workspace.dependencies]`
  in the root `Cargo.toml` before choosing a crate.
- Confirm the licence is on the `deny.toml` allowlist and the crate comes from
  crates.io. A copyleft licence outside the allowlist needs a maintainer
  decision.
- Declare the version once in `[workspace.dependencies]` and inherit it with
  `{ workspace = true }` in the member that uses it. `cargo shear` fails on a
  declared dependency that nothing uses.
- Run `cargo deny check` and `cargo shear`.

### GPUI Kit upgrades

The workspace uses `gpui-kit 1.2.0`, with official GPUI `0.3.0` as its pinned
runtime (`gpui-kit`'s `gpui-pre` Cargo feature is only a compatibility name
that selects that official runtime). The same release family provides
`gpui-base 1.2.0` for component behaviour, `gpui-component 1.2.0` for styled
components, and `gpui-kit-assets 1.2.0` for Lucide icons. Upgrade GPUI Kit with
its pinned official GPUI version so the components remain compatible.
`frontend/ui` owns the direct `gpui-kit` dependency. Other crates use the
`axlauncher_ui` re-exports; only test builds enable the official `gpui`
`test-support` feature directly. Update the GPUI Kit skill links in
`.agents/skills/README.md`, `.agents/skills/COPYING.md`, `.agents/docs/skills.md`
and `.agents/docs/zed-rules.md` to the same upstream tag.

## Code rules

Follow the [code and review rules](AGENTS.md#code-and-review). Use types, lints,
or tests to enforce constraints. Keep functions small and single-purpose, use
early returns and meaningful names, and comment only what the code cannot say.
Every crate inherits workspace lints with `[lints] workspace = true`. Keep the
Rust pin in `rust-toolchain.toml`, `rust-version` in `Cargo.toml`, and `msrv`
in `clippy.toml` in sync when updating Rust.

## Git hooks

[prek](https://github.com/j178/prek) manages fast local hooks; the configuration
is `prek.toml`.

```bash
prek install          # once per clone
prek run --all-files  # pre-commit checks, every file
prek run --stage pre-push
```

| Stage | Runs |
|---|---|
| `commit-msg` | Conventional Commit subject, DCO sign-off present, message in English, `Co-authored-by` is human-only |
| `pre-commit` | whitespace and encoding, structured-file parsing, large files, secrets, cargo fmt, tombi format, the 500-line limit |
| `pre-push` | DCO trailers on the commits being pushed |

The hooks deliberately stop at what is cheap to fix while a commit is still
local. Clippy, the tests, cargo deny, cargo shear, typos, REUSE, tsc and ESLint
run in CI; `pnpm check` runs most of the same checks locally on demand. CI's
`Guardrails and hooks` job runs the pre-commit stage over a full checkout, so a file skipped
locally is still checked there.

Install prek from the release installer or with `cargo install prek --locked`.

## Commit conventions

Use an English [Conventional Commit](https://www.conventionalcommits.org/)
subject and create each commit with `git commit -s` to add the Developer
Certificate of Origin (DCO) trailer `Signed-off-by: Name <email>`. Include
`Assisted-by` when an agent contributed to the commit. A merge commit needs the
trailer only when the merge itself introduced content: a routine merge whose
tree matches a fresh automatic merge of its parents is exempt, while a merge
that resolved a conflict, kept one side of it, built a tree of its own or
combined more than two parents certifies that content like an authored commit.

The DCO step in `Commit policy` checks every commit introduced by a pull request
targeting `main` or pushed to `main` that needs a sign-off, meaning authored
commits and merges that carry content of their own. It exempts pull requests
with a GitHub bot as the author or event sender, and pushes with a GitHub bot as
the event sender. Its failure log lists the commits that need a valid sign-off.

`Co-authored-by` is reserved for people. AI agents and AI reviewers belong in
an `Assisted-by: <tool>` trailer; automation accounts such as Dependabot and
Renovate must not be co-authors at all. The independent trailer identity
step checks every commit in the same pull request and `main`
push ranges, including merge commits. It does not inherit the DCO bot
exemptions, so a bot-opened pull request still gets its trailer check.

The identity list is a trimmed static copy of
[whowrote's registry](https://github.com/daniel63194/whowrote/tree/d9fcc50660062ee2d1eb7befc6ea7fe18a88561b/registry)
at commit `d9fcc50660062ee2d1eb7befc6ea7fe18a88561b`, used under the MIT
licence in [`LICENSES/MIT.txt`](LICENSES/MIT.txt). It contains explicit logins,
exact emails and anchored name patterns only; broad aliases and vendor domains
are deliberately absent so people with similar names or addresses still pass.

The `Pull request title` and `Commit policy` jobs validate subjects with
`scripts/check-commit-subject.ts`. A subject is English printable ASCII in
`type(scope): description` form with one of `feat`, `fix`, `docs`, `refactor`,
`perf`, `test`, `build`, `ci`, `chore`, `revert` or `style`, an optional
lowercase scope in parentheses and an optional `!` before `:`, with no trailing
punctuation. Pull request titles and branch commits must not include GitHub's
` (#N)` suffix; main push ranges allow one because squash merges append it.
The range checks validate the stored first line of each non-merge commit. The
local `commit-msg` hook checks the subject before committing and exempts a
merge in progress. `Pull request title` reruns on `edited` without starting
the full CI matrix.

Open the Actions run summary for individual results. The three commit checks
share one checkout. A failed check leaves the other checks running and fails
`Commit policy`. Expand the corresponding step to see the offending commits.
The separate `CI result` summary lists required jobs and reports any tolerated
Desktop Rust failure. At least two of the three desktop platforms must pass.

After CI, PR metadata, PR impact, coverage, Canary or Release completes,
[Task checks](.github/workflows/task-checks.yml) publishes individual results
under `Task /` on the source commit. Open **Details** to jump to the step log.
Rerun the original job to repeat a check. Rerun the publisher to resume an
interrupted publication. Skipped steps remain visible in the run summary.

These checks are advisory. Keep the original jobs as merge gates. Only the
default branch publisher has `checks: write`. It reads GitHub job metadata,
including for fork PRs, and never executes the triggering checkout. Keep
the trusted task names in [the publisher](scripts/publish-task-checks.ts)
in sync when renaming steps or jobs.

When migrating the `main` ruleset, first verify that `Commit policy` reports
on the proposed head. In one ruleset update, replace `Commit subjects`,
`Commit trailer identities` and `DCO sign-off` with `Commit policy`. Keep
`Pull request title` required. Other open PRs need the updated workflow on
their merge ref to report the new check.

Dependabot is configured to use `build(deps):` or `build(deps-dev):` in its
commits and PR titles. Configure Conventional Commit subjects for any new
dependency bot as well.

For a revert, use a PR title such as `revert: Restore the previous behavior`.
If GitHub generates `Revert "..."` for the PR and its commit, change the title
and reword the commit with `git commit --amend -s`. For a local revert of a
single non-merge commit, apply the revert with `git revert --no-commit <sha>`
and commit it with `git commit -s -m "revert: Restore the previous behavior"`.

### Pull request titles and merge methods

The pull request title must be a Conventional Commit subject because GitHub
uses it for a multi-commit squash merge. A single-commit squash uses that
commit's title instead, so pull request ranges check every non-merge commit
subject. The API or merge CLI can override both, so main push ranges check the
committed subject again.

- **Merge commit:** keeps the branch commits and adds a two-parent `Merge pull
  request ...` commit. Subject checks skip merge commits; the DCO check exempts
  routine merges that do not carry content.
- **Squash merge:** creates a one-parent commit titled from the pull request for
  multiple commits or from the commit for one, with ` (#N)` appended. Its body
  embeds the original commit messages, so nested trailers are not the final
  trailer block. Web commit sign-off is required so GitHub adds the final
  `Signed-off-by` trailer that the main DCO check validates.
- **Rebase and merge:** replays each commit subject, author and trailer, so the
  pull request range checks apply. GitHub rebuilds those commits without a
  signature; use a local signed rebase when a verified signature is required.

All three methods remain enabled. Do not squash-merge with a custom title that
lacks the format: it is only caught by the main push check after the merge.

### Updating the trusted commit checkers

The CI jobs run `scripts/check-commit-message.ts` from `CHECKER_BLOB` and
`scripts/check-commit-subject.ts` from `SUBJECT_CHECKER_BLOB`, not from the pull
request checkout. `SUBJECT_CHECKER_BLOB` appears in both `ci.yml` and
`pr-meta.yml`; update both together. Never update a pin in the same pull
request that changes its checker: doing so would execute pull-request-controlled
code. Merge the checker change first, then update the pin from `main` in a
separate trusted commit:

```bash
git switch main
git pull --ff-only
git hash-object scripts/check-commit-message.ts
git hash-object scripts/check-commit-subject.ts
```

Put the hashes in `CHECKER_BLOB` and `SUBJECT_CHECKER_BLOB` and commit the
workflow change. The pinned message checker must support `--co-author-range`;
the pinned subject checker must support `--title`, `--range` and `--main-range`.
An unsupported pin fails its job instead of skipping enforcement.

On your pull request branch, run `git commit --amend -s` if only the latest
commit needs a sign-off. If several commits or an earlier commit need one,
run `git fetch origin main` followed by `git rebase --signoff origin/main`.
For a fork, use the remote that points to this repository in those two
commands. Update the pull request with `git push --force-with-lease`.

## Checking a pull request description

Save the filled [PR template](.github/PULL_REQUEST_TEMPLATE.md) as a local
Markdown file. From the repository root, check the
[development standard](.agents/docs/development-standard.md), the draft and
the dependency notes against the target branch.

```bash
pnpm standard:check
node scripts/check-pr-standard.ts --body-file /tmp/pr.md
node scripts/check-dependency-change.ts --base origin/main --body-file /tmp/pr.md
```

The [PR metadata workflow](.github/workflows/pr-meta.yml) combines the pull
request standard, title and triage signal checks. Its standard job runs trusted
copies of the two PR checkers. When their shared Markdown handling changes,
update `PR_STANDARD_BLOB` and `DEPENDENCY_CHECKER_BLOB` together in a separate
trusted commit after both scripts have reached `main`. Compute each value
with `git hash-object` on the corresponding script from `main`.

## Release notes

The [Release workflow](.github/workflows/release.yml) uses GitHub to select the
merged PRs in the release range. It strips Conventional Commit prefixes from
their titles and omits `ci`, `chore` and `test` entries unless marked breaking
with `!`. PR links, contributor credits and the full changelog link provided
by GitHub are retained. Every pull request ends with the `Release Notes:`
section that [AGENTS.md](AGENTS.md) requires: the heading, a blank line and one
bullet starting with `Added`, `Fixed` or `Improved`, or `- N/A`. The one
exception to `- N/A` is a change to `gpui` itself (including its benchmark and
test harnesses): it always gets a `- [GPUI] Improved ...` bullet, even when
nothing is user-facing, because GPUI is consumed as a library.

## Releases
Versions follow Semantic Versioning as 0.x releases: while the major version is
0, a minor bump may include breaking changes and a patch release fixes
regressions. Release tags are `v<version>` (for example `v0.1.0`), and pushing
one runs the [Release workflow](.github/workflows/release.yml). Keep the version
equal in the root `Cargo.toml` (`[workspace.package]`), `package.json`, the
three `host/*/package.json` manifests and `packaging/macos/Info.plist`.
`pnpm version:check` reads the workspace version from `Cargo.toml` and fails
when any other declaration disagrees.

## Scripts

Scripts are TypeScript, run directly by Node's type stripping — no build step
and no transpiler dependency:

```bash
node scripts/turbo.ts test
pnpm tsc      # type check; also rejects syntax Node cannot strip
pnpm eslint
pnpm nojs     # rejects any tracked .js/.mjs/.cjs/.jsx file
pnpm file-length  # rejects any code file over 500 lines
```

`eslint.config.js` is the one JavaScript file allowed, because ESLint loads its
config before TypeScript tooling exists. It is allowlisted by exact path in
`scripts/check-language.ts`.
A new script follows the same shape as the existing ones: an SPDX header,
explicit types on exported functions, and an entry guard (`if (import.meta.main)`
or an equivalent direct-invocation check) so importing it in a test runs
nothing. Its tests live beside it as `scripts/<name>.test.ts` or under
`tests/scripts/`. `node scripts/desktop.ts exec <command> ...` runs a command
from the repository root; `pnpm lint` and `pnpm nextest` use it so workspace
builds, Clippy and tests start from the same entry point.

`scripts/desktop.ts` changes the environment only for its own build modes:

- `pnpm build` and `pnpm build:verify` point `AXLAUNCHER_DATA_DIR` at
  `target/build-data`; Turbo `dev:verify` points it at `target/dev-data`. A
  non-empty value already exported by the shell wins, and `pnpm build:test`,
  `pnpm build:release`, `pnpm dev:test` and `pnpm dev:verify --no-isolated-data`
  never assign it.
- `pnpm build:verify` and `pnpm dev:verify` pass `--target-dir target/verify`, so
  probe builds stay separate from the `target/release` launcher used by
  `pnpm build` and `pnpm build:release`.
- `pnpm build:release` sets `CARGO_PROFILE_RELEASE_LTO=fat` and
  `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`; `pnpm build`, `pnpm build:test` and
  `pnpm build:verify` leave both unset.
- `pnpm build`, `pnpm build:test`, `pnpm build:verify` and `pnpm build:release`
  read `CURSEFORGE_API_KEY`, preferring the environment variable over `.env.prod`.
  They report only which source supplied the key and never print its value.
- `pnpm build:verify` and `pnpm dev:verify` enable the `startup-probe` feature,
  which starts the main window, writes the marker named by the child's
  `AXLAUNCHER_STARTUP_PROBE` environment variable after `Stage::Ready`, and exits
  through the normal shutdown path. A marker write failure makes the process exit
  unsuccessfully. Other builds omit the probe.
- `pnpm build`, `pnpm build:test`, `pnpm build:verify`, `pnpm build:release`, and
  any other Cargo mode given `--release` use the release profile; `pnpm dev:verify`
  and the remaining Cargo modes use the dev profile.
- `exec` forwards the command and its arguments without injecting anything.

## Code graph

[CodeGraph](https://github.com/colbymchenry/codegraph) indexes the workspace and
answers "where is this used" questions from a symbol and import graph instead of
a file-by-file search. It is optional: a clone without it builds and passes
every check. It is also not a dependency of this project, so upgrading it
changes nothing in `Cargo.lock` or `pnpm-lock.yaml`.

Install it once per machine and build the index from the repository root:

```bash
npm install --global @colbymchenry/codegraph@1.6.4
codegraph telemetry off      # this project sends no usage data
codegraph init               # writes .codegraph/, which git ignores
```

Then wire it into your own agent. Print the entry for yours and merge it into
that agent's config, or run `codegraph install --target=<agent> --location=local`
and restart the agent:

```bash
codegraph install --print-config codex     # or claude, cursor, ...
```

The printed entry launches `codegraph` from `PATH`, so make sure the install
step put it there before starting the agent. Agent configuration stays local:
this repository commits none of it, the same way `.claude/` and `CLAUDE.md` are
ignored.

Useful during a change:

```bash
codegraph status --json                  # index size and parse errors
codegraph explore "where are downloads retried"   # source plus call paths
codegraph affected <changed paths> --json --depth 5 # tests that import a change
codegraph impact <symbol> --json         # what a symbol's change reaches
codegraph cycles --json                  # exits 1 when the project has cycles
```

On WSL, run `CODEGRAPH_DIR=.codegraph-wsl codegraph init` so Windows and WSL
keep separate indexes; SQLite locking across a `/mnt` boundary is unreliable.
Re-run `codegraph index` after upgrading CodeGraph, and `codegraph sync` if a
query looks stale. Do not commit `.codegraph/` or `.codegraph-wsl/`.

The [PR impact](.github/workflows/pr-impact-analysis.yml) signal starts the
[report workflow](.github/workflows/pr-impact-publish.yml) on the default branch
when a ready pull request is opened or becomes ready for review. A push to a
ready pull request skips the expensive re-analysis but invalidates the stale
published artifact, and a draft pull request skips both signals.
The workflow indexes the PR's snapshot with read access and publishes an advisory
impact report as a pull request artifact listing changed code files, affected
tests and touched import cycles. The artifact is associated with the analyzed
commit and never gates a pull request. Its affected-test list is broader than the
tests that must actually run.

## Issues and pull requests

Issue forms (`.github/ISSUE_TEMPLATE/`) ask for the platform, the affected
module and the version. `.github/workflows/triage.yml` turns those answers into
`platform:`, `module:` and `version:` labels; pull requests get `module:` labels
from the paths they touch and `version:` from the target branch's workspace
version. Review state is not labelled; use GitHub's native `review:required`,
`review:approved` and `review:changes_requested` search qualifiers, which
always reflect the current reviews.

The label vocabulary lives in `scripts/sync-labels.ts`. Run it after changing
it:

```bash
gh auth login          # once
node scripts/sync-labels.ts
```

`version:` labels are the exception: the triage scripts create them on demand,
because a report can name a version that has no release yet.

Every dropdown option must have an entry in `scripts/issue-labels.ts`;
`scripts/forms.test.ts` fails when one does not.

## Licence and REUSE

The workspace is licensed under [GPL-3.0-only](LICENSES/GPL-3.0-only.txt).
Add SPDX metadata in file headers or in [`REUSE.toml`](REUSE.toml) for files
such as the root README, JSON files, and generated lockfiles. Run
`reuse lint` to verify coverage.

## Commits

Conventional Commits, `Signed-off-by` required, plus `Assisted-by:` when a tool
wrote part of the change. See `AGENTS.md` for the full convention.

## Desktop translations

The desktop launcher reads bundled string catalogs from the `axlauncher_i18n`
package in `shared/i18n/`. JSON catalogs in `shared/i18n/locales/` are embedded
at build time, and the package exposes lookup by locale tag without depending
on the launcher or its UI toolkit. Use a stable, feature-scoped key in
`en-US.json`, and add it to each translation catalog. Put complete sentences in
the catalog. Named arguments such as `{code}` may be reordered, but their names
must not change. Keep technical diagnostics and user-supplied content separate
from interface copy.

Only English (`en-US`, the source) and Simplified Chinese (`zh-CN`) are
supported for now. Other locales, including `zh-TW`, are deferred: do not add a
catalog or a language option until maintainers approve the locale and list it in
`crowdin.yml`. A stored value for an unsupported locale stays on disk unchanged
and the interface falls back to English.
The root `crowdin.yml` configures the source and export paths for a file-based
Crowdin project. A maintainer can connect the repository in Crowdin's GitHub
integration, select the default branch and that configuration file, and set
English as the source and Chinese Simplified as the target. Upload the existing
Chinese translations once before enabling synchronization, then review the
integration's translation pull requests like any other code change. No Crowdin
credentials or runtime connection are needed by the launcher.

Run `cargo test -p axlauncher_i18n --locked` for catalog parity, named
arguments, locale fallback and interpolation. Run
`cargo test -p axlauncher_policy_tests --locked translation_keys` to check that
every literal message key in the frontend sources exists in `en-US.json`.

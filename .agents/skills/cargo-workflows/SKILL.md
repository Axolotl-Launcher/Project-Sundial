---
name: cargo-workflows
description: Change or troubleshoot Cargo dependencies, lockfiles, features, Rust toolchains, Nextest configuration, native artifacts or cross-target builds in Axolotl. Routine Rust edits and test runs use the root verification guide.
license: BSD-3-Clause
---

# Cargo workflows

Adapted for the Axolotl workspace. Run from the repository root so Cargo uses
its configuration. For ordinary checks follow [verification](../../../AGENTS.md#verification).
For desktop workers use `node scripts/desktop.ts exec cargo ...` to share the
[desktop build cache](../../../CONTRIBUTING.md#first-build).

## Dependencies and lockfiles

- Look for an existing workspace dependency, feature or import first. Confirm a
  new crate's identity and maintenance. Declare it in `[workspace.dependencies]`
  and inherit it from the member. Keep the [ownership rules](../../docs/crates.md)
  and [dependency policy](../../../CONTRIBUTING.md#dependency-policy) intact.
- Use `--locked` for builds, tests and resolution checks. Keep `Cargo.lock` in
  version control. A stale lock after an intentional manifest edit can be resolved
  with `cargo metadata --format-version 1` before compiling. Review the lock diff
  and new packages, then verify with `--locked`. Preserve unrelated changes.
- For one dependency use `cargo update -p <crate> --precise <version>`. Reserve
  full updates for an explicit workspace upgrade. `cargo generate-lockfile`
  re-resolves the whole tree. For registry issues see [mirrors](../../../CONTRIBUTING.md#cargo-registry-mirrors).
- Keep `rust-toolchain.toml`, workspace `rust-version` and `clippy.toml`'s `msrv`
  in sync. Members inherit the edition, Rust version, licence and lints. Upgrade
  [GPUI Kit and gpui-pre](../../../CONTRIBUTING.md#gpui-kit-upgrades) together.

## Choose a check

| Question | Evidence |
| --- | --- |
| Which consumers enable a feature? | `cargo tree --locked -e features -i <crate>` |
| Does the changed member compile? | `cargo check --locked -p <package>` |
| Did its behavior change? | `cargo nextest run --locked -p <package>` with an appropriate filter |
| Do examples in documentation work? | `cargo test --locked -p <package> --doc` because Nextest skips doctests |
| Is a target or feature affected? | Check that supported configuration explicitly. A host build covers only the host. |

## References by task

- [Members, dependency review and selective builds](references/workspace-patterns.md)
- [Feature resolution](references/feature-resolution.md) and [CI caching and Nextest](references/ci-and-nextest.md)
- [Native artifacts](references/native-artifacts.md) and [cross-compilation](references/cross-compilation.md)
- [Edition migrations](references/edition-migration.md) and [Rust 1.100 changes](references/rust-1.100-upgrade.md)

Use upstream examples for the specific mechanism. Match the workspace's current
manifests and CI. Add jobs or change the supported toolchain only within scope.

<!-- SPDX-FileCopyrightText: 2026-2027 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->

# Repository skills

These skills give contributors and coding agents task-specific guidance that is
too detailed for the root [agent guide](../../AGENTS.md). Read a skill's
`SKILL.md` before starting work that matches it, and resolve relative links from
that skill's directory.

## Available skills

| Skill | Use it for | Origin |
| --- | --- | --- |
| [`cargo-workflows`](cargo-workflows/SKILL.md) | Cargo lockfile policy, dependency updates, feature resolution, nextest, cross builds, MSRV and toolchain changes | Upstream [po4yka/rust-skills](https://github.com/po4yka/rust-skills/tree/d9ab525a6566b687980d3b4c05b97a197802876a/skills/cargo-workflows); vendored at the intake base commit |
| [`gpui-kit`](https://github.com/longbridge/gpui-kit/blob/v1.2.0/skills/gpui-kit/SKILL.md) | Building or changing GPUI Kit views, components, state, actions, async work and tests | Upstream [longbridge/gpui-kit v1.2.0](https://github.com/longbridge/gpui-kit/blob/v1.2.0/skills/gpui-kit/SKILL.md); linked directly, not vendored |
| [`gpui-kit-design-guides`](https://github.com/longbridge/gpui-kit/blob/v1.2.0/skills/gpui-kit-design-guides/SKILL.md) | Design rules for screens, layout, color, typography, interaction states, overlays and interface copy | Upstream [longbridge/gpui-kit v1.2.0](https://github.com/longbridge/gpui-kit/blob/v1.2.0/skills/gpui-kit-design-guides/SKILL.md); linked directly, not vendored |
| [`turborepo`](turborepo/SKILL.md) | Turbo task configuration, filtering, caching, environment variables and CI | Owner's local `magpie-skills/.skills/turborepo`; added in this intake |

## Selection rationale

- `cargo-workflows` matches the Rust workspace: `Cargo.lock` is committed,
  `rust-toolchain.toml` pins the toolchain, and CI runs `cargo nextest`.
- `gpui-kit` matches `frontend/ui`, which depends on the workspace `gpui-kit` crate
  and re-exports `gpui_kit` for the desktop frontend.
- `gpui-kit-design-guides` is the normative companion to `gpui-kit`. The root
  guide points UI work at the `gpui-kit` skill, which requires the Design
  Guides for visible surfaces.
- `turborepo` matches the pnpm workspace and `scripts/turbo.ts`, which drive
  `turbo run` for the platform build and development shells. Workspace lint and
  test tasks run directly against Cargo.

## Candidates not included

- `webapp-testing`: the repository has no web, Playwright, Puppeteer or
  WebDriver surface.
- `refactoring-ui` and `ui-ux-pro-max`: `frontend/ui` is a Rust GPUI crate, not a
  web UI library.
- `orchestration`: the repository does not document an Orca worker workflow for
  contributors.
- Marketing, presentation and document skills do not serve this codebase.

## Vendored and linked skills

- `cargo-workflows` and `turborepo` are vendored under `.agents/skills/` so they
  remain available offline. Their original intake record is preserved in this
  file's history: intake base `84139ebaac711eed986e0bc6f555c1bb6567dd20`,
  2026-12-02 UTC. `turborepo` only ships `SKILL.md`; `cargo-workflows` is
  unchanged from the intake commit. No machine-specific paths, lines-only URLs,
  credentials or other environment details were found in the copied files.
- `gpui-kit` and `gpui-kit-design-guides` are linked directly to the upstream
  files at `v1.2.0` instead of being copied here. They are not vendored, so
  there are no local snapshots to patch or prune; local corrections stay in
  [Axolotl's skill notes](../docs/skills.md).

## Refreshing a skill

1. For `gpui-kit` and `gpui-kit-design-guides`, update the upstream tag in
   [`README.md`](README.md), [`COPYING.md`](COPYING.md),
   [`skills.md`](../docs/skills.md) and [`zed-rules.md`](../docs/zed-rules.md)
   together with the workspace `gpui-kit` version.
2. For a vendored skill, copy `SKILL.md` and only the files it references from
   the owner's local `magpie-skills/.skills/<name>` folder or the upstream tag
   recorded in [`COPYING.md`](COPYING.md), then update its attribution.
3. Check for machine paths, personal data, local URLs and secrets, then run
   `pnpm spell`, `pnpm reuse` and `pnpm file-length`.

## Licensing

Copyright and licence details are in [`COPYING.md`](COPYING.md). The
`turborepo` source declared no licence or copyright holder. It is included
with the repository owner's approval in PR #85 under the repository's
GPL-3.0-only licence, as recorded in `COPYING.md` and
[`REUSE.toml`](../../REUSE.toml). The linked GPUI Kit skills remain under their
upstream licence at the linked revision.

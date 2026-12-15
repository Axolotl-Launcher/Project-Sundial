<!-- SPDX-FileCopyrightText: 2026 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->

# Repository skills

Use the entry point for the decision at hand. Follow links as needed. A routine
build, test run or translation edit does not require reading the build system
or framework manuals.

| Decision | Start here |
| --- | --- |
| Screen design, layout, styling, interaction or interface wording | [Axolotl design guide](gpui-kit-design-guides/SKILL.md) |
| GPUI components, state, actions, rendering or tests | [GPUI Kit](gpui-kit/SKILL.md) |
| Cargo dependency resolution, features, tools, targets or test configuration | [Cargo workflows](cargo-workflows/SKILL.md) |
| Turbo tasks, filters, cache inputs or environment forwarding | [Turborepo](turborepo/SKILL.md) |

## Maintaining the local copies

[Third-party notices](COPYING.md) record the upstream versions and licences.
These copies adapt the original skills to Axolotl. When refreshing a skill,
compare upstream changes against the local version. Preserve project-specific
instructions, relative links, modification notices and attribution. Exclude
machine paths, private data and missing site assets. Verify local references,
`pnpm spell` and `pnpm reuse` after a refresh.

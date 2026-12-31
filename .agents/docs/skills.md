<!-- SPDX-FileCopyrightText: 2026-2027 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->

# Using upstream skills in Axolotl

Choose the section for the decision at hand. These local notes and the
[root guide](../../AGENTS.md) take precedence over upstream workflow defaults.
Resolve API questions against the pinned source and the nearest working caller.

## Desktop design

Start with the user's reference and the closest working screen. Identify the
object, the decision and the next action. For a new screen or redesign use the
full [GPUI Kit design guide](https://github.com/longbridge/gpui-kit/blob/v1.2.0/skills/gpui-kit-design-guides/references/design-guides.md).
For a local edit, follow the narrow-change path in the [design skill](https://github.com/longbridge/gpui-kit/blob/v1.2.0/skills/gpui-kit-design-guides/SKILL.md)
even when its description requests a full read. For example, a label change
needs [interface language](https://github.com/longbridge/gpui-kit/blob/v1.2.0/skills/gpui-kit-design-guides/references/design-guides.md#interface-language)
and the surrounding labels. Keep the existing layout unless the text no longer fits.

| Surface | Local example | What to preserve |
| --- | --- | --- |
| Top-level page | [Panel shell](../../frontend/app/src/panel/shell.rs) | Align the title and body. Keep the scrollbar at the viewport edge. |
| Searchable collection | [Discover toolbar](../../frontend/app/src/discover/toolbar.rs) | Group search, filters and ordering above results. Leave height for the results. |
| Controls | [Component preview](../../frontend/app/src/panel/component_preview.rs) | Match label baselines, control sizes, gaps and selected states. |
| Dense rows | [Instance content](../../frontend/app/src/panel/instances/content_index/view/rows.rs) | Align names and trailing controls. Protect actions when names grow. |

- Put the object or result first. Give a clear default action the strongest
  emphasis in its group. Keep secondary actions quieter and common commands
  reachable by keyboard and visible without hover.
- Use [shared controls](../../frontend/ui/src/controls.rs) and theme roles.
  Axolotl's [metrics](../../frontend/ui/src/tokens.rs) include logical pixels.
  Preserve that density. Align peers at their container and use smaller gaps
  within groups than between groups. Let secondary tools wrap before titles clip.
- Remove decorative numbering, nested cards, badges and captions that repeat
  the visible content. Keep labels that distinguish states or explain consequences.
  A delete dialog names the instance, describes the loss once and offers `Delete`.
  Reuse [existing terms](../../shared/i18n/locales/en-US.json) in each locale.
- Inspect layout at normal and narrow widths with a long name or translation.
  [List tests](../../tests/frontend/app/src/panel/component_preview/lists.rs) show
  how to compare column edges at 640 and 1128 px; a new screen records both
  checks in its pull request. For interaction changes, check
  focus, feedback and dismissal. Inspect the rendered result when available.
  If visual inspection is unavailable, run applicable tests and report the gap.
- Keep style consistent across screens: use theme and palette roles and shared
  controls instead of inline colours, spacing or one-off variants. Hover,
  pressed and selected states must be mutually exclusive in both light and
  dark themes, and peers must share baselines, control heights and gutters.
- Treat motion as part of the state contract: use the shared duration and easing
  tokens in [motion](../../frontend/ui/src/motion.rs), define entry and exit for
  each animated state, and settle or interrupt cleanly when an action supersedes
  it. Do not let animation hide required feedback or leave a control in a
  half-open state; verify the final state in tests or rendered inspection.

## GPUI implementation

Use the [GPUI Kit skill](https://github.com/longbridge/gpui-kit/blob/v1.2.0/skills/gpui-kit/SKILL.md) for UI mechanics. Its
standalone examples import `gpui_kit` directly. In `frontend/app` and
`frontend/lab`, use [axlauncher_ui](../../frontend/ui/src/lib.rs). Check its
exports before adding a control. `frontend/ui` owns shared styling and wrappers.

- Keep subscriptions, state creation and I/O out of `render`. Use stable domain
  IDs for reorderable rows. Follow [panel subscriptions](crates.md#panel-subscriptions)
  for desktop events. Apply an outcome once and ignore superseded results.
- GPUI prevents re-entry into an entity already being updated. Use the supplied
  state for that entity. A different available entity can be read directly, as
  in the [rename dialog](../../frontend/app/src/panel/instances/rename/dialog.rs)
  with `self.name.read(cx).value()`. Introduce a snapshot only for an actual
  lifetime or re-entry problem. See the upstream [entity notes](https://github.com/longbridge/gpui-kit/blob/v1.2.0/skills/gpui-kit/references/gpui/entity.md)
  for examples of indirect cycles.
- Follow [local test placement](../../tests/AGENTS.md) and [UI test examples](../../tests/frontend/app/src/panel/component_preview.rs).
  Check the affected behavior without pausing for routine manual review.
  The Zed snapshot supplies [GPUI mechanics](zed-rules.md#gpui) and
  [timer examples](zed-rules.md#timers-in-tests) only. Its README edits, release
  process and other repository instructions do not apply here.

## Cargo and Turbo

Use [Cargo workflows](../skills/cargo-workflows/SKILL.md) when changing
resolution, features, toolchains, test configuration or native builds. For
ordinary edits use [scoped verification](../../AGENTS.md#verification).

- Keep `rust-toolchain.toml`, workspace `rust-version` and `clippy.toml`'s `msrv`
  aligned per [the workspace rules](../../CONTRIBUTING.md#code-rules). Members
  inherit the workspace lints, including `unsafe_code = "deny"`.
- Use `--locked` for builds and tests. After an intentional manifest edit,
  resolve a stale lock with `cargo metadata --format-version 1` and review the
  diff before building. Use [desktop setup](../../CONTRIBUTING.md#first-build)
  for embedded workers. Keep changes to dependencies and CI within the request.
- Use [Turborepo](../skills/turborepo/SKILL.md) only for changes to Turbo tasks,
  filters, caching or environment forwarding. Check [turbo.jsonc](../../turbo.jsonc)
  and [the platform selector](../../scripts/turbo.ts). A Cargo-only CI job or
  an unrelated package script needs no Turbo setup.

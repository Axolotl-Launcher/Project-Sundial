---
name: gpui-kit-design-guides
description: Design and review Axolotl desktop UI. Use for visible changes to layout, controls, states, motion, or interface copy. Follow the local examples and consult the sections relevant to the change.
---

# Axolotl desktop design

Adapted from the [GPUI Kit Design Guides](references/design-guides.md) for Axolotl.

Start with the user's reference and the closest working screen. Identify what the
person came to do, what they need to see and which action comes next. For a
small edit, preserve the surrounding composition. For a new screen or redesign, use the full
[guide](references/design-guides.md) and compare the result with the reference.

## Choose an existing pattern

| Surface | Starting point | What to preserve |
| --- | --- | --- |
| Top-level page | [Panel shell](../../../frontend/app/src/panel/shell.rs) | Align the title, toolbar and body. Keep the scrollbar at the viewport edge. |
| Searchable collection | [Discover toolbar](../../../frontend/app/src/discover/toolbar.rs) | Group search, filters and ordering above the results. Give results the remaining height. |
| Settings and controls | [Component preview](../../../frontend/app/src/panel/component_preview.rs) | Match label baselines, control sizes, gaps and selected states. |
| Dense rows | [Instance content](../../../frontend/app/src/panel/instances/content_index/view/rows.rs) | Align names and trailing controls across rows. Protect action hit areas when names grow. |

## Make the hierarchy visible

- Put the object or result first. Use one prominent action per decision when
  there is a clear default. Use `primary_button` for that action and
  `secondary_button` or a menu for less frequent commands. Keep common actions
  reachable by keyboard and visible without hover.
- Align peers on the same edges. Use a small gap inside a group and a larger gap
  between groups. In a narrow window let secondary tools wrap or collapse before
  a title or primary action clips. Keep the main content's scroll owner clear.
- Use the [shared controls](../../../frontend/ui/src/controls.rs), theme roles and
  [metrics](../../../frontend/ui/src/tokens.rs) through `axlauncher_ui`. Fix a
  misaligned group at its container before offsetting individual children.
- Give content room. Remove decorative numbering, repeated headings, nested
  cards, badges and explanatory text that add no decision. Keep a badge when
  it distinguishes an important state. Use color alongside a label or icon.
- Name destinations with nouns and commands with verbs. In an instance menu,
  use `Rename…` and `Export…` for commands that open another step. In a
  delete dialog, name the instance, explain
  the consequence once and label the action `Delete`. For an empty filtered
  list, offer `Clear filters` if available. Keep each locale natural and reuse
  [existing terms](../../../shared/i18n/locales/en-US.json).

## Inspect the change

For a layout change, compare the actual result at a normal and narrow width.
Check the first thing the eye lands on, shared edges, clipping and the next
click. Try a long name or translation. For interactions, follow the keyboard
path and check visible focus, feedback and dismissal. Escape should return
focus to the trigger when closing an overlay. Check other states the change
can affect, including loading, empty, failed and disabled states.

Use a running window or screenshot for visual judgment when available. The
[layout tests](../../../tests/frontend/app/src/panel/component_preview/lists.rs) show how
to check column alignment at 640 and 1128 px. If a window is unavailable,
verify what the tests and source can establish and say what remains unseen.
Fix visible defects before finishing. Keep the review proportional to the edit.

For details, jump to [alignment](references/design-guides.md#alignment-details),
[overlays](references/design-guides.md#feedback-and-overlays),
[copy](references/design-guides.md#interface-language),
[motion](references/design-guides.md#motion) or
[accessibility](references/design-guides.md#accessibility-checklist).

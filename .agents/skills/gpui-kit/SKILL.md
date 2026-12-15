---
name: gpui-kit
description: Implement or test GPUI Kit views in Axolotl. Use for components, state, rendering, actions, focus, events, async tasks and UI integration tests. For appearance or copy use gpui-kit-design-guides.
---

# GPUI Kit in Axolotl

Adapted from the GPUI Kit skill for this workspace. Read the closest implementation
and the relevant section of the [Coding Guides](references/coding-guides.md).
For visible changes, start with the [design guide](../gpui-kit-design-guides/SKILL.md).
Use upstream examples for mechanics and the pinned source for signatures.

## Choose the owner

- In `frontend/app` and `frontend/lab`, import from `axlauncher_ui`. Check the
  [exports](../../../frontend/ui/src/lib.rs) and a caller before adding a control.
  The `frontend/ui` crate wraps `gpui_kit` and owns reusable styles and controls.
- For an existing control, reuse its state and events. For a new one, check the
  [component families](references/conventions.md) and [catalog](references/usage.md#component-catalog).
  The [upstream recipe](references/recipes.md) illustrates retained state in a standalone app.
- Use `RenderOnce` for value-like presentation and `Entity<T>` for retained behavior.
  Keep state creation, subscriptions and I/O out of `render`. Use stable domain
  IDs when items can move. Store tasks and subscriptions on their lifetime owner.
- Follow [panel subscriptions](../../docs/crates.md#panel-subscriptions) for desktop
  events. Apply a result once. Ignore superseded results and show actionable
  failures in the surface that owns the operation.

## Verify the affected behavior

Use pure tests for calculations, a GPUI context for state changes and a rendered
view for pointer, focus, keyboard or geometry. Follow [local tests](../../../tests/frontend/app/src/panel/component_preview.rs)
for imports and [test placement](../../../tests/AGENTS.md). Run the relevant
`axlauncher_frontend` or `axlauncher_ui` tests. A successful compile alone cannot
verify alignment or interaction. For details see [testing](references/gpui/test.md).

## GPUI References

Choose the mechanism the task touches. For gaps in the Kit references, see
the [Zed GPUI excerpts](../../docs/zed-rules.md).

| Topic                       | File                                                   | Load when                                                       |
| --------------------------- | ------------------------------------------------------ | --------------------------------------------------------------- |
| Actions & keybindings       | [action.md](references/gpui/action.md)                 | `actions!`, `bind_keys`, `on_action`, `key_context`             |
| Async & background tasks    | [async.md](references/gpui/async.md)                   | `cx.spawn`, `background_spawn`, `Task`, async I/O               |
| Context management          | [context.md](references/gpui/context.md)               | `App`, `Window`, `Context<T>`, `AsyncApp`                       |
| Custom elements (low-level) | [element.md](references/gpui/element.md)               | `Element` trait, `request_layout`, `prepaint`, `paint`          |
| Entity state                | [entity.md](references/gpui/entity.md)                 | `Entity<T>`, `WeakEntity`, state management                     |
| Events & subscriptions      | [event.md](references/gpui/event.md)                   | `cx.emit`, `cx.subscribe`, `cx.observe`                         |
| Focus & keyboard nav        | [focus-handle.md](references/gpui/focus-handle.md)     | `FocusHandle`, `track_focus`, Tab navigation                    |
| Global state                | [global.md](references/gpui/global.md)                 | `Global` trait, `cx.set_global`, app-wide config                |
| Layout & styling            | [layout-style.md](references/gpui/layout-style.md)     | `div()`, `h_flex()`, `v_flex()`, flexbox, overflow, positioning |
| ElementId                   | [element-id.md](references/gpui/element-id.md)         | `ElementId`, `.id()`, uniqueness rules, stateful elements       |
| Testing                     | [test.md](references/gpui/test.md)                     | `#[gpui_kit::test]`, `TestAppContext`, `VisualTestContext`      |

Deep dives, for when the topic file is not enough:

- **Element trait**: [element-api.md](references/gpui/element-api.md) (complete API, hitbox, events) ·
  [element-patterns.md](references/gpui/element-patterns.md) (text, interactive, container, composite) ·
  [element-examples.md](references/gpui/element-examples.md) (full examples) ·
  [element-best-practices.md](references/gpui/element-best-practices.md) (performance, state, pitfalls) ·
  [element-advanced.md](references/gpui/element-advanced.md) (custom layouts, async updates, virtual lists)
- **Entities**: [entity-api.md](references/gpui/entity-api.md) (complete API, lifecycle) ·
  [entity-patterns.md](references/gpui/entity-patterns.md) (model-view, cross-entity, observer) ·
  [entity-best-practices.md](references/gpui/entity-best-practices.md) (memory, performance) ·
  [entity-advanced.md](references/gpui/entity-advanced.md) (collections, registry, debounce, state machines)
- **Testing**: [test-examples.md](references/gpui/test-examples.md) (organization, setup, assertions, running tests) ·
  [test-reference.md](references/gpui/test-reference.md) (re-entrancy, property tests, mocking)

---
name: turborepo
description: Configure or troubleshoot Turbo tasks, package filters, cache keys and environment forwarding in Axolotl. Use for scripts or CI only when they change how Turbo runs.
---

# Turborepo in Axolotl

Check [turbo.jsonc](../../../turbo.jsonc), the [platform selector](../../../scripts/turbo.ts)
and the relevant package script. Rust lint and test scripts run through Cargo.
A change to an unrelated script or workflow needs no Turbo setup.

For version-specific behavior, use the relevant page from the installed
`node_modules/turbo/docs/README.md` index. Resolve a workspace link with
`node -p "require.resolve('turbo/package.json')"` if necessary. When dependencies
are missing and needed, use the [workspace setup](../../../CONTRIBUTING.md#first-build).

Check that the intended tasks and packages are selected. For cache changes,
verify that changing an input invalidates the affected task.

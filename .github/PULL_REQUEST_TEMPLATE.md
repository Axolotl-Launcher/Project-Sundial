<!--
SPDX-FileCopyrightText: 2026 Axolotl Team
SPDX-License-Identifier: GPL-3.0-only
-->

## Summary

<!-- One to three sentences on what changes for a user after this PR. -->

## Motivation

<!-- The problem this solves. Link an issue when one exists: Closes #123. -->

## Changes

<!--
Key changes by module, not a restatement of the diff. The modules are the
crates under backend/contracts, backend/core, backend/event, backend/owners,
backend/workers, frontend/*, shared/*, host/* and tools/*, and the product
modules in .github/docs/feature-inventory.md.
-->

## Testing

<!--
Commands actually run, and their real result. If something was not run, say
why rather than leaving the section empty or claiming a pass.
-->

```bash
# e.g. cargo nextest run --workspace
```

## Breaking Changes

<!--
Interface, configuration, data or behaviour changes, with how to migrate.
Write "None" when there are none.
-->

None

## Related

<!-- Closes #..., Refs #..., design docs. -->

## Checklist

<!--
Tick what applies. Leave items unticked rather than deleting them.
The four development-standard gates apply to every PR: confirm
`.agents/docs/development-standard.md` item by item, with a reason for any
item that does not apply.
-->
- [ ] Every lifecycle item in `.agents/docs/development-standard.md` is confirmed, or its non-applicability is explained in this PR
- [ ] Every observability item in `.agents/docs/development-standard.md` is confirmed, or its non-applicability is explained in this PR
- [ ] Every residency item in `.agents/docs/development-standard.md` is confirmed, or its non-applicability is explained in this PR
- [ ] Every dependency item in `.agents/docs/development-standard.md` is confirmed, or its non-applicability is explained in this PR
- [ ] The change stays inside existing crate ownership, or the boundary change was agreed and `.agents/docs/crates.md` is updated
- [ ] User-visible behaviour changes update `.github/docs/feature-inventory.md`
- [ ] New `#[compat]` branches state `reason` and `remove_when`
- [ ] New dependencies follow the dependency policy in `CONTRIBUTING.md`
- [ ] UI changes follow `.agents/docs/skills.md` and record the 640 px and 1128 px checks
- [ ] Resolved entries were removed from `.deslop-please.allow`

<!--
Release Notes is the final section. Keep the heading, a blank line and one
bullet starting with Added, Fixed or Improved, or keep - N/A when the change
has no user impact. The one exception is a change to gpui itself (including
its benchmark and test harnesses): it always gets a - [GPUI] Improved ...
bullet, even when nothing is user-facing, because GPUI is consumed as a
library.
-->
Release Notes:

- N/A

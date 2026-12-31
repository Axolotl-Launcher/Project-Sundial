<!--
SPDX-FileCopyrightText: 2026-2027 Axolotl Team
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

## Dependency change

<!--
Required only when this PR changes Cargo.toml, Cargo.lock, package.json or
pnpm-lock.yaml, or adds `#[allow(deprecated)]`, a `[patch.` override, or a
`*.patch` file. State the evaluation conclusion, and name the reason for any
deprecated allowance or patch. Leave this section empty when nothing changes.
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
The development-standard gates below mirror every checklist in
`.agents/docs/development-standard.md`; confirm each checklist item by item,
with a reason for any item that does not apply.
-->
- [ ] Confirmed every item in the Lifecycle checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR
- [ ] Confirmed every item in the Observability checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR
- [ ] Confirmed every item in the Residency checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR
- [ ] Confirmed every item in the Dependency change checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR
- [ ] Confirmed every item in the Cancellation safety checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR
- [ ] Confirmed every item in the Error handling checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR
- [ ] Confirmed every item in the Removal checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR
- [ ] Confirmed every item in the Persistence and migration checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR
- [ ] Confirmed every item in the Settings and schema checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR
- [ ] Confirmed every item in the Security boundary checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR
- [ ] Confirmed every item in the Tests and reproduction checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR
- [ ] Confirmed every item in the Delivery and review checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR
- [ ] Confirmed every item in the Code comments and tests checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR
- [ ] Confirmed every item in the Feature flag and compatibility branch checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR
- [ ] Confirmed every item in the Hot-path performance checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR
- [ ] Confirmed every item in the UI consistency checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR
- [ ] Confirmed every item in the Cache and disk I/O checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR
- [ ] Confirmed every item in the Unsafe memory checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR
- [ ] Confirmed every item in the Platform and shared layer checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR
- [ ] Confirmed every item in the Performance and motion modes checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR
- [ ] Confirmed every item in the Failure boundary tests checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR
- [ ] Confirmed every item in the Yoda conditions checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR
- [ ] Confirmed every item in the Language and runtime pitfalls checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR
- [ ] Confirmed every item in the Database and operating-system pitfalls checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR
- [ ] Confirmed every item in the Submodule and vendored licences checklist of .agents/docs/development-standard.md, or explained non-applicability in this PR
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

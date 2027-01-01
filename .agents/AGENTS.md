<!-- SPDX-FileCopyrightText: 2026-2027 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->

# Agent documentation

Keep shared starting instructions in the [root guide](../AGENTS.md). Put a
crate-specific constraint beside its owner. Add a lasting rule when it prevents
an observed, recurring mistake and gives the reader a concrete decision.

Update existing `docs/` topics when a contract changes. Create a topic when the
requested work needs a durable reference that has no suitable home. Routine
maintenance within the task needs no separate approval. Keep unrelated proposals
out of feature changes. Explain deliberate rule changes in the commit message.

Keep bundled [skills](skills/README.md), their references and the Zed snapshot
unchanged during project work. The GPUI Kit skills are linked directly to their
upstream tag rather than vendored; keep those links in step with the workspace
`gpui-kit` version. Put local corrections and examples in
[Axolotl's skill notes](docs/skills.md). When explicitly refreshing a bundled
copy, preserve attribution and recheck the notes against the new version.

Keep drafts and logs in the ignored `plans/` directory if needed. Production
code, scripts, tests, build tools and CI must stay independent of its contents.

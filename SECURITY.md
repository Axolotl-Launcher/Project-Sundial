<!-- SPDX-FileCopyrightText: 2026-2027 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->
# Security policy
Axolotl-2.0 is a desktop Minecraft launcher. This policy covers the launcher,
its release artifacts and the repository workflows that build them.

## Reporting a vulnerability
Report security vulnerabilities privately to
[security@axlmc.org](mailto:security@axlmc.org). The load maintainer receives
every report. Do not open a public issue, pull request or discussion for a
vulnerability; email is the only reporting channel.

Do not attach credentials, tokens or personal data to a report, and do not
test against accounts, machines or data you do not own.

Include what you can of:
- the affected version, platform and launcher build;
- the steps to reproduce and the impact you expect;
- any logs, crash reports or screenshots that show the problem without
  secrets.

## Supported versions
The project is in 0.x development. Fixes land on `main` and ship in the next
release; older releases do not receive backports.

## What is in scope
- the launcher application and its bundled worker libraries;
- sign-in and credential storage for Microsoft and Yggdrasil accounts, and
  the catalog API keys the launcher uses;
- download verification, community mirrors, and the release pipeline and its
  artifacts;
- the repository workflows and the keys that sign releases or the Nix cache;
- vulnerabilities in the Minecraft versions, mod loaders, Java runtimes and
  mods the launcher installs or manages, including those a mod triggers in
  the game.

For the last group, report the issue here as well as to Mojang, the loader,
the runtime vendor or the mod author. The launcher tracks advisories that
affect components it installs or manages and delivers fixes through them:
updating a managed component to a patched release, pinning a fixed version
for new installs, and repairing or replacing affected files in existing
installations.

Problems that only concern a third-party service or mirror belong to its own
maintainers.

## What happens next
You will receive an acknowledgement within three working days. The
maintainers triage the report, keep you informed of the assessment and tell
you when a fix is released.

Please give the project a reasonable time to ship a fix before disclosing
the issue publicly. We are glad to agree on a disclosure date with you and to
credit you in the release notes if you wish.

## Urgent reports
Report a suspected credential leak or a compromised signing key with the same
address and mark the subject `URGENT`. This includes credentials stored by
the launcher, catalog API keys and the keys that sign releases or the Nix
cache.

## Good-faith research
We will not pursue legal action against researchers who follow this policy
in good faith, avoid privacy violations, data destruction and disruption of
services, and give us a reasonable time to fix the issue before disclosing
it.

## Other reports
Reports under the Code of Conduct go to the same address with `conduct` in
the subject.

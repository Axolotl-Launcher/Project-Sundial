<!-- SPDX-FileCopyrightText: 2026 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->

# Temporary zbus 5 backport

[RUSTSEC-2026-0724](https://rustsec.org/advisories/RUSTSEC-2026-0724.html)
is fixed in 6.9.0. GPUI's Linux accessibility and portal dependencies and
keyring's Secret Service backend still require 5.x. The workspace patch
applies only to that major version. The 6.x consumers use crates.io.

The MIT-licensed source in `vendor/zbus` comes from the
[5.19.0 crate](https://static.crates.io/crates/zbus/zbus-5.19.0.crate)
(SHA-256 `5db4be7c075cb421e4b7ee645541604239bd243ba7c357511f4ff3a74b555907`).
The copy contains `src/`, the readme, licence and the normalized manifest
without the examples, tests, benches or dev dependencies. It is unpublished.

Compare `src/message/{field_code,fields,header}.rs` to the archive to review
the backport of [upstream's fix](https://github.com/z-galaxy/zbus/pull/2251).
The 5.x decoder already consumes each field's variant. It now skips unknown
codes, keeps zero invalid, and discards unknown flag bits while preserving
known flags. All other source files match the archive.

Run `cargo nextest run --locked -p axlauncher_policy_tests --test zbus_headers`
on Linux. Check new zbus advisories manually while this path patch is in use.
Cargo's registry advisory checks do not cover a local fork.

When a patched 5.x release is available or the last 5.x consumer upgrades,
remove the patch, the vendored crate, its tooling exclusions and the test-only
5.x dependency and tests. Refresh the lockfile, then verify with
`cargo tree --locked --target all --all-features -i zbus` and `cargo deny check`.

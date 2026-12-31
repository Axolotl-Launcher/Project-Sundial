<!-- SPDX-FileCopyrightText: 2026-2027 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->

# Tests

Rust tests live under `tests/` and attach to their owning modules with `#[path]`.
For Node tests, follow the existing suite in `scripts/` or `tests/scripts/`.
Both are discovered by `pnpm test:scripts`.

Keep `shared/i18n` tests in its `src/tests.rs` so the crate can be copied and
tested independently.

Test the smallest observable behavior that distinguishes success from failure.
Prefer real code and local fixtures. Use doubles to isolate an external service
or make timing deterministic. For policy checks, prefer the actual dependency
graph, type or behavior over source snippets and exact documentation wording.
Desktop Home tests isolate account storage and wait for the initial account read
with `wait_for_accounts` before interacting with controls or measuring idle
animation frames, since the launch button animates its busy state until the read
finishes.

## Unit tests

A unit test belongs to the source file it exercises, so its path mirrors that
file under `tests/`:

```
backend/owners/launch/src/flow.rs  ->  tests/backend/owners/launch/src/flow.rs
```

Attach it from the source module:

```rust
#[cfg(test)]
#[path = "../../../../tests/backend/owners/launch/src/flow.rs"]
mod tests;
```

The module stays a child of the source module, so it keeps access to private
items. When one source file has several test modules, the first uses the
mirrored file and the others live in a directory named after it, for example
`tests/backend/owners/launch/src/chain/document_tests.rs`.

A test-only helper shared by several modules follows the same rule: it lives
here and the source module re-exports it under `#[cfg(test)]`.

## Integration and policy tests

- Repository-wide policy tests belong to the `axlauncher_policy_tests` package
  and live in `tests/tests/`.
- A test that needs only a crate's public API lives under
  `tests/<workspace-relative crate path>/tests/` and is declared as a `[[test]]` target in
  `Cargo.toml`.
- A policy test at `tests/tests/<name>.rs` is discovered automatically. One under
  `tests/tests/policy/<name>.rs` is not, so declare it as a `[[test]]` target in
  `tests/Cargo.toml` with `path = "tests/policy/<name>.rs"`. Name the file after
  the rule it guards and keep helper modules in a directory named after the test.

Split test files by module or scenario to stay within the 500-line code limit.

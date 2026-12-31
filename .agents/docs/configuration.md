<!-- SPDX-FileCopyrightText: 2026-2027 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->
# Tunable parameters
[`config/parameters.toml`](../../config/parameters.toml) is the single registry of
tunable values in production Rust. A tunable is a value a maintainer might change
without changing behavior: a timeout, interval, delay, limit, size, capacity,
concurrency, port or URL. Each one is a named constant beside its owner and a
`[[parameter]]` entry in the registry. `pnpm config:check` rejects unregistered
tunables and inline literals.
A value the user or environment picks is a setting, not a registry parameter.
Its default lives in [`settings_data.rs`](../../backend/owners/state/src/settings_data.rs);
the registry entry describes that default.
## Registry layout
The file holds `version = 1` and two arrays of tables, both sorted by
`owner:name`. `owner` is the repository-relative path to the file that defines
the constant.
| Field | Table | Meaning |
| --- | --- | --- |
| `name` | both | Constant name, uppercase snake case. |
| `owner` | both | File that defines the constant. |
| `kind` | `[[parameter]]` | `duration`, `number`, `url`, `text` or `array`. |
| `value` | `[[parameter]]` | Source expression, whitespace normalized, e.g. `Duration::from_secs(30)` or `"https://example.com"`. |
| `summary` | `[[parameter]]` | One sentence on what the value controls, copied from the constant's doc comment. |
| `reason` | `[[excluded]]` | Why a tunable-shaped constant is not a setting. |
## Naming and placement
- Define the constant in the file that owns the resource, with a `///` doc comment
  that states its effect. The comment becomes the `summary`.
- Type durations as `std::time::Duration` and build them with
  `Duration::from_secs`, `from_millis` and the like, so the value reads as it
  appears in the registry.
- Reference a constant from a format template by name, for example
  `format!("{API_BASE}/v1/status")`, instead of repeating its text.
- Put a Windows-only constant under `#[cfg(windows)]` next to the code it gates.
## What the check classifies as a tunable
`scripts/config-rust.ts` scans each constant declaration. A constant is
tunable-shaped when it is one of:
- a `Duration` constant (`duration`);
- a fixed-size numeric array such as `[u8; 4]` (`array`);
- a string holding a URL with a host (`url`);
- a string whose name contains `USER_AGENT` (`text`);
- a numeric or `Atomic` numeric constant whose underscore-separated name contains
  a token from `PARAMETER_TOKENS`, such as `TIMEOUT`, `LIMIT`, `MAX`, `SIZE`,
  `CAPACITY`, `URL`, `PORT`, `CONCURRENCY` or `RETRY` (`number`).

Other constants, including flags, identifiers, plain labels and lookup tables,
stay ordinary constants.
## What `pnpm config:check` enforces
1. The registry has the expected version, known fields only, no duplicate
   entries and sorted order.
2. Every `[[parameter]]` names a constant in its `owner` file whose classified
   kind and normalized value match the registry, and is not also excluded.
3. Every `[[excluded]]` names a constant that still exists and still looks like
   a tunable; remove the entry when the constant is renamed or goes away.
4. Every tunable-shaped constant in production Rust is registered or excluded.
5. A `Duration::from_*` literal is allowed only as the whole initializer of a
   registered `duration` parameter with the same value.
6. `Semaphore::new` or `Semaphore::const_new` with a numeric literal, and a
   string literal holding an http or https URL, are rejected outside the
   constant that owns them.

Production Rust means tracked `.rs` files outside `tests/`, `vendor/`, `node_modules/`,
`target/`, `dist/` and `.git/`, and outside `tests.rs` modules, with items
under `#[cfg(test)]` skipped. Scripts, tests and TypeScript configuration are
outside the registry.
## Exclusions
Add `[[excluded]]` only for a constant that matches a tunable name or type but is
not something a maintainer tunes. State the category in `reason`:
- unit conversions such as `BYTES_PER_MIB` or `MIB_PER_GIB`;
- format widths and wire or protocol constants such as `SHA1_HEX_LENGTH`,
  `DATE_LENGTH` or `MAX_DNS_MESSAGE`;
- operating-system flags such as `CREATE_NO_WINDOW`;
- game data and rendering tables such as `OCEAN_BIOMES`, `MARKER_COLORS` or
  `WATER_TINT`.

Interface design tokens (logical pixels, colors, key bindings, fonts) in
`frontend/ui` are not tunables and stay in their own modules.
## Adding or changing a value
To change a value, edit the constant and update `value` in the registry to match
the new source text. To add a parameter, declare the named constant with its doc
comment, insert a `[[parameter]]` entry in sorted position, and run
`pnpm config:check`. A run that reports a constant as tunable names its file and
line; either register it or, when it is not a setting, add an exclusion.
## Enforcement points
| Piece | Role |
| --- | --- |
| [`scripts/config-rust.ts`](../../scripts/config-rust.ts) | Lexes Rust, skips test items, collects constants and inline literals, and classifies tunables. |
| [`scripts/check-config.ts`](../../scripts/check-config.ts) | Parses and validates the registry, compares it with the scan, and provides the `pnpm config:check` command. |
| [`scripts/check-config.test.ts`](../../scripts/check-config.test.ts) | Unit tests for the scanner and every registry rule, run by `pnpm test:scripts`. |
| `pnpm config:check` | Part of `pnpm check` and the `guardrails` job in [repo-check.yml](../../.github/workflows/repo-check.yml). |

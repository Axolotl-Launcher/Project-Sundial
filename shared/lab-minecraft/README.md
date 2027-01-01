<!-- SPDX-FileCopyrightText: 2026-2027 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->

# Shared Lab Minecraft data

Vanilla Minecraft data reused across Lab tools, ported from AXL1's
`lab/shared/minecraft` so the recipe and command generators can share one source:

- `assets/minecraft-data.tar.gz` — one deterministic archive of per-version item manifests (`items/`), vanilla item tags (`tags/`), localization and potion lists (`vanilla/`), and the item icon atlas (`texture-atlas.json`, `texture-atlas.webp`).
- `assets/manifest.json` — SHA-256 digest of the archive and of every file it contains; storage verifies extracted caches against it.
- `src/` — version primitives (`types.rs`, `versions.rs`), archive extraction (`bundle.rs`), cached document loading (`resources.rs`), name resolution (`item_names.rs`) and atlas cropping (`atlas.rs`).

Rebuild the archive and manifest from an unpacked asset tree:

```sh
node scripts/pack-lab-minecraft.ts <path-to-assets>
```

`axlauncher_storage::cached_lab_minecraft` extracts the embedded archive into the launcher cache and verifies it before use; `axlauncher_core::desktop::lab_minecraft` exposes the extracted resources to the frontend. Data provenance and licensing are recorded in [sources.json](sources.json) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

<!-- SPDX-FileCopyrightText: 2026-2027 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->

# Shared Lab Minecraft data

Vanilla Minecraft data reused across Lab tools, ported from AXL1's
`lab/shared/minecraft` so the recipe and command generators can share one source:

- `assets/minecraft-data.tar.gz` — one deterministic archive of per-version item manifests (`items/`), vanilla item tags (`tags/`), localization and potion lists (`vanilla/`), and the item icon atlas (`texture-atlas.json`, `texture-atlas.webp`).
- `assets/manifest.json` — SHA-256 digest of the archive and of every file it contains; storage verifies extracted caches against it.
- `src/` — version primitives (`types.rs`, `versions.rs`), archive extraction (`bundle.rs`), cached document loading (`resources.rs`), name resolution (`item_names.rs`) and atlas cropping (`atlas.rs`).

New recipe projects target Java 26.4 (data version 5136, data pack format
129.0). The version picker retains Java 1.12 through 26.3. The 26.3 pack
format stays at 121.0. Version-specific game rules belong to the recipe
capability checks. Changing the default does not update a saved project.

For Java 26.4, intersect the item manifest with the Java item registry and
omit air. Expand nested item tags recursively and reject cycles or unknown
references. Take only Java entries from the potion manifest. Include the
freezing and extended freezing variants starting at 26.4. Keep the atlas
rectangles of earlier releases and reuse unchanged textures. See
[sources.json](sources.json) for the pinned inputs and the npm integrity value.

Rebuild the archive and manifest from an unpacked asset tree:

```sh
node scripts/pack-lab-minecraft.ts <path-to-assets>
```

`axlauncher_storage::cached_lab_minecraft` extracts the embedded archive into the launcher cache and verifies it before use; `axlauncher_core::desktop::lab_minecraft` exposes the extracted resources to the frontend. Data provenance and licensing are recorded in [sources.json](sources.json) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

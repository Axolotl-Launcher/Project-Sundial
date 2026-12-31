<!-- SPDX-FileCopyrightText: 2026-2027 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->

# Axolotl UI fonts

The desktop app loads five static weights of Axolotl UI before opening a window.
Each face uses [Onest](../Onest.ttf) wherever it has a glyph and
[Noto Sans SC](../NotoSansSC.ttf) for the remaining characters. A single family
keeps Chinese text available when the platform only looks up fallback fonts
in the system collection. Static faces let backends that select weights by
face distinguish Regular, Medium, SemiBold, Bold and ExtraBold.

Desktop builds embed [AxolotlUI.fontpack](AxolotlUI.fontpack). It starts
with five SHA-256 digests in ascending weight order. The following XZ stream
stores the Regular outline steps and the offsets of corresponding points
in the other four weights. Unshared glyphs and other tables are stored
verbatim. This reproduces the five original TrueType files byte for byte.

The first launch writes the faces to `fonts/0.ttf` through `fonts/4.ttf`
in the launcher cache. Subsequent launches verify the files against the
embedded digests. A missing, outdated or corrupt face triggers a rebuild.
If the cache is unavailable, the app can still use the faces in memory.

To regenerate the pack, put `fonttools` (4.68.0) and `xz` (5.8.3) on PATH
and run `node scripts/build-ui-fonts.ts` from the repository root. Git for
Windows includes `xz.exe` under `mingw64/bin`. The script checks each face
against the union of both source character maps before packing. Ordinary
builds and launches require neither command.

The derived family uses its own name. Distribute both the
[Onest license](../Onest-OFL.txt) and the
[Noto Sans SC license](../NotoSansSC-OFL.txt) with the application.

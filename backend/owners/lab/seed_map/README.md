<!-- SPDX-FileCopyrightText: 2026 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->

# Seed map structure previews

The desktop app runs the pinned [Cubiomes fork](../../../../vendor/cubiomes)
in an isolated [worker](../../../workers/host/seed-map/details.c). The engine
owns template selection, placement, building counts, points of interest and
loot seeds. The Rust owner applies template colors to those placements on
demand. Map footprints and area searches skip block assembly.

Java 26.4 worlds (data version 5136) use the engine's `MC_26_4` rules.
The 81 non-jigsaw templates share the 26.3 pack because only their data
version changed. The map and loot inspector use the selected release's
biome generation and loot tables.

| Java family | First bundled rules | Inspector |
| --- | --- | --- |
| Village | 1.14.4 | Street layout, building counts by profession and chests |
| Bastion remnant | 1.16.1 | Four variants, treasure room cutaway, chests and magma cube spawners |
| Ancient city | 1.19.2 | City center, paths, walls, camp layers, chests and fixed contents |
| Trial chambers | 1.21.1 | Room cutaway, vaults, spawners, chests, barrels, pots and dispensers |

The release aliases in the [worker](../../../workers/host/seed-map/renderer.c)
also apply to previews. For example, the bare 1.16 label uses 1.16.5 rules.
The preview draws colored cubes. Features such as trees and sculk patches
retain their piece indices and bounds but have no template blocks. Terrain
processors, entities, custom data packs and later world changes can alter
what appears in the game.

A container carries fixed contents or a table and an unsigned decimal loot
seed. Each loot call has its own random state. The inspector flags estimates
when earlier features consumed an unknown number of random draws. Loot is
summarized before inventory splitting and shuffling. Empty containers,
spawners and vaults are separate points. Opening a vault depends on gameplay.

## Updating the engine and resources

1. Integrate upstream changes in [Axolotl-Launcher/cubiomes](https://github.com/Axolotl-Launcher/cubiomes)
   using its [maintenance guide](../../../../vendor/cubiomes/tools/jigsaw/README.md).
   Publish the tested revision there before pinning its commit under
   `vendor/cubiomes`. The desktop integration uses the public
   [jigsaw API](../../../../vendor/cubiomes/docs/jigsaw.md).
2. When adding a release, update the release list in
   [the template conformance test](../../../../tests/backend/owners/lab/seed_map/src/structure/jigsaw/sources.rs) together with the worker's version
   mapping. Supply a local folder of Java server jars named after their
   versions, such as `1.21.11.jar`. Bundled and extracted server jars work.
   From the repository root run

   ```sh
   AXLAUNCHER_JIGSAW_JARS=/path/to/jars cargo test --locked -p axlauncher_seed_map source_templates_match_the_preview
   ```

   The test checks a local fixture on ordinary CI runs. Providing the jar
   directory checks every snapshot against its source. To intentionally
   rebuild the pack, also set `AXLAUNCHER_UPDATE_JIGSAW=1` for one run.
   Rerun the check with this flag unset to verify the embedded result.
   The generator stores only color runs and dimensions in `src/assets/jigsaw.gz`.
   Coordinates advance along X, then Z, then Y. Zero leaves existing blocks
   intact, one clears a block and other values index the palette starting
   at two. Snapshots share unchanged templates across releases. No server
   jars, raw NBT, game textures or network access are needed at build time.
3. Run the owner and Lab tests and exercise the packaged worker on a desktop
   platform. The smoke test checks four starts at seed `12345`, including
   trial chambers at X 0, Z 224 in Java 1.21.11, and empty chests in 1.21.1.
   It also compares 26.3 with 26.4 at the same seed for ice caves at
   (672, 0, 656), igloo loot at X 832, Z 1856 and ancient city loot at
   X −288, Z −288.

   ```sh
   cargo nextest run --locked -p axlauncher_seed_map -p axlauncher_lab
   node scripts/desktop.ts smoke seed_map_runs_on_demand
   ```

<!-- SPDX-FileCopyrightText: 2026-2027 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->

# Seed map world generation and structure previews

The desktop app runs the pinned [Cubiomes fork](../../../../vendor/cubiomes)
in an isolated [worker](../../../workers/host/seed-map/details.c). The engine
owns template selection, placement, building counts, points of interest and
loot seeds. The Rust owner applies template colors to those placements on
demand. Map footprints and area searches skip block assembly.

Stronghold markers cover all 128 starts from Java 1.9 and all three on
earlier supported releases. Each worker remembers the last world's resolved
positions, including its version and biome size. Before 1.19.3 the biome search
also advances the ring generator, so the worker resolves those rings in order.
Newer releases can skip biome searches outside the requested region.

[Nearby search](src/discovery/nearby.rs) uses marker-only requests for a
single structure type, independent of the viewport and enabled layers. It
returns up to eight structure starts within 1,024, 4,096 or 16,384 blocks
of the origin. The distance to each unscanned region bounds its nearest
possible start. Rows appear only once even a tie cannot change their order.
Changing type, radius, dimension or world cancels the old search.

Java 26.4 worlds (data version 5136) use the engine's `MC_26_4` rules.
The 81 non-jigsaw templates share the 26.3 pack because only their data
version changed. The map and loot inspector use the selected release's
biome generation and loot tables.

| Java family | First bundled rules | Inspector |
| --- | --- | --- |
| Ocean monument | 1.8.9 | Connected rooms, wings, guardians, gold and sponge rooms |
| Woodland mansion | 1.11.2 | Mirrored rooms, floor and secret-room filters, treasure, mobs and chests |
| Village | 1.14.4 | Street layout, building counts by profession and chests |
| Pillager outpost | 1.14.4 | Watchtower, overgrowth, tents, targets, logs, cages and chest |
| Bastion remnant | 1.16.1 | Four variants, treasure room cutaway, chests and magma cube spawners |
| Ancient city | 1.19.2 | City center, paths, walls, camp layers, chests and fixed contents |
| Trail ruins | 1.20.6 | Tower, roads, buildings and common or rare suspicious gravel |
| Trial chambers | 1.21.1 | Room cutaway, vaults, spawners, chests, barrels, pots and dispensers |

The release aliases in the [worker](../../../workers/host/seed-map/renderer.c)
also apply to previews. For example, the bare 1.16 label uses 1.16.5 rules.
The preview draws colored blocks. The template palette also describes
stairs, slabs, carpets, chains, fences, bars and panes. Mirror their
connections before rotating them into world space. Features such as trees and sculk patches
retain their piece indices and bounds but have no template blocks. Terrain
processors, entities, custom data packs and later world changes can alter
what appears in the game.

The [monument renderer](src/structure/monument.rs) builds the stepped
exterior, lit wing galleries, penthouse, vault, passageways and room designs
from the worker's oriented boxes and opening masks. The model starts at Y 39.
It omits water and the terrain-dependent foundations below the building.
A room can contribute blocks beyond its bounding box. The viewer assigns
those shared ceilings and supports to the building so the selectable room
bounds match the native pieces. Before 1.13 only sponge rooms are known.
Later versions also include individual wet sponges.
Early mansion chests with unknown random contents still have positions.
Fixed stacks, including the enchanted axe, remain visible in every version.
Outpost connector plates reserve their engine indices but stay invisible
in the preview, list and map. Allay markers identify spawn sites. The number
of allays in each group can vary.

A container carries fixed contents or a table and an unsigned decimal loot
seed. The loot tab and area search send up to 64 named rolls per request.
Each roll has its own random state. Fixed inventories bypass the worker and
stay in the original order with their container IDs. The inspector flags estimates
when earlier features consumed an unknown number of random draws. Loot is
summarized before inventory splitting and shuffling. Empty containers,
spawners and vaults are separate points. Opening a vault depends on gameplay.

## Data packs

Select a Java release and world type, then choose **Data packs** in the
map header. Add a folder containing `pack.mcmeta`, a ZIP with that file
at its root, or a mod JAR with a `data/` tree. Add dependencies first.
Re-adding a pack rereads it at the highest priority. **Unload all**
restores the vanilla map. This stack lasts for the current session.
Changing the release or world type unloads it. No pack paths or numeric
registry IDs are stored in seed history.

Importing a world loads its enabled `file/` packs in the order saved in
`level.dat`. The saved data version selects the pack overlays even when
two releases share a map preset. The saved dimension generators take
precedence over the preset even when no external packs are enabled.
This includes releases with separate world generation settings. Older
worlds retain the Large Biomes setting from the biome source or the
generator name. Disabled packs and unrelated files in the world's data pack folder stay
out of the map. If the stack fails to load, the map reports that it has
loaded the seed alone. Adding a pack manually is transactional and keeps
the previous map on failure.

- Java 1.18 and later support fixed and multi-noise biomes in the three
  standard dimensions. A definition needs an active distribution to
  appear. Search the biome picker for a namespaced ID and enable highlighting.
  Each dimension can supply a separate noise router. The map uses colors from
  `data/c/worldgen/biome_colors.json` ahead of grass and foliage colors.
- Java 1.19 and later support structure sets with random spread or concentric
  rings. The **Pack structures** layer also shows replacements for vanilla
  structure sets. The original markers for those sets are hidden.
  Press **N** and search by ID to locate a particular type. Select a start
  to save a waypoint or copy teleport coordinates.
- The map predicts fresh generation. Custom terrain can change heights.
  Unsupported placements are omitted and approximate starts are labelled.
  Ore, spawn, terrain, loot and 3D building queries still use vanilla rules.
  The map does not execute Java, mod hooks or custom codecs.

The [reader](src/data_packs/resources.rs) indexes archives in place. For packs
with overlays or NBT files it sends one batch of format selectors to cubiomes.
The worker returns the active entries and the template directory for the
release. The reader validates selected directory names locally, parses world
generation JSON and reads sizes and named jigsaw anchors from starting
templates. It never extracts an archive. It accepts at most 64 packs,
65,536 entries in total and a 12 MiB serialized snapshot. Resource files
can be up to 8 MiB. After gzip decoding, a starting template can occupy
up to 32 MiB, with a combined limit of 192 MiB for all templates. The worker caches
one compiled snapshot per lane. A cache miss resends that snapshot with
the query. Replacing it drains old tiles and cancels discovery before
using the new profile's IDs. See the [native contract](../../../../vendor/cubiomes/docs/datapacks.md)
for registry precedence, climate support and accuracy limits.

### Import and worker lifetime

The importer keeps each indexed archive open until it finishes reading
the selected entries. This prevents a replacement file at the same path
from supplying different data after indexing. Only active layers contribute
to the snapshot. A pack can replace a vanilla starting template without
supplying a new structure definition. When a structure set changes, cubiomes
uses its new dimension and spacing and skips the old set in the vanilla pass.

A worker receives the snapshot in memory. The 16 MiB message limit leaves
room for the tile request and trace metadata alongside a 12 MiB snapshot.
The worker installs a replacement only after compilation succeeds. A search
shares one query across regions, including retries after a worker restarts.
On Windows, the MinGW build links its threading runtime into the worker DLL
so the launcher can load it without an installed MinGW toolchain.

## Updating the engine and resources

1. Integrate upstream changes in [Axolotl-Launcher/cubiomes](https://github.com/Axolotl-Launcher/cubiomes)
   using its [maintenance guide](../../../../vendor/cubiomes/tools/jigsaw/README.md).
   Publish the tested revision there before pinning its commit under
   `vendor/cubiomes`. The desktop integration uses the public APIs for
   [jigsaws](../../../../vendor/cubiomes/docs/jigsaw.md),
   [mansions](../../../../vendor/cubiomes/docs/mansion.md) and
   [monuments](../../../../vendor/cubiomes/docs/monument.md).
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
   The generator stores dimensions, palette runs and simple block shapes
   in `src/assets/jigsaw.xz`. Connections use four bits, clockwise
   from north. Stair corners start at the north-east quarter.
   Coordinates advance along X, then Z, then Y. Zero leaves existing blocks
   intact, one clears a block and other values index the palette starting
   at two. Snapshots share unchanged templates across releases. No server
   jars, raw NBT, game textures or network access are needed at build time.
3. Run the owner and Lab tests and exercise the packaged worker on a desktop
   platform. The smoke test checks four Java 1.21.11 starts at seed `12345`,
   including trial chambers at X 0, Z 224, and empty chests in 1.21.1.
   [Four 26.4 starts](../../../../tests/tests/embedded_workers/landmarks.rs)
   use the same seed. Check the outpost at (−416, 4656), the monument at
   (608, −1840), the mansion at (4224, 8272) and trail ruins at (1328, 336).
   The marker query checks the projected tower center. In the same world
   the candidate at (608, 32) is in lush caves at Y 79 and must be absent.
   The tower at (−6768, −2576) reaches a valid biome and must appear.
   It also compares 26.3 with 26.4 at the same seed for ice caves at
   (672, 0, 656), igloo loot at X 832, Z 1856 and ancient city loot at
   X −288, Z −288.

   ```sh
   cargo nextest run --locked -p axlauncher_seed_map -p axlauncher_lab
   node scripts/desktop.ts smoke seed_map_runs_on_demand
   ```

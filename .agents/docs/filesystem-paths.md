# Filesystem path policy

`axlauncher_storage` is the only public entry point for launcher path
configuration and managed locations. Its internal `axlauncher_storage_layout`
crate implements the layout. Applications call through `axlauncher_core::storage`;
other systems never depend on layout directly. Document owners still read,
validate, and write their own documents. In particular, use
`state::load_settings` and `state::update_settings` for existing preferences,
`core::desktop::accounts` for account operations, and the Java-selection APIs
in `state` for Java preferences.

## Roots and overrides

| Location | Default | API |
| --- | --- | --- |
| Launcher configuration root | `%LOCALAPPDATA%\AXLauncher` | `DataDir::path(DataPath::Config)` |
| Launcher documents | `settings/*.json`, `data/*.json` and matching locks | `DataDir::document()` and `DataDir::lock_document()` |
| Workspace and registrations | `settings/locations.json` | `Document::Locations` |
| Partial download registry | `partial-downloads.json` under the machine cache | `DataDir::path(DataPath::PartialDownloads)` and `Document::PartialDownloads` |
| Partial file and range journal | `<destination>.axl-part` and `<destination>.axl-part.json` beside the destination | `ManagedFile::PartialDownload` and `ManagedFile::PartialDownloadJournal` |
| Shared content metadata cache | `content.db` under the machine cache | `DataDir::path(DataPath::ContentIndex)` |
| AI catalog cache | content-addressed `index-<sha>.json` and `providers/<id>-<sha>.json` plus `manifest.json` under `<cache>/ai-server` | `DataDir::path(DataPath::AiServer)` and `ManagedFile::AiServerManifest`, `ManagedFile::AiServerIndex`, `ManagedFile::AiServerProvider`, `ManagedFile::AiServerProviders` |
| Managed Java runtimes | `meta/runtimes` under the workspace | `DataDir::path(DataPath::JavaVersions)` |
| Minecraft instance content | `AXLauncher/content-cache` and `AXLauncher/content-staging` under the physical game directory | `minecraft_instances::ContentLocation` and `ManagedFile` |
| Modpack file ownership | `.axlpack` in a workspace profile or `AXLauncher/pack-lock.json` in an isolated Minecraft version | `ManagedFile::InstancePackLock` and `ManagedFile::MinecraftPackLock` |
| User files displaced by a modpack upgrade | `.axl-pack-backup` inside the upgraded instance | `ManagedFile::InstancePackBackup` |
| Native pack upgrade payload | `pack-payload` inside the private native version stage | `ManagedFile::MinecraftUpgradePayload` |
| Content replacement backup | `<old name>.axl-old` beside the old mod | `ManagedFile::ReplacedContent` |
| Content project icons | An index-specific directory under `content-icon` in the machine cache | `DataDir::path(DataPath::ContentIcons)` |
| Launcher cache | `AXLauncher` under the platform cache | `DataDir::path(DataPath::Cache)` |
| Desktop UI fonts | `fonts/<slot>.ttf` under the machine cache, verified against the embedded font pack | `StartupState::load_fonts` via `axlauncher_storage::cached_fonts` |
| Shared Lab Minecraft data | `lab-minecraft/<archive digest>/` under the machine cache, verified against the embedded bundle manifest; the current digest and one most recently used older digest are kept, and unleased older digests are evicted | `axlauncher_storage::cached_lab_minecraft` via `core::desktop::lab_minecraft` |
| Launcher logs | `logs` under the configuration root | `DataDir::path(DataPath::Logs)` |
| Axolotl workspace | `.axolotl` under configuration, or the portable root | `DataDir::path(DataPath::Workspace)` |
| Axolotl instances | `profiles` under the workspace | `DataDir::path(DataPath::Profiles)` |
| Shared game tree | `meta` under the workspace | `DataDir::game()` |
| Historical native archive cache | `meta/minecraft-natives` under the workspace | `GameDir::native_classifier_archive()` |
| Third-party authentication agent | `authlib-injector/authlib-injector-1.2.8.jar` under the machine cache | `DataDir::path(DataPath::AuthAgent)` |
| Terracotta and EasyTier | `AXLauncher/.axolotl/multiplayer/terracotta` under the user base | `rooms::HelperCache::terracotta`, `rooms::Lease::stage` |
| SakuraFrp client | `AXLauncher/.axolotl/multiplayer/sakurafrp` under the user base | `rooms::HelperCache::sakura`, `rooms::Lease::stage` |
| Launcher temporary directory | A private `AXLauncher-*` directory per operation in system temporary storage | `DataDir::scratch(ScratchSpace::Task)` |
| Worker library temporary directory | A private `AXLauncher-*` directory per worker under machine cache `workers` | `DataDir::scratch(ScratchSpace::Worker)` |
| Default workspace | `.axolotl` under the configuration root, or the portable root | `DataDir::path(DataPath::DefaultWorkspace)` |
| Temporary root | Platform temporary storage (Installed and Portable) or `<isolated>/tmp` | `DataDir::path(DataPath::Temp)` |
| Download debug probe file | `download-debug.bin` under the machine cache | `DataDir::path(DataPath::DownloadProbe)` |

`DataDir::startup()` selects Installed or Isolated mode, and Portable mode on
Windows. Installed configuration documents live in `%LOCALAPPDATA%\AXLauncher\settings`.
Its workspace defaults to `%LOCALAPPDATA%\AXLauncher\.axolotl`. Cache uses
the platform cache location. When that location is `%LOCALAPPDATA%`, cache
files use `%LOCALAPPDATA%\AXLauncher\cache`. A real `.axolotl` directory
beside the Windows executable selects Portable mode. The directory holds both
configuration and the workspace. Machine cache and scratch remain on their
platform locations. A nonempty `AXLAUNCHER_DATA_DIR` selects Isolated mode and
places configuration, cache, workspace and scratch under that root. Tests and
standalone tools can use `DataDir::isolated()` without reading the environment.
Missing platform directories and unusable portable roots are errors. Portable
mode has a fixed workspace and never falls back to Installed mode. A relocation
that fails before publication leaves the current workspace active; cleanup of
the old workspace after publication retries on the next start.

The settings service records an installed workspace override in
`settings/locations.json` alongside Minecraft-root registrations. A selection
leaves the running session on its active workspace and records a `Requested`
change for the next start. An existing workspace is selected as-is, preserving
the former workspace. A missing or empty destination receives a move. The
user can cancel a requested change from settings before restarting. Portable
and isolated modes have a fixed workspace.

Core applies a pending change before instance discovery. Game launches and
installations verify the saved workspace under a shared lock in configuration.
They retain the lock through process exit and completion of installation
writes. Relocation takes the exclusive lock and scans processes for the data
root's launch marker to find games that outlive their launcher. Storage renames
the workspace on the same volume. Across volumes it flushes the copied files and compares their contents in a
`.axolotl-move-<key>-<random>` directory beside the destination, then publishes
it with a rename. A retry clears staging left by the same move.
After publication, State records the destination as active and changes the
pending stage to `Cleanup`. Core rebases stored Java paths and asks Storage to
remove the old workspace after verifying that the destination contains its
remaining data. Cleanup failures leave the destination active, show a notice
and retry on the next start. Startup reports an unavailable active
custom workspace as a storage failure. Workers reconstruct the resolved roots
received from the host.

Settings, Java preferences and locations use documents under
`<Config>/settings`. Resolve their paths and writer locks through `DataDir`.

Storage resolves `AccountPaths` independently of the workspace, run mode and
`AXLAUNCHER_DATA_DIR`. The user base is `%LOCALAPPDATA%` on Windows,
`$XDG_CONFIG_HOME` (default `~/.config`) on Linux and
`~/Library/Application Support` on macOS. Keep `AXLauncher/data/accounts.json`,
`accounts.lock` and the private recovery files there. Storage keeps room leases,
private session directories and the atomic `rooms/sakura.json` recovery journal
under `AXLauncher/settings/rooms`. The journal holds ownership markers, target metadata
and cleanup state only. Credentials, invitations and raw provider configuration
stay out of it. The platform credential store holds secrets. Never package
these files with a workspace or export. Tests explicitly provision temporary
user storage.

Terracotta and SakuraFrp run from fixed executable paths independent of the
selected workspace. Keep the port file, logs and each helper's temporary
root in a private session directory. On Windows, Storage verifies the bundled
EasyTier files and connects the helper's extraction directory to the persistent
`terracotta/easytier` directory with an NTFS junction before opening a room.
Removing the session directory must leave the installed images intact.
During a workspace move, Storage temporarily sets the managed client directory
aside under the exclusive workspace lock and restores it to the default path.
An active client holds shared access to that same lock.

Close older launchers before upgrading. The in-place schema upgrade preserves
`accounts.pre-v5.json` and the old credential entries. Other sources remain in
place. Importing an older file manually requires signing in again. For offline
rollback, close all writers, preserve the new document and its credentials, then
restore the matching original file and credential set together.

## Documents and directory documents

`Document` variants are JSON documents. Writers lock the corresponding file
in the same directory. `DirectoryDocument` variants live
inside a particular instance or runtime directory and carry their own lock.

| Variant | File | Lock |
| --- | --- | --- |
| `Document::Settings` | `settings/settings.json` | `settings/settings.lock` |
| `Document::SettingsConfig` | `settings/config.json` (optional, handwritten) | Read with the local patch under `settings/settings.lock` |
| `Document::Locations` | `settings/locations.json` | `settings/locations.lock` |
| `Document::JavaCatalog` | `settings/javas.json` | `settings/javas.lock` |
| `Document::SeedMap` | `data/seed-map.json` | `data/seed-map.lock` |
| `Document::Schematics` | `data/schematics.json` | `data/schematics.lock` |
| `Document::BannerDesigner` | `data/banner-designer.json` | `data/banner-designer.lock` |
| `Document::RecipeGenerator` | `data/recipe-generator.json` | `data/recipe-generator.lock` |
| `Document::PartialDownloads` | `<cache>/partial-downloads.json` | `partial-downloads.lock` beside it |
| `DirectoryDocument::Profile` | `.axlprofile` in the instance directory | `.profile-lock-*` beside the instance |
| `DirectoryDocument::RuntimeReceipt` | `.axlauncher-complete` in the runtime directory | `.axlauncher-install.lock` beside it |
| `InstanceArt::Icon` | `AXLauncher/icon.png` in the instance; `AXLauncher/pack-icon.png` in a pack | none |
| `InstanceArt::Cover` | `AXLauncher/cover.png` in the instance; `AXLauncher/pack-cover.png` in a pack | none |

### Data directory adoption

Close older builds before switching. Under the destination and previous
writer locks, Storage moves each Lab history and the Recipe Generator project
from `settings/` to `data/` on first read or save. The atomic rename cannot
replace a destination. Account storage
uses the same rule within the user home. It moves the pre-v5 backup and
recovery journal before the main account file so an interrupted move can
resume. A conflicting companion stops adoption. An existing primary file
in `data/` wins and leaves the previous file untouched. Never use a foreign
workspace as the active account home. The settings, Java and locations
files remain under `settings/`.

### Launcher preferences

Both layers use plain JSON objects. A missing key inherits its value. For
example, a handwritten `{"theme":"light","navigation":{"position":"left"}}`
in `config.json` and a GUI patch `{"navigation":{"show_labels":false}}` in
`settings.json` select the light theme and a left rail without labels.
Choosing the inherited value removes the local key. Arrays, memory choices
and the Home server map are individual values. An explicit JSON `null` for
`download_speed_limit` requests unlimited speed even with a configured limit.

State reads both layers on each locked update and never writes the handwritten
file. Commands name the edited fields so a stale client cannot restore older
siblings. Reselecting the inherited value clears an invalid local override for
that field. The accent reset explicitly targets both color and tint.
Top-level `schema`, `$schema` and `schema_version` are retired metadata and
are removed on the next local write. Other unknown keys and invalid values
survive unrelated edits. For a new
preference register the field in `settings_data.rs`. For a rename or
format change, extend `normalize_keys` with an idempotent transformation that
prefers an existing destination key. Test repeat reads and interrupted writes.
Older wrapped settings are unpacked in memory. Values matching historical
generated defaults inherit again, since the old format recorded no intent.
The first successful edit atomically persists the patch. Older launchers
that require the wrapper cannot read this new file.

## Managed file variants

`ManagedFile` resolves a fixed path relative to the directory owned by the
workflow. Instance and world variants are relative to the instance or world
folder; Minecraft variants are relative to the root of a native Minecraft tree.

| Variant | Relative path | Notes |
| --- | --- | --- |
| `ManagedFile::PartialDownload` | `<destination>.axl-part` | beside the destination |
| `ManagedFile::PartialDownloadJournal` | `<destination>.axl-part.json` | beside the destination |
| `ManagedFile::SettingsQuarantine` | `settings.json.invalid` or `settings.json.invalid.<n>` | in the settings directory |
| `ManagedFile::InstanceContentCache` | `.axlcache` | instance directory |
| `ManagedFile::InstanceContentStaging` | `.axl-staging` | instance directory |
| `ManagedFile::InstancePackLock` | `.axlpack` | workspace profile |
| `ManagedFile::InstancePackBackup` | `.axl-pack-backup` | upgraded instance |
| `ManagedFile::ContentChangeJournal` | `changes.json` | content root |
| `ManagedFile::InstanceRuntime` | `.axl-runtime` | portable instance tree |
| `ManagedFile::StagedInstance` | `instance` | inside a staging directory |
| `ManagedFile::MinecraftPrivate` | `AXLauncher` | native Minecraft tree |
| `ManagedFile::MinecraftInstallLock` | `AXLauncher/install.lock` | native Minecraft tree |
| `ManagedFile::MinecraftLocks` | `AXLauncher/locks` | native Minecraft tree |
| `ManagedFile::MinecraftStaging` | `AXLauncher/staging` | native Minecraft tree |
| `ManagedFile::MinecraftStagedFolder` | `AXLauncher/staging/instance/<name>` | native Minecraft tree |
| `ManagedFile::MinecraftStagedVersion` | `AXLauncher/staging/instance/<name>/<name>.json` | native Minecraft tree |
| `ManagedFile::MinecraftStagedClient` | `AXLauncher/staging/instance/<name>/<name>.jar` | native Minecraft tree |
| `ManagedFile::MinecraftStagedInputs` | `AXLauncher/staging/inputs` | native Minecraft tree |
| `ManagedFile::MinecraftUpgradePayload` | `pack-payload` | private native version stage |
| `ManagedFile::MinecraftVanillaInput` | `AXLauncher/staging/inputs/vanilla.json` | native Minecraft tree |
| `ManagedFile::MinecraftLoaderVersion` | `AXLauncher/staging/inputs/loader.json` | native Minecraft tree, assembled loader version awaiting publication |
| `ManagedFile::MinecraftInstanceSettings` | `AXLauncher/instance.json` | native Minecraft tree |
| `ManagedFile::MinecraftPackLock` | `AXLauncher/pack-lock.json` | isolated Minecraft version |
| `ManagedFile::MinecraftProcessorIncomplete` | `AXLauncher/processors-incomplete` | native Minecraft tree |
| `ManagedFile::MinecraftContentCache` | `AXLauncher/content-cache` | native Minecraft tree |
| `ManagedFile::MinecraftContentStaging` | `AXLauncher/content-staging` | native Minecraft tree |
| `ManagedFile::ReplacedContent` | `<old name>.axl-old` | beside the old mod |
| `ManagedFile::ContentIconIndex` | `<digest>` | in the index-specific `content-icon` directory |
| `ManagedFile::ContentIcon` | `<digest>.<extension>` | in the index-specific `content-icon` directory |
| `ManagedFile::InstanceOptions` | `options.txt` | instance directory |
| `ManagedFile::WorldLevelData` | `level.dat` | world folder |
| `ManagedFile::WorldGenSettings` | `data/minecraft/world_gen_settings.dat` | world folder |
| `ManagedFile::InstanceCrashReports` | `crash-reports` | instance directory |
| `ManagedFile::InstanceLatestLog` | `logs/latest.log` | instance directory |
| `ManagedFile::InstanceDebugLog` | `logs/debug.log` | instance directory |
| `ManagedFile::JvmFatalErrorLog` | `hs_err_pid<pid>.log` | instance directory |
| `ManagedFile::InstanceMods` | `mods` | instance directory |
| `ManagedFile::InstanceResourcePacks` | `resourcepacks` | instance directory |
| `ManagedFile::OfflineSkinPack` | `resourcepacks/Axolotl-Offline-Skin.zip` | instance directory |
| `ManagedFile::InstanceShaderPacks` | `shaderpacks` | instance directory |
| `ManagedFile::InstanceScreenshots` | `screenshots` | instance directory |
| `ManagedFile::InstanceLogs` | `logs` | instance directory |
| `ManagedFile::InstanceSaves` | `saves` | instance directory |
| `ManagedFile::InstanceServers` | `servers.dat` | instance directory |
| `ManagedFile::WorldSession` | `session.lock` | world folder |
| `ManagedFile::WorldDataPacks` | `datapacks` | world folder |
| `ManagedFile::WorldMarker` | `level.dat` | world folder marker |
| `ManagedFile::WorldIcon` | `icon.png` | world folder |
| `ManagedFile::ContentNamesSource` | `data/names.sqlite3` | content-names directory |
| `ManagedFile::ContentNamesArchive` | `content-names.sqlite3.xz` | content-names directory |
| `ManagedFile::AiServerManifest` | `manifest.json` | `<cache>/ai-server` |
| `ManagedFile::AiServerIndex` | `index-<digest>.json` | `<cache>/ai-server` |
| `ManagedFile::AiServerProvider` | `providers/<id>-<digest>.json` | `<cache>/ai-server` |
| `ManagedFile::AiServerProviders` | `providers` | `<cache>/ai-server` |
| `ManagedFile::AiServerLock` | `cache.lock` | `<cache>/ai-server` |
| `ManagedFile::DownloadBatchOutput` | `<line>.bin` | download batch output directory |
| `ManagedFile::RuntimeStaging` | `.axlauncher-staging` | runtime directory |
| `ManagedFile::RuntimePackedObject` | `.axlauncher-staging/<name>.lzma` | runtime directory |

Every variant of `DataPath`, `ManagedFile`, `Document`, `DirectoryDocument` and
`InstanceArt` must appear in this document. `tests/tests/policy/path_inventory.rs`
reads these enums from the storage layout sources and fails when a variant is
missing.

## Partial downloads

Storage resolves both siblings and preallocates the file under an exclusive lock.
Use `ResumableStage` for [resumable downloads](downloads.md#resuming-a-file).
Only Storage constructs the suffixes. The document lock serializes registry
changes across jobs and processes. Commit and discard remove the entry.
Dropping the stage releases its lock and leaves the data available for reuse.

After the Storage startup stage, Core calls `sweep_partial_downloads`. The sweep
prunes missing entries, skips locked files, removes files older than seven days
and evicts the oldest remaining unlocked files until at most 4 GiB remain or
only locked files are left. Removing an abandoned modpack staging directory
also removes its partial files. The next sweep prunes their entries.

## Layout and filesystem operations

- Use `DataDir::game()` for the shared Minecraft tree, including the cache
  location used by both installation and native extraction. Use
  `ManagedFile::InstanceRuntime` for a portable instance tree. Pass that path
  to `GameDir::new()` with `GameLayout::Axolotl`, which keeps archives in its
  Maven tree. Use `GameLayout::Minecraft` and the launcher cache for a
  registered Minecraft tree. Use `GameDir::natives()` for extraction paths.
- Resolve physical Minecraft registration paths through
  `storage::canonical_game_path`. Where Windows can represent the path in
  ordinary drive-letter form, use that form for game and installer classpaths.
- Use `GameDir::version_path` and `GameDir::asset_path` for version and index
  locations. Pass a `GameDir` to the version reader so it resolves both the
  requested document and its ancestors in the same tree. Use
  `AssetPath::Resources` with the game's working directory for flat resources.
- Use `GameDir::native_classifier_archive()` for archives selected from the
  manifest's `downloads.classifiers` map. In a shared tree, a classifier
  with a usable SHA-1 lives only in the cache. Trees without a shared cache
  and classifiers without a usable hash use the manifest's Maven path.
  Do not look for a copy in another location.
- Use `Document` for writer coordination and paths of transactional documents,
  and `ManagedFile` for other fixed file locations. Its Minecraft variants name
  launcher-private paths in native Minecraft trees. Acquire game-tree and
  native extraction locks through `GameDir::lock`, never by opening a lock
  file at the call site. `Document::Profile` stores a separate lock for each
  instance directory in a `.profile-lock-*` file beside the instance. Keep
  lock files in place so concurrent writers to a restored instance acquire the
  same lock.
- Use `ManagedFile::RuntimePackedObject` for a packed Java runtime object.
  It is keyed by its destination inside the component’s `RuntimeStaging`
  directory. Keep the storage-owned runtime lock through placement and any
  relayed writes still settling.
- Use `ContentWriterLock` for content writes. In a Minecraft root the lock
  lives under the root's `AXLauncher/locks/` and is keyed by the physical game
  directory. The launch holds shared game-use access for the same directory
  until the child exits. A moved version folder carries no open lock file.
- Use `GameAccess::WriteInstanceSettings` for native sidecar read-modify-write
  operations. The lock remains in the registered root's `AXLauncher/locks/`
  directory when a version folder moves.
- Create disposable scratch space through storage. Keep atomic writes,
  download staging, and profile publication beside the destination when they
  rely on a rename. The application scratch root is not a substitute for
  same-filesystem staging.
- Extract bundled worker libraries into `DataDir::scratch(ScratchSpace::Worker)` and use
  `WorkerLibrary::path` for their filenames. Native libraries require
  executable mappings; the worker cache is independent of the temporary
  location, which may use `noexec`. Report a load failure if the cache itself
  disallows those mappings. Retain the scratch handle until the process has
  exited and the operating system has released the library.
- A user-selected file and a validated path supplied by a manifest, Maven
  coordinate, or archive are inputs, not launcher defaults. Their readers
  retain responsibility for validation. Fixed paths in a JDK, Minecraft
  save, or external archive remain part of that format; they are not
  independently configurable launcher directories.
- File logging keeps flat daily files inside one-level functional module
  directories below `DataPath::Logs`, for example
  `logs/network/main-2026-12-01.log`. The observability crate receives that
  root as a path and opens it through retained capability handles; it does not
  resolve launcher directories itself. The desktop passes its resolved root and
  worker kind to a spawned worker as `AXLAUNCHER_LOG_ROOT` and
  `AXLAUNCHER_LOG_KIND`; the worker library uses that handoff instead of
  resolving `DataPath::Logs` independently.

## Enforcement

`cargo nextest run --locked -p axlauncher_policy_tests` checks production Rust
under `backend/`, `frontend/`, the platform shells in `host/`, `shared/`, and
`tools/`, including target-gated code and build
scripts. It rejects directory discovery outside storage and hard-coded local
paths in common construction and filesystem calls. The crate-boundary test
also restricts directory-discovery dependencies to storage. These checks run
in the workspace CI test matrix. Fixtures in `tests/` may use literal paths.

Keep exceptions local to a source file, function, and literal, and explain
why the path cannot use a storage API. The current exceptions cover JDK and
Minecraft save formats, the application secret resolver's launch-directory
`.env*`, and filenames private to the standalone converter's scratch directory.
The check is not a dataflow analyzer; review indirect path assembly against
the same contract.

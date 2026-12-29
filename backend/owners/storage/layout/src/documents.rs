//! Managed document locations and the writer locks that protect them.

use std::fs::File;
use std::path::{Path, PathBuf};

use crate::file_lock::{self, LockError, Mode};
use crate::minecraft;

/// A launcher document with a separately locked read-modify-write operation.
#[derive(Clone, Copy)]
pub enum Document {
    Settings,
    Locations,
    JavaCatalog,
    SeedMap,
    Schematics,
    RecipeGenerator,
    PartialDownloads,
}

impl Document {
    pub(crate) fn path(self, directory: &Path) -> PathBuf {
        directory.join(self.stem()).with_extension("json")
    }

    pub(crate) fn lock(self, directory: &Path) -> Result<File, LockError> {
        let path = directory.join(self.stem()).with_extension("lock");
        file_lock::with_parents(&path, Mode::WaitExclusive)
    }

    fn stem(self) -> &'static str {
        match self {
            Self::Settings => "settings",
            Self::Locations => "locations",
            Self::JavaCatalog => "javas",
            Self::SeedMap => "seed-map",
            Self::Schematics => "schematics",
            Self::RecipeGenerator => "recipe-generator",
            Self::PartialDownloads => "partial-downloads",
        }
    }
}

/// A document that belongs to a particular instance or runtime directory.
#[derive(Clone, Copy)]
pub enum DirectoryDocument {
    Profile,
    RuntimeReceipt,
}

impl DirectoryDocument {
    /// A profile cache writer can leave a busy instance without waiting for its lock.
    pub fn try_lock_profile(directory: &Path) -> Result<File, LockError> {
        file_lock::profile(directory, Mode::TryExclusive)
    }

    pub fn path(self, directory: &Path) -> PathBuf {
        directory.join(match self {
            Self::Profile => ".axlprofile",
            Self::RuntimeReceipt => ".axlauncher-complete",
        })
    }

    /// Serializes writers. Runtime installers use a nonblocking lock.
    pub fn lock(self, directory: &Path) -> Result<File, LockError> {
        match self {
            // Windows cannot move a directory while its lock file is open inside it.
            Self::Profile => file_lock::profile(directory, Mode::WaitExclusive),
            Self::RuntimeReceipt => file_lock::with_parents(
                &directory.join(".axlauncher-install.lock"),
                Mode::TryExclusive,
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum InstanceArt {
    Icon,
    Cover,
}

impl InstanceArt {
    pub fn relative_path(self) -> PathBuf {
        self.path(Path::new(""))
    }

    pub fn pack_relative_path(self) -> PathBuf {
        self.pack_path(Path::new(""))
    }

    pub fn path(self, directory: &Path) -> PathBuf {
        let name = match self {
            Self::Icon => "icon.png",
            Self::Cover => "cover.png",
        };
        minecraft::private_path(directory, name)
    }

    pub fn pack_path(self, directory: &Path) -> PathBuf {
        let name = match self {
            Self::Icon => "pack-icon.png",
            Self::Cover => "pack-cover.png",
        };
        minecraft::private_path(directory, name)
    }
}

/// A fixed launcher location relative to the directory owned by a workflow.
#[derive(Clone, Copy)]
pub enum ManagedFile<'name> {
    PartialDownload(&'name std::ffi::OsStr),
    PartialDownloadJournal(&'name std::ffi::OsStr),
    SettingsQuarantine(usize),
    InstanceContentCache,
    InstanceContentStaging,
    InstancePackLock,
    InstancePackBackup,
    ContentChangeJournal,
    InstanceRuntime,
    StagedInstance,
    MinecraftPrivate,
    MinecraftInstallLock,
    MinecraftLocks,
    MinecraftStaging,
    MinecraftStagedFolder(&'name str),
    MinecraftStagedVersion(&'name str),
    MinecraftStagedClient(&'name str),
    MinecraftStagedInputs,
    MinecraftUpgradePayload,
    MinecraftVanillaInput,
    MinecraftLoaderVersion,
    MinecraftInstanceSettings,
    MinecraftPackLock,
    MinecraftProcessorIncomplete,
    MinecraftContentCache,
    MinecraftContentStaging,
    ReplacedContent {
        file_name: &'name str,
    },
    ContentIconIndex {
        digest: &'name str,
    },
    ContentIcon {
        digest: &'name str,
        extension: &'name str,
    },
    InstanceOptions,
    /// A Java world's level.dat, relative to the world folder.
    WorldLevelData,
    /// Recent snapshots keep world generation settings beside level.dat.
    WorldGenSettings,
    InstanceCrashReports,
    InstanceLatestLog,
    InstanceDebugLog,
    JvmFatalErrorLog {
        pid: u32,
    },
    InstanceMods,
    InstanceResourcePacks,
    OfflineSkinPack,
    InstanceShaderPacks,
    InstanceScreenshots,
    InstanceLogs,
    InstanceSaves,
    InstanceServers,
    WorldSession,
    WorldDataPacks,
    WorldMarker,
    WorldIcon,
    ContentNamesSource,
    ContentNamesArchive,
    AiServerManifest,
    AiServerIndex(&'name str),
    AiServerProvider(&'name str, &'name str),
    AiServerProviders,
    AiServerLock,
    /// The verified names database identity, beside the database itself.
    DownloadBatchOutput(usize),
    RuntimeStaging,
    RuntimePackedObject(&'name str),
}

impl ManagedFile<'_> {
    /// Resolves the managed location relative to its owning directory.
    pub fn relative_path(self) -> PathBuf {
        self.path(Path::new(""))
    }

    // no-trace: pure managed-file path projection.
    pub fn path(self, directory: &Path) -> PathBuf {
        match self {
            Self::PartialDownload(name) => partial_path(directory, name, false),
            Self::PartialDownloadJournal(name) => partial_path(directory, name, true),
            Self::SettingsQuarantine(index) => quarantined_settings(directory, index),
            Self::InstanceContentCache => directory.join(".axlcache"),
            Self::InstanceContentStaging => directory.join(".axl-staging"),
            Self::InstancePackLock => directory.join(".axlpack"),
            Self::InstancePackBackup => directory.join(".axl-pack-backup"),
            Self::ContentChangeJournal => directory.join("changes.json"),
            Self::InstanceRuntime => directory.join(".axl-runtime"),
            Self::StagedInstance => directory.join(crate::instance_paths::STAGED_INSTANCE),
            Self::MinecraftPrivate => directory.join(minecraft::MINECRAFT_PRIVATE_DIRECTORY),
            Self::MinecraftInstallLock => minecraft::private_path(directory, "install.lock"),
            Self::MinecraftLocks => minecraft::locks(directory),
            Self::MinecraftStaging => minecraft::staging(directory),
            Self::MinecraftStagedFolder(name) => minecraft::staged_folder(directory, name),
            Self::MinecraftStagedVersion(name) => minecraft::staged_file(directory, name, "json"),
            Self::MinecraftStagedClient(name) => minecraft::staged_file(directory, name, "jar"),
            Self::MinecraftStagedInputs => minecraft::inputs(directory),
            Self::MinecraftUpgradePayload => directory.join("pack-payload"),
            Self::MinecraftVanillaInput => minecraft::inputs(directory).join("vanilla.json"),
            Self::MinecraftLoaderVersion => minecraft::inputs(directory).join("loader.json"),
            Self::MinecraftInstanceSettings => minecraft::private_path(directory, "instance.json"),
            Self::MinecraftPackLock => minecraft::private_path(directory, "pack-lock.json"),
            Self::MinecraftProcessorIncomplete => incomplete_processors_path(directory),
            Self::MinecraftContentCache => minecraft::private_path(directory, "content-cache"),
            Self::MinecraftContentStaging => minecraft::private_path(directory, "content-staging"),
            Self::ReplacedContent { file_name } => directory.join(format!("{file_name}.axl-old")),
            Self::ContentIconIndex { digest } => directory.join(digest),
            Self::ContentIcon { digest, extension } => icon_file(directory, digest, extension),
            Self::InstanceOptions => directory.join("options.txt"),
            Self::WorldLevelData | Self::WorldMarker => directory.join("level.dat"),
            Self::WorldIcon => directory.join("icon.png"),
            Self::WorldGenSettings => directory.join("data/minecraft/world_gen_settings.dat"),
            Self::InstanceCrashReports => directory.join("crash-reports"),
            Self::InstanceLatestLog => directory.join("logs/latest.log"),
            Self::InstanceDebugLog => directory.join("logs/debug.log"),
            Self::JvmFatalErrorLog { pid } => directory.join(format!("hs_err_pid{pid}.log")),
            Self::InstanceMods => directory.join("mods"),
            Self::InstanceResourcePacks => directory.join("resourcepacks"),
            Self::OfflineSkinPack => offline_skin_pack(directory),
            Self::InstanceShaderPacks => directory.join("shaderpacks"),
            Self::InstanceScreenshots => directory.join("screenshots"),
            Self::InstanceLogs => directory.join("logs"),
            Self::InstanceServers => directory.join("servers.dat"),
            Self::WorldSession => directory.join("session.lock"),
            Self::InstanceSaves => directory.join("saves"),
            Self::WorldDataPacks => directory.join("datapacks"),
            Self::ContentNamesSource => directory.join("data/names.sqlite3"),
            Self::ContentNamesArchive => directory.join("content-names.sqlite3.xz"),
            Self::RuntimeStaging => directory.join(".axlauncher-staging"),
            Self::RuntimePackedObject(name) => packed_object(directory, name),
            Self::DownloadBatchOutput(line) => directory.join(format!("{line}.bin")),
            Self::AiServerManifest => directory.join("manifest.json"),
            Self::AiServerIndex(digest) => directory.join(format!("index-{digest}.json")),
            Self::AiServerProvider(id, digest) => ai_provider_path(directory, id, digest),
            Self::AiServerProviders => directory.join("providers"),
            Self::AiServerLock => directory.join("cache.lock"),
        }
    }
}

fn partial_path(directory: &Path, name: &std::ffi::OsStr, journal: bool) -> PathBuf {
    let mut leaf = name.to_os_string();
    leaf.push(if journal {
        ".axl-part.json"
    } else {
        ".axl-part"
    });
    directory.join(leaf)
}

fn quarantined_settings(directory: &Path, index: usize) -> PathBuf {
    match index {
        0 => directory.join("settings.json.invalid"),
        _ => directory.join(format!("settings.json.invalid.{index}")),
    }
}

fn offline_skin_pack(directory: &Path) -> PathBuf {
    ManagedFile::InstanceResourcePacks
        .path(directory)
        .join("Axolotl-Offline-Skin.zip")
}

fn incomplete_processors_path(directory: &Path) -> PathBuf {
    minecraft::private_path(directory, "processors-incomplete")
}

fn icon_file(directory: &Path, digest: &str, extension: &str) -> PathBuf {
    directory.join(format!("{digest}.{extension}"))
}

fn ai_provider_path(directory: &Path, id: &str, digest: &str) -> PathBuf {
    directory
        .join("providers")
        .join(format!("{id}-{digest}.json"))
}

fn packed_object(directory: &Path, name: &str) -> PathBuf {
    ManagedFile::RuntimeStaging
        .path(directory)
        .join(format!("{name}.lzma"))
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/storage/layout/src/documents.rs"]
mod tests;

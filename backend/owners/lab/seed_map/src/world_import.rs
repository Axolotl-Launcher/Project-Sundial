// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Reads the seed and game version from a user-selected Java world folder.

use super::{
    VERSIONS,
    data_packs::{self, DataPacks, PackResult, SavedGenerator, invalid_input},
    query::{Query, QueryError},
};
use axlauncher_attributes::compat;
use axlauncher_storage::{DataDir, ManagedFile};
use flate2::read::{GzDecoder, ZlibDecoder};
use serde::{Deserialize, de::DeserializeOwned};
use std::{
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::Arc,
};

const MAX_METADATA_BYTES: u64 = 16 * 1024 * 1024;

/// What a world folder tells the seed map.
#[derive(Debug, PartialEq, Eq)]
pub struct ImportedWorld {
    pub name: String,
    pub seed: i64,
    /// A version label from [`super::versions`], when the world's version is known.
    pub version: Option<&'static str>,
    pub large_biomes: bool,
    enabled: Vec<String>,
    generator: SavedGenerator,
}

/// Earliest data version for each supported generator preset, newest first.
const DATA_VERSIONS: &[(i32, &str)] = &[
    (5136, "26.4"),
    (5023, "26.3"),
    (4903, "26.2"),
    (4790, "26.1.2"),
    (4786, "26.1"),
    (4671, "1.21.11"),
    (4554, "1.21.9"),
    (4435, "1.21.6"),
    (4325, "1.21.5"),
    (4189, "1.21.4"),
    (4080, "1.21.3"),
    (3953, "1.21.1"),
    (3837, "1.20.6"),
    (3463, "1.20"),
    (3337, "1.19.4"),
    (3105, "1.19.2"),
    (2975, "1.18.2"),
    (2860, "1.18"),
    (2724, "1.17.1"),
    (2566, "1.16.5"),
    (2225, "1.15.2"),
    (1952, "1.14.4"),
    (1519, "1.13.2"),
    (1139, "1.12.2"),
    (921, "1.11.2"),
    (512, "1.10.2"),
    (169, "1.9.4"),
];

#[derive(Deserialize)]
struct Level {
    #[serde(rename = "Data")]
    data: LevelData,
}

#[derive(Deserialize)]
struct LevelData {
    #[serde(rename = "LevelName")]
    name: Option<String>,
    #[serde(rename = "DataVersion")]
    data_version: Option<i32>,
    #[serde(rename = "DataPacks")]
    packs: Option<PackConfig>,
    #[serde(rename = "Version")]
    version: Option<VersionTag>,
    /// Java 1.16 and later.
    #[serde(rename = "WorldGenSettings")]
    settings: Option<Seeded>,
    /// Java 1.15 and earlier.
    #[serde(rename = "RandomSeed")]
    random_seed: Option<i64>,
    #[serde(rename = "generatorName")]
    generator_name: Option<String>,
}

#[derive(Deserialize)]
struct VersionTag {
    #[serde(rename = "Name")]
    name: Option<String>,
}

#[derive(Deserialize)]
struct PackConfig {
    #[serde(rename = "Enabled", default)]
    enabled: Vec<String>,
}

#[derive(Deserialize, Default)]
struct Seeded {
    seed: Option<i64>,
    dimensions: Option<serde_json::Value>,
}

impl Seeded {
    fn overworld_generator(&self) -> Option<&serde_json::Value> {
        self.dimensions
            .as_ref()?
            .get("minecraft:overworld")?
            .get("generator")
    }
}

#[derive(Deserialize)]
struct SplitSettings {
    data: Seeded,
}

fn read_metadata(input: impl Read, limit: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    input.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "World metadata exceeds the size limit",
        ));
    }
    Ok(bytes)
}

fn decompress(raw: &[u8], limit: u64) -> io::Result<Vec<u8>> {
    match raw {
        [0x1f, 0x8b, ..] => read_metadata(GzDecoder::new(raw), limit),
        [0x78, ..] => read_metadata(ZlibDecoder::new(raw), limit),
        _ => read_metadata(raw, limit),
    }
}

fn read_nbt<T: DeserializeOwned>(path: &Path) -> io::Result<T> {
    decode_metadata(File::open(path)?)
}

fn decode_metadata<T: DeserializeOwned>(file: File) -> io::Result<T> {
    let raw = read_metadata(file, MAX_METADATA_BYTES)?;
    let bytes = decompress(&raw, MAX_METADATA_BYTES)?;
    fastnbt::from_bytes(&bytes).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

#[compat(
    reason = "Java through 1.15 uses RandomSeed and generatorName, then 1.16 and 1.17 use biome_source.large_biomes",
    remove_when = "World import support for versions before Java 1.18 is removed"
)]
fn legacy_settings(data: &LevelData) -> (Option<i64>, bool) {
    let large = match data.settings.as_ref().and_then(Seeded::overworld_generator) {
        Some(generator) => {
            let flag = &generator["biome_source"]["large_biomes"];
            flag.as_bool() == Some(true) || flag.as_i64() == Some(1)
        }
        None => data
            .generator_name
            .as_deref()
            .is_some_and(|name| name.eq_ignore_ascii_case("largeBiomes")),
    };
    (data.random_seed, large)
}

/// Recent snapshots move world generation settings into their own file.
fn split_settings(world: &Path) -> io::Result<Option<Seeded>> {
    match read_nbt::<SplitSettings>(&ManagedFile::WorldGenSettings.path(world)) {
        Ok(settings) => Ok(Some(settings.data)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn version_of(data: &LevelData) -> Option<&'static str> {
    let named = data
        .version
        .as_ref()
        .and_then(|version| version.name.as_deref())
        .and_then(|name| VERSIONS.iter().find(|(label, _)| *label == name.trim()))
        .map(|&(label, _)| label);
    let by_data_version = || {
        let number = data.data_version?;
        DATA_VERSIONS
            .iter()
            .find(|(minimum, _)| number >= *minimum)
            .map(|&(_, label)| label)
    };
    named.or_else(by_data_version)
}

/// Blocking read of `level.dat`; call from a background task.
pub fn read_world(folder: &Path) -> io::Result<ImportedWorld> {
    let query = Query::start("seed_map.read_world");
    query.record_outcome(read_world_metadata(folder), |_| QueryError::InvalidInput)
}

fn read_world_metadata(folder: &Path) -> io::Result<ImportedWorld> {
    let Level { mut data } = read_nbt(&ManagedFile::WorldLevelData.path(folder))?;
    let (old_seed, old_large_biomes) = legacy_settings(&data);
    let mut settings = data.settings.take().unwrap_or_default();
    if settings.seed.is_none() && old_seed.is_none() {
        settings = split_settings(folder)?.unwrap_or_default();
    }
    let seed = settings
        .seed
        .or(old_seed)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "The world has no seed"))?;
    let large_biomes = old_large_biomes
        || matches!(
            settings
                .overworld_generator()
                .and_then(|g| g["settings"].as_str()),
            Some("minecraft:large_biomes" | "large_biomes")
        );
    let name = data
        .name
        .clone()
        .or_else(|| folder.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default();
    Ok(ImportedWorld {
        name,
        seed,
        version: version_of(&data),
        large_biomes,
        enabled: data.packs.map(|p| p.enabled).unwrap_or_default(),
        generator: SavedGenerator {
            data_version: data.data_version,
            dimensions: settings.dimensions,
        },
    })
}

fn enabled_paths(folder: &Path, enabled: &[String]) -> io::Result<Vec<PathBuf>> {
    let dir = ManagedFile::WorldDataPacks.path(folder);
    let mut paths = Vec::new();
    for entry in enabled {
        let Some(name) = entry.strip_prefix("file/") else {
            continue;
        };
        if name.is_empty()
            || name.contains(['/', '\\', ':', '\0'])
            || matches!(name, "." | "..")
            || dir.is_symlink()
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Unsafe world data pack path",
            ));
        }
        paths.push(dir.join(name));
    }
    Ok(paths)
}

impl ImportedWorld {
    /// Honor the saved file order. Disabled or merely installed packs are ignored.
    pub async fn data_packs(
        &self,
        root: &DataDir,
        folder: &Path,
    ) -> Result<Option<Arc<DataPacks>>, String> {
        let query = Query::start("seed_map.data_packs");
        let result = self.load_enabled(root, folder, &query).await;
        query
            .record_outcome(result, |(kind, _)| *kind)
            .map_err(|(_, message)| message)
    }

    async fn load_enabled(
        &self,
        root: &DataDir,
        folder: &Path,
        query: &Query,
    ) -> PackResult<Option<Arc<DataPacks>>> {
        let paths = enabled_paths(folder, &self.enabled).map_err(invalid_input)?;
        if paths.is_empty() && self.generator.dimensions.is_none() {
            return Ok(None);
        }
        let version = self
            .version
            .ok_or_else(|| invalid_input("Cannot resolve the data pack version of this world"))?;
        if super::version_code(version).is_some_and(|code| code < 11800) {
            return Ok(None);
        }
        data_packs::load_with_generator(
            root,
            &paths,
            version,
            self.large_biomes,
            self.generator.clone(),
            query,
        )
        .await
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/seed_map/src/world_import.rs"]
mod tests;

#[derive(Deserialize)]
struct Save {
    #[serde(rename = "Data")]
    data: WorldSummary,
}

#[derive(Deserialize, Debug)]
pub struct WorldSummary {
    #[serde(rename = "LevelName", default)]
    pub name: String,
    #[serde(rename = "GameType")]
    pub mode: Option<i32>,
    #[serde(rename = "LastPlayed")]
    pub last_played: Option<i64>,
    #[serde(rename = "DayTime")]
    pub ticks: Option<i64>,
    #[serde(default)]
    pub hardcore: bool,
}

pub fn summary(file: File) -> io::Result<WorldSummary> {
    Ok(decode_metadata::<Save>(file)?.data)
}

#[derive(Deserialize)]
struct ServerList {
    servers: Vec<SavedServer>,
}
#[derive(Deserialize)]
pub struct SavedServer {
    pub name: String,
    pub ip: String,
}
pub fn saved_servers(file: File) -> io::Result<Vec<SavedServer>> {
    Ok(decode_metadata::<ServerList>(file)?.servers)
}

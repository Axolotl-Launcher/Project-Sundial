// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::{GameDir, open_selected_file};

const MAX_CONFIG_BYTES: u64 = 1_048_576;
const MAX_GAME_ROOTS: usize = 64;

#[derive(Clone, Copy)]
pub enum Launcher {
    Pcl,
    Hmcl,
    Other,
}

// no-trace: the drop inspection span covers this local lookup and omits private paths.
pub fn candidates(directory: &Path, launcher: Launcher) -> BTreeSet<PathBuf> {
    let mut roots = Roots {
        directory,
        paths: BTreeSet::from([GameDir::launcher_root(directory)]),
    };
    match launcher {
        Launcher::Pcl => roots.pcl(),
        Launcher::Hmcl => roots.hmcl(),
        Launcher::Other => (),
    }
    roots.paths
}

struct Roots<'a> {
    directory: &'a Path,
    paths: BTreeSet<PathBuf>,
}

impl Roots<'_> {
    fn push(&mut self, raw: &str) {
        let name = raw.trim();
        if name.is_empty() || self.paths.len() >= MAX_GAME_ROOTS || name.contains('\0') {
            return;
        }
        let path = Path::new(name);
        #[cfg(windows)]
        if !local_path(path) {
            return;
        }
        self.paths.insert(self.directory.join(path));
    }

    fn pcl(&mut self) {
        for file in ["PCL/Setup.ini", "Setup.ini"] {
            self.pcl_file(file);
        }
        #[cfg(windows)]
        if let Ok(paths) = windows_registry::CURRENT_USER
            .open(r"Software\PCL")
            .and_then(|key| key.get_string("LaunchFolders"))
        {
            self.pcl_list(&paths);
        }
    }

    fn pcl_file(&mut self, file: &str) {
        let Some(text) = read_config(&self.directory.join(file)) else {
            return;
        };
        for line in text.lines() {
            self.pcl_setting(line);
        }
    }

    fn pcl_setting(&mut self, line: &str) {
        if let Some(path) = line.strip_prefix("LaunchFolderSelect:") {
            self.push(path);
        } else if let Some(paths) = line.strip_prefix("LaunchFolders:") {
            self.pcl_list(paths);
        }
    }

    fn pcl_list(&mut self, paths: &str) {
        for (_, path) in paths.split('|').filter_map(|entry| entry.split_once('>')) {
            self.push(path);
        }
    }

    fn hmcl(&mut self) {
        let local = self.directory.join(".hmcl/config/game-directories.json");
        if !self.hmcl_file(&local) {
            self.hmcl_profiles();
        }
        let folder = if cfg!(windows) { ".hmcl" } else { "hmcl" };
        if let Some(data) = dirs::data_dir() {
            let home = data.join(folder);
            self.hmcl_file(&home.join("config/user-game-directories.json"));
        }
    }

    fn hmcl_profiles(&mut self) {
        for file in ["hmcl.json", ".hmcl.json", ".hmcl/settings.json"] {
            self.hmcl_file(&self.directory.join(file));
        }
    }

    fn hmcl_file(&mut self, file: &Path) -> bool {
        let Some(text) = read_config(file) else {
            return false;
        };
        let Ok(config) = serde_json::from_str::<GameDirectories>(&text) else {
            return false;
        };
        let paths = config
            .directories
            .into_iter()
            .filter_map(|entry| entry.path);
        let profiles = config
            .configurations
            .into_values()
            .filter_map(|entry| entry.game_dir);
        for path in paths.chain(profiles) {
            self.push(&path);
        }
        true
    }
}

#[cfg(windows)]
fn local_path(path: &Path) -> bool {
    use std::path::{Component, Prefix};
    match path.components().next() {
        Some(Component::Prefix(prefix)) => {
            path.is_absolute() && matches!(prefix.kind(), Prefix::Disk(_))
        }
        _ => !path.has_root(),
    }
}

#[derive(Deserialize)]
struct GameDirectories {
    #[serde(default)]
    directories: Vec<GameDirectory>,
    #[serde(default)]
    configurations: BTreeMap<String, GameProfile>,
}

#[derive(Deserialize)]
struct GameDirectory {
    path: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GameProfile {
    game_dir: Option<String>,
}

fn read_config(path: &Path) -> Option<String> {
    let file = open_selected_file(path).ok()?;
    let mut text = String::new();
    let len = file
        .take(MAX_CONFIG_BYTES + 1)
        .read_to_string(&mut text)
        .ok()?;
    if len as u64 > MAX_CONFIG_BYTES {
        return None;
    }
    if text.starts_with('\u{feff}') {
        text.remove(0);
    }
    Some(text)
}

// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs;
use std::path::{Path, PathBuf};

use super::{Game, Profile, ProfileWriteError, save};

// no-trace: profile creation runs inside the caller operation span
pub fn create(instances: &Path, name: &str, mut game: Game) -> Result<PathBuf, ProfileWriteError> {
    game.minecraft = game.minecraft.trim().to_owned();
    let profile = Profile::new(name.trim(), Some(game));
    profile
        .validate()
        .map_err(|reason| ProfileWriteError::Invalid { reason })?;

    let directory = instances.join(profile.id());
    fs::create_dir_all(instances).map_err(|source| ProfileWriteError::Write {
        path: instances.to_path_buf(),
        source,
    })?;
    fs::create_dir(&directory).map_err(|source| ProfileWriteError::Write {
        path: directory.clone(),
        source,
    })?;
    if let Err(error) = save(&directory, &profile) {
        axlauncher_expected_discard::discard_expected(
            fs::remove_dir(&directory),
            axlauncher_expected_discard::DiscardReason::BestEffortCleanup,
        );
        return Err(error);
    }
    Ok(directory)
}

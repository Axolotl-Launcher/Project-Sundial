// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::{AtomicFile, DataDir, DataPath, is_real_directory};

const MAX_FACE_BYTES: u64 = 16 * 1024 * 1024;

/// Fixed slots keep at most one generation on disk. Verify the bytes passed
/// to the renderer against the executable, even when another version is open.
pub fn cached_fonts(
    data: &DataDir,
    digests: &[[u8; 32]],
    unpack: impl FnOnce() -> io::Result<Vec<Vec<u8>>>,
) -> io::Result<Vec<Vec<u8>>> {
    let dir = data.path(DataPath::Cache).join("fonts");
    match dir.symlink_metadata() {
        Ok(metadata) if is_real_directory(&metadata) => {}
        Ok(_) => {
            tracing::warn!(
                "The fonts entry in the launcher cache is not a real directory. Decoding UI fonts in memory"
            );
            return unpack();
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            tracing::warn!(%error, "cannot access the UI font cache");
            return unpack();
        }
    }
    let paths = (0..digests.len())
        .map(|i| dir.join(format!("{i}.ttf")))
        .collect::<Vec<_>>();
    let cached = paths
        .iter()
        .zip(digests)
        .map(|(path, digest)| read_face(path, digest))
        .collect::<io::Result<Vec<_>>>();
    match cached {
        Ok(faces) => return Ok(faces),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => tracing::debug!(%error, "rebuilding the UI font cache"),
    }

    let faces = unpack()?;
    for (path, face) in paths.iter().zip(&faces) {
        if let Err(error) = publish(path, face) {
            tracing::warn!(%error, "UI fonts are available in memory but could not be cached");
            break;
        }
    }
    Ok(faces)
}

fn read_face(path: &Path, digest: &[u8; 32]) -> io::Result<Vec<u8>> {
    let metadata = path.symlink_metadata()?;
    if !metadata.is_file() || metadata.len() > MAX_FACE_BYTES {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = vec![0; metadata.len() as usize];
    File::open(path)?.read_exact(&mut bytes)?;
    if Sha256::digest(&bytes).as_slice() != digest {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "cached font differs from the bundled face",
        ));
    }
    Ok(bytes)
}

fn publish(path: &Path, face: &[u8]) -> io::Result<()> {
    let mut staged = AtomicFile::new(path)?;
    staged.file().write_all(face)?;
    staged.commit(path)
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/storage/src/atomic_file/fonts.rs"]
mod tests;

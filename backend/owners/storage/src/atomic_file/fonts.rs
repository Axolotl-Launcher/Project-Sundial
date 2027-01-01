// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;

use cap_fs_ext::{DirExt, FollowSymlinks, MetadataExt, OpenOptionsFollowExt, OpenOptionsSyncExt};
use cap_std::fs::{Dir, File, OpenOptions};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{DataDir, DataPath, is_real_directory};

const MAX_FACE_BYTES: u64 = 16 * 1024 * 1024;
const READ_CHUNK_SIZE: usize = 64 * 1024;

pub type FontFaces<'a> = Box<dyn ExactSizeIterator<Item = io::Result<Vec<u8>>> + Send + 'a>;

pub fn cached_fonts<'a>(
    data: Option<&DataDir>,
    digests: &'a [[u8; 32]],
    unpack: impl Fn(&mut [&mut dyn Write]) -> io::Result<()> + Send + 'a,
) -> io::Result<FontFaces<'a>> {
    let mut cache = data.and_then(|data| match open_cache(data.path(DataPath::Cache)) {
        Ok(dir) => Some(dir),
        Err(error) => {
            tracing::warn!(kind = ?error.kind(), "UI font cache unavailable");
            None
        }
    });
    let mut source = match &cache {
        Some(dir) => match open_set(dir, digests.len()) {
            Ok(files) => files,
            Err(error) => restore(cache.take(), digests, &unpack, error)?,
        },
        None => in_memory(digests, &unpack)?,
    };
    let mut faces = digests
        .iter()
        .enumerate()
        .map(move |(slot, digest)| match source.read(slot, digest) {
            Ok(bytes) => Ok(bytes),
            Err(error) => {
                source = restore(cache.take(), digests, &unpack, error)?;
                match source.read(slot, digest) {
                    Ok(bytes) => return Ok(bytes),
                    Err(error) => {
                        tracing::warn!(kind = ?error.kind(), "UI font changed during publication")
                    }
                }
                source = in_memory(digests, &unpack)?;
                source.read(slot, digest)
            }
        })
        .peekable();
    faces.peek();
    Ok(Box::new(faces))
}

fn open_cache(root: &Path) -> io::Result<Dir> {
    let parent = root.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let name = root.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(parent)?;
    let parent = Dir::open_ambient_dir(parent, cap_std::ambient_authority())?;
    let cache = directory(&parent, Path::new(name))?;
    directory(&cache, Path::new("fonts"))
}

fn directory(parent: &Dir, name: &Path) -> io::Result<Dir> {
    let dir = match parent.open_dir_nofollow(name) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            match parent.create_dir(name) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
            parent.open_dir_nofollow(name)?
        }
        other => other?,
    };
    if !is_real_directory(&dir.try_clone()?.into_std_file().metadata()?) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(dir)
}

enum Source {
    Cached(Vec<fs::File>),
    Memory(Vec<Vec<u8>>),
}

impl Source {
    fn read(&mut self, slot: usize, digest: &[u8; 32]) -> io::Result<Vec<u8>> {
        match self {
            Self::Cached(files) => read_face(&mut files[slot], digest),
            Self::Memory(faces) => Ok(std::mem::take(&mut faces[slot])),
        }
    }
}

fn open_set(dir: &Dir, count: usize) -> io::Result<Source> {
    let files = (0..count)
        .map(|slot| open_face(dir, &format!("{slot}.ttf")))
        .collect::<io::Result<Vec<_>>>()?;
    Ok(Source::Cached(files))
}

fn open_face(dir: &Dir, name: &str) -> io::Result<fs::File> {
    let mut options = OpenOptions::new();
    options.read(true).nonblock(true).follow(FollowSymlinks::No);
    #[cfg(windows)]
    {
        use cap_std::fs::OpenOptionsExt;
        const SHARE_READ_DELETE: u32 = 0x1 | 0x4;
        options.share_mode(SHARE_READ_DELETE);
    }
    let file = dir.open_with(name, &options)?;
    let metadata = file.metadata()?;
    let file = file.into_std();
    if !metadata.is_file()
        || metadata.nlink() != 1
        || axlauncher_storage_layout::portable::is_reparse_point(&file.metadata()?)
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(file)
}

fn read_face(file: &mut fs::File, digest: &[u8; 32]) -> io::Result<Vec<u8>> {
    let len = file.metadata()?.len();
    if len == 0 || len > MAX_FACE_BYTES {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = vec![0; len as usize];
    let mut hash = Sha256::new();
    for chunk in bytes.chunks_mut(READ_CHUNK_SIZE) {
        file.read_exact(chunk)?;
        hash.update(&*chunk);
    }
    if hash.finalize().as_slice() != digest || file.metadata()?.len() != len {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}

fn restore(
    dir: Option<Dir>,
    digests: &[[u8; 32]],
    unpack: &impl Fn(&mut [&mut dyn Write]) -> io::Result<()>,
    error: io::Error,
) -> io::Result<Source> {
    if matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof
    ) && let Some(dir) = dir
    {
        match publish(&dir, digests, unpack) {
            Ok(files) => return Ok(files),
            Err(error) => tracing::warn!(kind = ?error.kind(), "UI font cache rebuild failed"),
        }
    }
    in_memory(digests, unpack)
}

fn in_memory(
    digests: &[[u8; 32]],
    unpack: &impl Fn(&mut [&mut dyn Write]) -> io::Result<()>,
) -> io::Result<Source> {
    let mut faces = vec![Vec::new(); digests.len()];
    write_faces(&mut faces, digests, unpack)?;
    Ok(Source::Memory(faces))
}

fn publish(
    dir: &Dir,
    digests: &[[u8; 32]],
    unpack: &impl Fn(&mut [&mut dyn Write]) -> io::Result<()>,
) -> io::Result<Source> {
    for slot in 0..digests.len() {
        match open_face(dir, &format!("{slot}.ttf")) {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    let mut staged = (0..digests.len())
        .map(|_| Staged::new(dir))
        .collect::<io::Result<Vec<_>>>()?;
    write_faces(&mut staged, digests, unpack)?;
    for (slot, file) in staged.into_iter().enumerate() {
        file.commit(&format!("{slot}.ttf"))?;
    }
    open_set(dir, digests.len())
}

struct Staged<'a> {
    dir: &'a Dir,
    name: String,
    file: Option<File>,
}

impl<'a> Staged<'a> {
    fn new(dir: &'a Dir) -> io::Result<Self> {
        let name = format!(".{}.tmp", Uuid::new_v4());
        let mut options = OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        {
            use cap_std::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = dir.open_with(&name, &options)?;
        Ok(Self {
            dir,
            name,
            file: Some(file),
        })
    }

    fn commit(mut self, destination: &str) -> io::Result<()> {
        self.file.take();
        self.dir.rename(&self.name, self.dir, destination)?;
        self.name.clear();
        Ok(())
    }
}

impl Drop for Staged<'_> {
    fn drop(&mut self) {
        self.file.take();
        if !self.name.is_empty()
            && let Err(error) = self.dir.remove_file(&self.name)
            && error.kind() != io::ErrorKind::NotFound
        {
            tracing::debug!(kind = ?error.kind(), "Failed to remove staged UI font");
        }
    }
}

impl Write for Staged<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.file
            .as_mut()
            .ok_or(io::ErrorKind::BrokenPipe)?
            .write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.file.as_mut().ok_or(io::ErrorKind::BrokenPipe)?.flush()
    }
}

struct CheckedWriter<'a> {
    output: &'a mut dyn Write,
    hash: Sha256,
    remaining: u64,
}

impl Write for CheckedWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() as u64 > self.remaining {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let count = self.output.write(bytes)?;
        self.remaining -= count as u64;
        self.hash.update(&bytes[..count]);
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.output.flush()
    }
}

fn write_faces(
    outputs: &mut [impl Write],
    digests: &[[u8; 32]],
    unpack: &impl Fn(&mut [&mut dyn Write]) -> io::Result<()>,
) -> io::Result<()> {
    let mut checked = outputs
        .iter_mut()
        .map(|output| CheckedWriter {
            output,
            hash: Sha256::new(),
            remaining: MAX_FACE_BYTES,
        })
        .collect::<Vec<_>>();
    let mut writers = checked
        .iter_mut()
        .map(|face| face as &mut dyn Write)
        .collect::<Vec<_>>();
    unpack(&mut writers)?;
    for (mut face, digest) in checked.into_iter().zip(digests) {
        face.flush()?;
        if face.remaining == MAX_FACE_BYTES || face.hash.finalize().as_slice() != digest {
            return Err(io::ErrorKind::InvalidData.into());
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/storage/src/atomic_file/fonts.rs"]
mod tests;

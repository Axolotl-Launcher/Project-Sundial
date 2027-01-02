// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{MAX_ARCHIVE_BYTES, PREVIEW_BYTES};
use std::io::{self, Read, Seek, SeekFrom};

pub(super) fn read(mut file: std::fs::File, compressed: bool) -> io::Result<String> {
    if compressed {
        return tail(flate2::read::GzDecoder::new(file));
    }
    let offset = file.metadata()?.len().saturating_sub(PREVIEW_BYTES as u64);
    file.seek(SeekFrom::Start(offset))?;
    tail(file.take(PREVIEW_BYTES as u64))
}

fn tail(reader: impl Read) -> io::Result<String> {
    let mut reader = reader.take(MAX_ARCHIVE_BYTES + 1);
    let mut chunk = [0u8; 8192];
    let mut bytes = std::collections::VecDeque::with_capacity(PREVIEW_BYTES);
    loop {
        let n = reader.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        if reader.limit() == 0 {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        bytes.drain(..(bytes.len() + n).saturating_sub(PREVIEW_BYTES));
        bytes.extend(chunk.iter().take(n));
    }
    Ok(String::from_utf8_lossy(bytes.make_contiguous()).into_owned())
}

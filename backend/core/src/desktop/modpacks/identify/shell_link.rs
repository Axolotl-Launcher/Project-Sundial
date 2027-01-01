// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::PathBuf;

const HAS_ID_LIST: u32 = 1;
const HAS_LINK_INFO: u32 = 2;
const FORCE_NO_LINK_INFO: u32 = 0x100;
const LOCAL_VOLUME: u32 = 1;

fn dword(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(offset..)?.first_chunk().copied()?,
    ))
}

fn path_part(info: &[u8], header: usize, field: usize, wide: bool) -> Option<String> {
    let offset = dword(info, field)? as usize;
    if offset < header {
        return None;
    }
    let bytes = info.get(offset..)?;
    if wide {
        let (pairs, _) = bytes.as_chunks::<2>();
        let end = pairs.iter().position(|pair| *pair == [0, 0])?;
        let units: Vec<_> = pairs[..end]
            .iter()
            .copied()
            .map(u16::from_le_bytes)
            .collect();
        return String::from_utf16(&units).ok();
    }
    let end = bytes.iter().position(|byte| *byte == 0)?;
    let path = bytes.get(..end)?;
    path.is_ascii()
        .then(|| String::from_utf8_lossy(path).into_owned())
}

pub(super) fn local_target(bytes: &[u8]) -> Option<PathBuf> {
    let header = bytes.get(..0x4c)?;
    if header[..20]
        != [
            0x4c, 0, 0, 0, 1, 0x14, 2, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46,
        ]
    {
        return None;
    }
    let flags = dword(header, 20)?;
    if flags & (HAS_LINK_INFO | FORCE_NO_LINK_INFO) != HAS_LINK_INFO {
        return None;
    }
    let mut rest = bytes.get(header.len()..)?;
    if flags & HAS_ID_LIST != 0 {
        let length = u16::from_le_bytes(*rest.first_chunk()?);
        rest = rest.get(2 + usize::from(length)..)?;
    }
    let info = rest.get(..dword(rest, 0)? as usize)?;
    let header = dword(info, 4)? as usize;
    if dword(info, 8)? != LOCAL_VOLUME || !matches!(header, 0x1c | 0x24..) {
        return None;
    }
    let (base, suffix) = if header >= 0x24 { (28, 32) } else { (16, 24) };
    let mut path = path_part(info, header, base, header >= 0x24)?;
    path.push_str(&path_part(info, header, suffix, header >= 0x24)?);
    let [drive, b':', b'\\', ..] = path.as_bytes() else {
        return None;
    };
    if !drive.is_ascii_alphabetic()
        || path[3..].contains([':', '/'])
        || path[3..]
            .split('\\')
            .any(|part| part.is_empty() || part.ends_with(['.', ' ']))
    {
        return None;
    }
    Some(PathBuf::from(path))
}

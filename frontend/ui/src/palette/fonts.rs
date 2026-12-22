// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! One static face per weight keeps both scripts available even when the
//! platform only searches installed fonts for fallback glyphs.

use std::io::{self, Read};
use xz2::read::XzDecoder;

pub(super) const FAMILY: &str = "Axolotl UI";
const WEIGHTS: usize = 5;
const MAX_BYTES: u64 = 64 * 1024 * 1024;
// A public const slice would embed the full pack again in the frontend crate.
static PACK: &[u8] = include_bytes!("../../assets/fonts/AxolotlUI.fontpack");
const HEADER: usize = WEIGHTS * 32;
type Shift = [i16; WEIGHTS];
type Faces = [Vec<u8>; WEIGHTS];

/// SHA-256 of each finished TrueType file in ascending weight order.
pub static DIGESTS: &[[u8; 32]] = PACK.split_at(HEADER).0.as_chunks::<32>().0;

/// Expands the embedded outlines only when the desktop cache needs rebuilding.
pub fn decode() -> io::Result<Vec<Vec<u8>>> {
    let mut bytes = Vec::with_capacity(48 * 1024 * 1024);
    XzDecoder::new(&PACK[HEADER..])
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(invalid());
    }
    let mut faces: Faces = std::array::from_fn(|_| Vec::with_capacity(11 * 1024 * 1024));
    unpack(&bytes, &mut faces)?;
    Ok(Vec::from(faces))
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid UI font block")
}

fn read<const N: usize>(input: &mut &[u8]) -> io::Result<[u8; N]> {
    let mut buf = [0; N];
    input.read_exact(&mut buf)?;
    Ok(buf)
}

fn take<'a>(input: &mut &'a [u8], n: usize) -> io::Result<&'a [u8]> {
    input.split_off(..n).ok_or_else(invalid)
}

// scripts/pack-ui-fonts.ts groups low and high bytes separately for XZ.
// Every record starts with five literal runs, then two axes of shared points.
// A zero point count lets the last record carry each font's trailing tables.
fn unpack(mut input: &[u8], faces: &mut Faces) -> io::Result<()> {
    let count = u32::from_le_bytes(read(&mut input)?) as usize;
    let shifts = u16::from_le_bytes(read(&mut input)?);
    let mut table = vec![[0; WEIGHTS]; usize::from(shifts)];
    for row in &mut table {
        for shift in &mut row[1..] {
            *shift = i16::from_le_bytes(read(&mut input)?);
        }
    }
    let mut planes = [
        take(&mut input, count)?,
        take(&mut input, count)?,
        take(&mut input, count)?,
        take(&mut input, count)?,
    ];
    while !input.is_empty() {
        let points = usize::from(u16::from_le_bytes(read(&mut input)?));
        for face in &mut *faces {
            let len = u32::from_le_bytes(read(&mut input)?) as usize;
            face.extend_from_slice(take(&mut input, len)?);
        }
        for _ in 0..2 {
            unpack_axis(faces, &table, &mut planes, points)?;
        }
    }
    if !planes[0].is_empty() {
        return Err(invalid());
    }
    Ok(())
}

fn unpack_axis(
    faces: &mut Faces,
    table: &[Shift],
    [steps, step_hi, codes, code_hi]: &mut [&[u8]; 4],
    points: usize,
) -> io::Result<()> {
    let axis = take(steps, points)?.iter().zip(take(step_hi, points)?);
    let indices = take(codes, points)?.iter().zip(take(code_hi, points)?);
    let mut previous = [0; WEIGHTS];
    for ((&lo, &hi), (&a, &b)) in axis.zip(indices) {
        let step = i16::from_le_bytes([lo, hi]);
        let index = usize::from(u16::from_le_bytes([a, b]));
        let shift = table.get(index).ok_or_else(invalid)?;
        write_step(faces, step, shift, &previous);
        previous = *shift;
    }
    Ok(())
}

// Shifts describe absolute points relative to Regular. TrueType stores the
// distance from the previous point, with short-step signs in the original flags.
fn write_step(faces: &mut Faces, step: i16, shift: &Shift, previous: &Shift) {
    for i in 0..WEIGHTS {
        let value = step.wrapping_add(shift[i]).wrapping_sub(previous[i]);
        match value {
            0 => {}
            -255..=255 => faces[i].push(value.unsigned_abs() as u8),
            _ => faces[i].extend_from_slice(&value.to_be_bytes()),
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/frontend/ui/src/palette/fonts.rs"]
mod tests;

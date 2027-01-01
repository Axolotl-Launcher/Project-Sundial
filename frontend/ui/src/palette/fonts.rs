// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::io::{self, BufRead, BufReader, Read, Write};
use xz2::read::XzDecoder;

pub(super) const FAMILY: &str = "Axolotl UI";
const WEIGHTS: usize = 5;
const WRITE_CHUNK_SIZE: usize = 64 * 1024;
const MAX_BYTES: u64 = 64 * 1024 * 1024;
static PACK: &[u8] = include_bytes!("../../assets/fonts/AxolotlUI.fontpack");
const HEADER: usize = WEIGHTS * 32;
type Shift = [i16; WEIGHTS];
type Faces = [Vec<u8>; WEIGHTS];

pub static DIGESTS: &[[u8; 32]] = PACK.split_at(HEADER).0.as_chunks::<32>().0;

pub fn decode_into(outputs: &mut [&mut dyn Write]) -> io::Result<()> {
    let outputs: &mut [&mut dyn Write; WEIGHTS] = outputs.try_into().map_err(|_| invalid())?;
    let mut input = BufReader::new(XzDecoder::new(&PACK[HEADER..]).take(MAX_BYTES + 1));
    unpack(&mut input, outputs)?;
    if input.get_ref().limit() == 0 {
        return Err(invalid());
    }
    Ok(())
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid UI font block")
}

fn read<const N: usize>(input: &mut impl Read) -> io::Result<[u8; N]> {
    let mut buf = [0; N];
    input.read_exact(&mut buf)?;
    Ok(buf)
}

fn unpack(input: &mut impl BufRead, outputs: &mut [&mut dyn Write; WEIGHTS]) -> io::Result<()> {
    let count = u32::from_le_bytes(read(input)?) as usize;
    let shifts = u16::from_le_bytes(read(input)?);
    let mut table = vec![[0; WEIGHTS]; usize::from(shifts)];
    for row in &mut table {
        for shift in &mut row[1..] {
            *shift = i16::from_le_bytes(read(input)?);
        }
    }
    let len = count
        .checked_mul(4)
        .filter(|&n| n as u64 <= MAX_BYTES)
        .ok_or_else(invalid)?;
    let mut bytes = vec![0; len];
    input.read_exact(&mut bytes)?;
    let mut data = bytes.as_slice();
    let mut planes = [
        take(&mut data, count)?,
        take(&mut data, count)?,
        take(&mut data, count)?,
        take(&mut data, count)?,
    ];
    let mut faces: Faces = std::array::from_fn(|_| Vec::with_capacity(WRITE_CHUNK_SIZE));
    while !input.fill_buf()?.is_empty() {
        let points = usize::from(u16::from_le_bytes(read(input)?));
        for (face, output) in faces.iter_mut().zip(&mut *outputs) {
            copy_literal(input, face, *output)?;
        }
        for _ in 0..2 {
            unpack_axis(&mut faces, &table, &mut planes, points)?;
        }
    }
    if !planes[0].is_empty() {
        return Err(invalid());
    }
    for (face, output) in faces.iter().zip(outputs) {
        output.write_all(face)?;
    }
    Ok(())
}

fn copy_literal(
    input: &mut impl BufRead,
    face: &mut Vec<u8>,
    output: &mut dyn Write,
) -> io::Result<()> {
    let mut len = u32::from_le_bytes(read(input)?) as usize;
    loop {
        if face.len() >= WRITE_CHUNK_SIZE {
            output.write_all(face)?;
            face.clear();
        }
        if len == 0 {
            return Ok(());
        }
        let bytes = input.fill_buf()?;
        if bytes.is_empty() {
            return Err(invalid());
        }
        let count = len.min(bytes.len());
        face.extend_from_slice(&bytes[..count]);
        input.consume(count);
        len -= count;
    }
}

fn take<'a>(input: &mut &'a [u8], n: usize) -> io::Result<&'a [u8]> {
    input.split_off(..n).ok_or_else(invalid)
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
pub(super) fn decode() -> io::Result<Vec<Vec<u8>>> {
    let mut faces = vec![Vec::new(); WEIGHTS];
    let mut writers: Vec<_> = faces.iter_mut().map(|v| v as &mut dyn Write).collect();
    decode_into(&mut writers)?;
    Ok(faces)
}

#[cfg(test)]
#[path = "../../../../tests/frontend/ui/src/palette/fonts.rs"]
mod tests;

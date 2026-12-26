// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::io;

// Stream compressed rows directly into the remaining budget instead of staging a second PNG.
pub(super) fn encode_preview(frame: image::RgbaImage, budget: u64) -> io::Result<Vec<u8>> {
    use std::io::Write;

    let available = budget
        .saturating_sub(frame.as_raw().len() as u64)
        .min(super::MAX_BYTES);
    let mut output = PreviewBuffer {
        bytes: Vec::new(),
        limit: available as usize,
    };
    let mut encoder = png::Encoder::new(&mut output, frame.width(), frame.height());
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(png_error)?;
    let mut stream = writer.stream_writer().map_err(png_error)?;
    stream.write_all(frame.as_raw())?;
    stream.finish().map_err(png_error)?;
    writer.finish().map_err(png_error)?;
    Ok(output.bytes)
}

struct PreviewBuffer {
    bytes: Vec<u8>,
    limit: usize,
}

impl io::Write for PreviewBuffer {
    fn write(&mut self, chunk: &[u8]) -> io::Result<usize> {
        if chunk.len() > self.limit - self.bytes.len() {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        let required = self.bytes.len() + chunk.len();
        if required > self.bytes.capacity() {
            let capacity = required.next_power_of_two().min(self.limit);
            self.bytes
                .try_reserve_exact(capacity - self.bytes.len())
                .map_err(io::Error::other)?;
        }
        self.bytes.extend_from_slice(chunk);
        Ok(chunk.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn png_error(error: png::EncodingError) -> io::Error {
    match error {
        png::EncodingError::IoError(error) => error,
        _ => io::Error::other(error),
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/core/src/desktop/instance_settings/screenshots/preview.rs"]
mod tests;

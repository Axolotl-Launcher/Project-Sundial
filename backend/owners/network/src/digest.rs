// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::io::{self, Read};
/// Whether `bytes` hashes to `expected_sha1`, compared without regard to hex case.
pub fn verify(bytes: &[u8], expected_sha1: &str) -> bool {
    matches_sha1(sha1_smol::Sha1::from(bytes), expected_sha1)
}

/// Verifies a stream of bytes without retaining it in memory.
pub fn verify_reader(source: impl Read, expected_sha1: &str) -> io::Result<bool> {
    verify_reader_any(source, Some(expected_sha1), &[])
}

/// A stream matches if its digest equals any digest approved by the manifest.
pub fn verify_reader_any(
    mut source: impl Read,
    primary: Option<&str>,
    alternatives: &[String],
) -> io::Result<bool> {
    let mut hash = sha1_smol::Sha1::new();
    let mut buffer = [0; 8192];
    loop {
        match source.read(&mut buffer) {
            Ok(0) => {
                let actual = hex::encode(hash.digest().bytes());
                return Ok(primary
                    .into_iter()
                    .chain(alternatives.iter().map(String::as_str))
                    .any(|expected| actual.eq_ignore_ascii_case(expected)));
            }
            Ok(count) => hash.update(&buffer[..count]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
}

fn matches_sha1(hash: sha1_smol::Sha1, expected: &str) -> bool {
    hex::encode(hash.digest().bytes()).eq_ignore_ascii_case(expected)
}

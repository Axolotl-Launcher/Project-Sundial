// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::ffi::OsString;

use super::*;

#[test]
fn startup_probe_accepts_an_absolute_marker() -> io::Result<()> {
    let expected = std::env::temp_dir().join("axlauncher-probe.ready");
    let parsed = parse_startup_probe(Some(expected.clone().into_os_string()))?;
    assert_eq!(parsed, Some(expected));
    Ok(())
}

#[test]
fn startup_probe_rejects_missing_and_relative_markers() {
    assert!(matches!(parse_startup_probe(None), Ok(None)));
    assert!(parse_startup_probe(Some(OsString::new())).is_err());
    assert!(parse_startup_probe(Some(OsString::from("relative.ready"))).is_err());
}

// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::atomic::Ordering;

use super::*;

#[test]
fn startup_probe_writes_its_ready_marker() -> std::io::Result<()> {
    let directory = tempfile::tempdir()?;
    let marker = directory.path().join("probe.ready");
    let probe = StartupProbe::new(marker.clone());
    probe.announce()?;
    assert_eq!(std::fs::read(&marker)?, b"ready");
    assert!(!probe.failure_flag().load(Ordering::Acquire));
    Ok(())
}

#[test]
fn startup_probe_records_a_failed_marker_write() -> std::io::Result<()> {
    let directory = tempfile::tempdir()?;
    let marker = directory.path().join("missing").join("probe.ready");
    let probe = StartupProbe::new(marker);
    assert!(probe.announce().is_err());
    assert!(probe.failure_flag().load(Ordering::Acquire));
    Ok(())
}

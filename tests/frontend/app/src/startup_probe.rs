// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn startup_probe_writes_its_ready_marker() -> std::io::Result<()> {
    let directory = tempfile::tempdir()?;
    let marker = directory.path().join("probe.ready");
    StartupProbe::new(marker.clone()).announce()?;
    assert_eq!(std::fs::read(&marker)?, b"ready");
    Ok(())
}

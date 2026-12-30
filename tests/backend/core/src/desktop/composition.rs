// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The composition root starts Core with injected drivers instead of host globals.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axlauncher_spi::{Java, JavaMode};
use axlauncher_storage::DataDir;

use super::{Clock, DesktopComposition, DesktopDrivers};

struct FixedClock(SystemTime);

impl Clock for FixedClock {
    fn now(&self) -> SystemTime {
        self.0
    }
}

struct FixedJava(PathBuf);

impl Java for FixedJava {
    fn executable(&self, _mode: JavaMode) -> Option<PathBuf> {
        Some(self.0.clone())
    }

    fn executable_for(&self, _major: u32, _mode: JavaMode) -> Option<PathBuf> {
        Some(self.0.clone())
    }

    fn executable_at(&self, path: &Path, _major: Option<u32>, _mode: JavaMode) -> Option<PathBuf> {
        Some(path.to_path_buf())
    }
}

#[test]
fn startup_snapshot_carries_injected_drivers() {
    let temporary = tempfile::tempdir().unwrap();
    let paths = DataDir::isolated(temporary.path()).unwrap();
    let fixed = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    let java = PathBuf::from("/injected/java/bin/java");
    let drivers = DesktopDrivers::desktop()
        .with_clock(Arc::new(FixedClock(fixed)))
        .with_java(Arc::new(FixedJava(java.clone())));
    let (snapshot, mut lifecycle) =
        DesktopComposition::with_drivers(Ok(paths.clone()), drivers.clone())
            .start()
            .unwrap();

    assert_eq!(snapshot.drivers.now(), fixed);
    assert_eq!(
        snapshot
            .drivers
            .java(&axlauncher_launch::SystemJava::default())
            .executable(JavaMode::Windowed),
        Some(java)
    );
    assert!(std::ptr::eq(
        snapshot.drivers.downloads(),
        drivers.downloads()
    ));
    let resumed = crate::desktop::bootstrap::finish_relocation(&mut lifecycle, paths, None);
    assert!(std::ptr::eq(
        resumed.drivers.downloads(),
        drivers.downloads()
    ));
    assert_eq!(resumed.drivers.now(), fixed);
}

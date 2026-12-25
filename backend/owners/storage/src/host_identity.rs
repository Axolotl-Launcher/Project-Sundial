// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::PathBuf;

pub struct HostIdentity {
    pub user_name: Option<String>,
    pub home: Option<PathBuf>,
}

pub fn host_identity() -> HostIdentity {
    HostIdentity {
        user_name: std::env::var(if cfg!(windows) { "USERNAME" } else { "USER" }).ok(),
        home: dirs::home_dir(),
    }
}

pub fn processor_name() -> Option<String> {
    let mut system = sysinfo::System::new().ok()?;
    system.refresh_cpu_specifics(sysinfo::CpuRefreshKind::nothing());
    system.cpus().first().map(|cpu| cpu.brand().to_owned())
}

/// Windows reports the NT version separately from the marketing name.
#[cfg(windows)]
pub fn os_version() -> Option<String> {
    let key = windows_registry::LOCAL_MACHINE
        .open(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
        .ok()?;
    let major = key.get_u32("CurrentMajorVersionNumber").ok()?;
    let minor = key.get_u32("CurrentMinorVersionNumber").ok()?;
    let build = key
        .get_string("CurrentBuildNumber")
        .ok()?
        .parse::<u32>()
        .ok()?;
    Some(format!("{major}.{minor}.{build}"))
}

#[cfg(not(windows))]
pub fn os_version() -> Option<String> {
    sysinfo::System::os_version()
        .ok()
        .filter(|version| !version.is_empty())
}

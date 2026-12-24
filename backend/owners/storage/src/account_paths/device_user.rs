// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only evidence for importing v4 records.
use sha2::{Digest, Sha256};
use std::{fmt::Write as _, fs, path::Path};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind, get_current_pid};

#[axlauncher_attributes::compat(
    reason = "Read the existing accounts.json schema 4 binding without provisioning an identity",
    remove_when = "Support for imports before accounts schema 5 ends"
)]
pub(super) fn binding(root: &Path, trusted: bool) -> Option<String> {
    resolve(
        root,
        &process_principal()?,
        machine_id().as_deref(),
        trusted,
    )
}

fn resolve(root: &Path, principal: &str, machine: Option<&str>, trusted: bool) -> Option<String> {
    let directory = root
        .join("device-users")
        .join(digest("os-principal", principal));
    let persisted = fs::read_to_string(directory.join("device-user-id"))
        .ok()
        .filter(|v| is_digest(v));
    let Some(machine) = machine else {
        return persisted.filter(|_| trusted);
    };
    let native = digest("device-user", &format!("{machine}\0{principal}"));
    let anchor = fs::read_to_string(directory.join("native-device-id")).ok();
    if trusted && anchor.as_ref() == Some(&native) {
        return persisted;
    }
    Some(native)
}
fn digest(kind: &str, value: &str) -> String {
    let input = format!("axlauncher:{kind}:v1\0{}\0{value}", std::env::consts::OS);
    hex::encode(Sha256::digest(input))
}

fn is_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn process_principal() -> Option<String> {
    let pid = get_current_pid().ok()?;
    refreshed_principal(System::new(), pid)
}

fn refreshed_principal(system: Result<System, sysinfo::Error>, pid: Pid) -> Option<String> {
    let mut system = system.ok()?;
    let refresh = ProcessRefreshKind::nothing()
        .with_user(UpdateKind::Always)
        .without_tasks();
    if system.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, refresh) == 0 {
        return None;
    }
    let process = system.process(pid)?;
    #[cfg(windows)]
    let principal = process.user_id()?;
    #[cfg(not(windows))]
    let principal = process.effective_user_id()?;
    let mut value = String::new();
    write!(&mut value, "{}", **principal).ok()?;
    (!value.is_empty()).then_some(value)
}

#[cfg(windows)]
fn machine_id() -> Option<String> {
    let key = windows_registry::LOCAL_MACHINE
        .open(r"SOFTWARE\Microsoft\Cryptography")
        .ok()?;
    normalize_machine_id(&key.get_string("MachineGuid").ok()?)
}

#[cfg(target_os = "linux")]
fn machine_id() -> Option<String> {
    ["/etc/machine-id", "/var/lib/dbus/machine-id"]
        .into_iter()
        .find_map(|path| normalize_machine_id(&fs::read_to_string(path).ok()?))
}

#[cfg(target_os = "macos")]
fn machine_id() -> Option<String> {
    let mut command = std::process::Command::new("/usr/sbin/ioreg");
    let output = crate::sanitize_child_environment(&mut command)
        .args(["-rd1", "-c", "IOPlatformExpertDevice"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let line = std::str::from_utf8(&output.stdout)
        .ok()?
        .lines()
        .find_map(|line| {
            line.split_once("\"IOPlatformUUID\" = ")
                .map(|(_, value)| value)
        })?;
    normalize_machine_id(line.trim().trim_matches('"'))
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn machine_id() -> Option<String> {
    None
}

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
fn normalize_machine_id(value: &str) -> Option<String> {
    let value = value.trim().replace('-', "");
    (value.len() == 32
        && value.bytes().all(|byte| byte.is_ascii_hexdigit())
        && value.bytes().any(|byte| byte != b'0'))
    .then(|| value.to_ascii_lowercase())
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/storage/src/account_paths/device_user.rs"]
mod tests;

// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::process::Command;

use axlauncher_spi::credentials::{CredentialError, CredentialStore};

const SERVICE: &str = "AXLauncher Minecraft accounts";
pub const CURSEFORGE_API_KEY: &str = "CURSEFORGE_API_KEY";

#[cfg(windows)]
const INHERITED_ENVIRONMENT: [&str; 21] = [
    "SystemRoot",
    "SystemDrive",
    "windir",
    "ComSpec",
    "PATHEXT",
    "PATH",
    "TEMP",
    "TMP",
    "USERPROFILE",
    "HOME",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "ProgramData",
    "ProgramFiles",
    "ProgramFiles(x86)",
    "CommonProgramFiles",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
    "OS",
];
#[cfg(not(windows))]
const INHERITED_ENVIRONMENT: [&str; 9] = [
    "PATH", "HOME", "TMPDIR", "TMP", "TEMP", "USER", "LOGNAME", "LANG", "TZ",
];
#[cfg(target_os = "linux")]
const LINUX_DISPLAY_VARIABLES: [&str; 6] = [
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "XAUTHORITY",
    "XDG_RUNTIME_DIR",
    "XDG_SESSION_TYPE",
    "DBUS_SESSION_BUS_ADDRESS",
];
#[cfg(target_os = "linux")]
const LINUX_LOCALE_PREFIXES: [&str; 3] = ["LC_", "XDG_DATA_", "XDG_CONFIG_"];
#[cfg(windows)]
fn name_matches(allowed: &str, name: &str) -> bool {
    allowed.eq_ignore_ascii_case(name)
}
#[cfg(not(windows))]
fn name_matches(allowed: &str, name: &str) -> bool {
    allowed == name
}
// no-trace: pure name classification for the child environment allowlist
pub fn inherits_child_environment(name: &str) -> bool {
    if name == CURSEFORGE_API_KEY {
        return false;
    }
    if INHERITED_ENVIRONMENT
        .iter()
        .any(|allowed| name_matches(allowed, name))
    {
        return true;
    }
    #[cfg(target_os = "linux")]
    {
        LINUX_DISPLAY_VARIABLES.contains(&name)
            || LINUX_LOCALE_PREFIXES
                .iter()
                .any(|prefix| name.starts_with(prefix))
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}
// no-trace: pure command builder for the child environment allowlist
pub fn sanitize_child_environment(command: &mut Command) -> &mut Command {
    command.env_clear();
    for (name, value) in std::env::vars_os() {
        let Some(text) = name.to_str() else {
            continue;
        };
        if inherits_child_environment(text) {
            command.env(&name, value);
        }
    }
    command.env_remove(CURSEFORGE_API_KEY)
}
#[derive(Clone, Copy, Default)]
pub struct SystemCredentials;

impl CredentialStore for SystemCredentials {
    fn read(&self, key: &str) -> Result<Option<String>, CredentialError> {
        match entry(key)?.get_password() {
            Ok(token) => Ok(Some(token)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(CredentialError),
        }
    }

    fn write(&self, key: &str, secret: &str) -> Result<(), CredentialError> {
        entry(key)?
            .set_password(secret)
            .map_err(|_| CredentialError)
    }

    fn remove(&self, key: &str) -> Result<(), CredentialError> {
        match entry(key)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(CredentialError),
        }
    }
}

fn entry(key: &str) -> Result<keyring::Entry, CredentialError> {
    keyring::Entry::new(SERVICE, key).map_err(|_| CredentialError)
}

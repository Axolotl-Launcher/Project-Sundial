// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{fs, io, path::Path, process::Command};

const MIME: &str = "x-scheme-handler/axolotl";
const HANDLER: &str = "com.axolotl.axlauncher.protocol.desktop";

pub(super) fn register() -> io::Result<()> {
    let executable = std::env::var_os("APPIMAGE")
        .or_else(|| std::env::var_os("AXLAUNCHER_EXECUTABLE"))
        .map(std::path::PathBuf::from)
        .map_or_else(std::env::current_exe, Ok)?;
    let applications = dirs::data_dir()
        .filter(|dir| dir.is_absolute())
        .ok_or(io::ErrorKind::NotFound)?
        .join("applications");
    let path = applications.join(HANDLER);
    let entry = desktop(&executable)?;
    if !fs::read_to_string(&path).is_ok_and(|current| current == entry) {
        fs::create_dir_all(&applications)?;
        crate::write_atomic(&path, entry.as_bytes())?;
        if !Command::new("update-desktop-database")
            .arg(&applications)
            .status()
            .is_ok_and(|s| s.success())
        {
            tracing::debug!("Desktop MIME cache refresh unavailable");
        }
    }
    select_handler(|args| {
        let result = Command::new("xdg-mime").args(args).output()?;
        if !result.status.success() {
            return Err(io::Error::other("Could not configure the Axolotl protocol"));
        }
        Ok(String::from_utf8_lossy(&result.stdout).trim().to_owned())
    })
}

fn select_handler(mut run: impl FnMut(&[&str]) -> io::Result<String>) -> io::Result<()> {
    let query = ["query", "default", MIME];
    if run(&query)? != HANDLER {
        run(&["default", HANDLER, MIME])?;
        if run(&query)? != HANDLER {
            return Err(io::Error::other("The desktop retained another URL handler"));
        }
    }
    Ok(())
}

fn desktop(exe: &Path) -> io::Result<String> {
    let executable = exe
        .to_str()
        .filter(|s| exe.is_absolute() && !s.chars().any(char::is_control))
        .ok_or(io::ErrorKind::InvalidInput)?;
    let mut quoted = String::new();
    for c in executable.chars() {
        match c {
            '\\' => quoted.push_str(r"\\\\"),
            '"' | '`' | '$' => {
                quoted.push_str(r"\\");
                quoted.push(c);
            }
            '%' => quoted.push_str("%%"),
            _ => quoted.push(c),
        }
    }
    Ok(format!(
        "[Desktop Entry]\nType=Application\nName=Axolotl-2.0\nNoDisplay=true\nExec=\"{quoted}\" %u\nMimeType=x-scheme-handler/axolotl;\n"
    ))
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/owners/storage/src/account_paths/protocol/linux.rs"]
mod tests;

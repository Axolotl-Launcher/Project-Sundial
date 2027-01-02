// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use block2::RcBlock;
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSBundle, NSError, NSString, NSURL};
use std::io;

pub(super) fn register() -> io::Result<()> {
    let bundle = NSBundle::mainBundle();
    if bundle.bundleIdentifier().is_none() {
        return Err(io::Error::other(
            "Protocol activation needs the application bundle",
        ));
    }
    let app = bundle.bundleURL();
    let url = NSURL::URLWithString(&NSString::from_str("axolotl://oauth/callback"))
        .ok_or(io::ErrorKind::InvalidInput)?;
    let workspace = NSWorkspace::sharedWorkspace();
    if workspace.URLForApplicationToOpenURL(&url).as_ref() == Some(&app) {
        return Ok(());
    }
    let done = RcBlock::new(|error: *mut NSError| {
        if !error.is_null() {
            tracing::warn!("macOS did not switch the Axolotl URL handler");
        }
    });
    workspace.setDefaultApplicationAtURL_toOpenURLsWithScheme_completionHandler(
        &app,
        &NSString::from_str("axolotl"),
        Some(&done),
    );
    Ok(())
}

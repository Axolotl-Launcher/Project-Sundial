// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn a_legacy_association_is_replaced_once_and_checked_again() {
    let mut current = "red.ghs.axolotl.desktop";
    let mut changes = 0;
    let mut run = |args: &[&str]| {
        if args == ["query", "default", MIME] {
            return Ok(current.to_owned());
        }
        assert_eq!(args, ["default", HANDLER, MIME]);
        changes += 1;
        current = HANDLER;
        Ok(String::new())
    };
    select_handler(&mut run).unwrap();
    select_handler(run).unwrap();
    assert_eq!(changes, 1);
    assert!(select_handler(|_| Ok("legacy.desktop".into())).is_err());
}

#[test]
fn handler_quotes_the_bundle_path_and_accepts_one_url() {
    let entry = desktop(Path::new("/a folder/test%f.AppImage")).unwrap();
    assert!(
        entry
            .lines()
            .any(|line| line == r#"Exec="/a folder/test%%f.AppImage" %u"#)
    );
    assert!(entry.contains("MimeType=x-scheme-handler/axolotl;"));
    for bad in ["relative", "/a\nExec=bad", "/abc\r"] {
        assert!(desktop(Path::new(bad)).is_err());
    }
}

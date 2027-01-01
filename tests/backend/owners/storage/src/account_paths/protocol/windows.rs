// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn repairs_an_old_launcher_command_without_modifying_protected_choices() {
    let name = format!(r"Software\Axolotl-protocol-test-{}", Uuid::new_v4());
    let user = CURRENT_USER.create(&name).unwrap();
    let command = user
        .create(r"Software\Classes\axolotl\shell\open\command")
        .unwrap();
    command.set_string("", r#""C:\Axolotl.exe" "%1""#).unwrap();
    let choice = user.create(CHOICE).unwrap();
    choice.set_string("ProgId", "OldApp").unwrap();
    for exe in [
        r"C:\Axolotl Launcher\axlauncher.exe",
        r"D:\portable\axlauncher.exe",
    ] {
        install(&user, exe).unwrap();
        assert_eq!(command.get_string("").unwrap(), format!(r#""{exe}" "%1""#));
        assert_eq!(
            user.open(CAPABILITIES)
                .unwrap()
                .get_string("ApplicationName")
                .unwrap(),
            "Axolotl"
        );
        assert!(needs_choice(&user));
        assert_eq!(choice.get_string("ProgId").unwrap(), "OldApp");
    }
    choice.set_string("ProgId", PROG_ID).unwrap();
    assert!(!needs_choice(&user));
    CURRENT_USER.remove_tree(name).unwrap();
}

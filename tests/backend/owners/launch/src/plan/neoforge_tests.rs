// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn neoforge_ignores_the_inherited_client_jar_module_and_keeps_its_profile_name() {
    let root = TempDir::new();
    let (mut version, layout) = fixture(&root.0, "neoforge-21.1.268");
    version.jar = Some("1.21.1".into());
    version.main_class = "cpw.mods.bootstraplauncher.BootstrapLauncher".into();
    let client_jar = layout
        .game_root
        .version_path("1.21.1", VersionPath::ClientJar);
    fs::create_dir_all(client_jar.parent().unwrap()).unwrap();
    fs::write(client_jar, b"vanilla client").unwrap();
    version.arguments.as_mut().unwrap().jvm.insert(
        0,
        Argument::Plain("-DignoreList=client-extra,${version_name}.jar".into()),
    );

    let command = build(
        Path::new("java"),
        &version,
        &layout,
        &Session::offline("Player"),
        &windows(),
        None,
    )
    .expect("command");

    assert!(
        command
            .args
            .contains(&"-DignoreList=client-extra,1.21.1.jar".into()),
        "{:#?}",
        command.args
    );
    assert!(
        command
            .args
            .windows(2)
            .any(|pair| pair == ["--version", "neoforge-21.1.268"]),
        "{:#?}",
        command.args
    );
}

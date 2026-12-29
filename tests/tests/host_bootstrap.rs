// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The host owns process bootstrap and the platform shells delegate to it.

use std::fs;
use std::path::Path;

const HOST_ENTRY: &str = include_str!("../../host/entry/src/lib.rs");
const CORE_BOOTSTRAP: &str = include_str!("../../backend/core/src/bootstrap.rs");
const HOST_BOOTSTRAP: &str = include_str!("../../backend/core/src/host_bootstrap.rs");

const PLATFORM_MAINS: [(&str, &str); 3] = [
    ("windows", include_str!("../../host/windows/src/main.rs")),
    ("linux", include_str!("../../host/linux/src/main.rs")),
    ("macos", include_str!("../../host/macos/src/main.rs")),
];

#[test]
fn host_dispatches_workers_before_desktop_logging() {
    let dispatch = HOST_ENTRY
        .find("Images.dispatch()")
        .expect("host dispatches worker mode");
    let logging = HOST_ENTRY
        .find("bootstrap::initialize_logging")
        .expect("host initializes desktop logging");
    assert!(
        dispatch < logging,
        "worker dispatch must run before the desktop sink is installed"
    );
}

#[test]
fn host_owns_bootstrap_and_frontend_handoff() {
    assert!(HOST_ENTRY.contains("DesktopComposition::desktop(paths).start()"));
    assert!(HOST_ENTRY.contains("axlauncher_frontend::prepare("));
    assert!(HOST_ENTRY.contains("axlauncher_frontend::run("));
    assert!(HOST_ENTRY.contains("begin_shutdown"));
    assert!(HOST_ENTRY.contains("bootstrap::shutdown_logging"));
    assert!(HOST_BOOTSTRAP.contains("DesktopComposition::desktop(paths).start()"));
    assert!(COMPOSITION.contains("DesktopLifecycle::start()?"));
    assert!(COMPOSITION.contains(
        "bootstrap::initialize_with(&mut lifecycle, self.paths, &self.drivers)"
    ));
    for stage in [
        "Stage::Config",
        "Stage::Secrets",
        "Stage::Storage",
        "Stage::Accounts",
        "Stage::ContentProviders",
    ] {
        assert!(CORE_BOOTSTRAP.contains(stage), "bootstrap observes {stage}");
    }
}

#[test]
fn desktop_startup_keeps_valid_preferences_and_leaves_unused_fields_untouched() {
    use axlauncher_core::desktop::{
        bootstrap::load_startup_with_events,
        events::DesktopLifecycle,
        settings::{LauncherLanguage, SettingsOriginView, ThemeChoice},
    };
    use axlauncher_storage::{DataDir, Document};

    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let path = data.document(Document::Settings);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let original = br#"{"schema_version":1,"data":{
        "default_page":null,"telemetry":"false","theme":"light","launcher_language":"zh-CN"
    }}"#;
    fs::write(&path, original).unwrap();

    let lifecycle = DesktopLifecycle::start().unwrap();
    let (startup, _client) = load_startup_with_events(data, &lifecycle.events());
    let settings = startup.settings.unwrap();
    assert!(matches!(settings.origin(), SettingsOriginView::Stored));
    assert_eq!(settings.theme(), ThemeChoice::Light);
    assert_eq!(
        settings.launcher_language(),
        LauncherLanguage::SimplifiedChinese
    );
    assert_eq!(fs::read(path).unwrap(), original);
}

#[test]
fn platform_shells_delegate_to_the_host() {
    for (platform, main) in PLATFORM_MAINS {
        assert!(
            main.contains("axlauncher_host::run()"),
            "{platform} delegates to the host"
        );
        assert!(
            !main.contains("axlauncher_frontend"),
            "{platform} must not name the frontend"
        );
        assert!(
            !main.contains("include_bytes!"),
            "{platform} must not duplicate the image block"
        );
    }
}

#[test]
fn platform_manifests_depend_only_on_the_host() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for (platform, _) in PLATFORM_MAINS {
        let manifest =
            fs::read_to_string(root.join("host").join(platform).join("Cargo.toml")).unwrap();
        assert!(manifest.contains("axlauncher_host = { workspace = true }"));
        assert!(!manifest.contains("axlauncher_frontend"));
    }
}

#[test]
fn the_shared_platform_entry_fragment_is_gone() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    assert!(!root.join("platforms").exists());
}
const COMPOSITION: &str = include_str!("../../backend/core/src/desktop/composition.rs");

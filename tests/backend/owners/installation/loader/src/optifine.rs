// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;

use super::*;
use axlauncher_network_spi::{FetchError, Network};

const LISTING: &str = r#"[
  {"mcversion": "1.20.1", "type": "HD_U", "patch": "I6"},
  {"mcversion": "1.20.1", "type": "HD_U", "patch": "pre2"},
  {"mcversion": "1.20.1", "type": "HD_U", "patch": "H9"}
]"#;

const LISTING_URL: &str = "https://bmclapi2.bangbang93.com/optifine/1.20.1";

#[derive(Default)]
struct FakeNetwork {
    responses: BTreeMap<String, Result<Vec<u8>, FetchError>>,
    asked: std::sync::Mutex<Vec<String>>,
}

impl FakeNetwork {
    fn with(mut self, url: &str, body: &[u8]) -> Self {
        self.responses.insert(url.into(), Ok(body.to_vec()));
        self
    }

    fn failing(mut self, url: &str, error: FetchError) -> Self {
        self.responses.insert(url.into(), Err(error));
        self
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().expect("asked").clone()
    }
}

impl Network for FakeNetwork {
    async fn fetch(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        self.asked.lock().expect("asked").push(url.to_owned());
        self.responses
            .get(url)
            .cloned()
            .unwrap_or_else(|| Err(FetchError::Fatal(format!("unexpected URL: {url}"))))
    }
}

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    use std::task::{Context, Poll, Waker};

    let waker = Waker::noop();
    let mut context = Context::from_waker(waker);
    let mut future = std::pin::pin!(future);

    loop {
        match future.as_mut().poll(&mut context) {
            Poll::Ready(value) => return value,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}

fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
    use std::io::Write as _;

    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, bytes) in entries {
        writer.start_file(*name, options).expect("entry");
        writer.write_all(bytes).expect("write");
    }
    writer.finish().expect("zip").into_inner()
}

#[test]
fn a_listing_keeps_only_the_requested_game_version() {
    let network = FakeNetwork::default().with(LISTING_URL, LISTING.as_bytes());

    let releases = block_on(releases(&network, "1.20.1")).expect("releases");

    assert_eq!(
        releases
            .iter()
            .map(|release| release.version.as_str())
            .collect::<Vec<_>>(),
        ["HD_U_I6", "HD_U_pre2", "HD_U_H9"]
    );
    assert_eq!(network.asked(), [LISTING_URL]);
}

#[test]
fn a_listing_without_the_game_version_reports_no_versions() {
    let url = "https://bmclapi2.bangbang93.com/optifine/1.19.4";
    let network = FakeNetwork::default().with(url, LISTING.as_bytes());

    let error = block_on(releases(&network, "1.19.4")).expect_err("no versions");

    assert!(matches!(
        error,
        LoaderError::NoVersions {
            loader: LoaderKind::OptiFine,
            ..
        }
    ));
}

#[test]
fn an_unreachable_listing_reports_the_source() {
    let network = FakeNetwork::default().failing(LISTING_URL, FetchError::Fatal("offline".into()));

    let error = block_on(releases(&network, "1.20.1")).expect_err("unavailable");

    assert!(matches!(
        error,
        LoaderError::Unavailable {
            loader: LoaderKind::OptiFine,
            ..
        }
    ));
}

#[test]
fn an_empty_or_rejected_listing_reports_no_versions() {
    let network = FakeNetwork::default().failing(
        LISTING_URL,
        FetchError::Rejected {
            status: 404,
            body: Vec::new(),
        },
    );

    let error = block_on(releases(&network, "1.20.1")).expect_err("no versions");

    assert!(matches!(
        error,
        LoaderError::NoVersions {
            loader: LoaderKind::OptiFine,
            ..
        }
    ));
}

#[test]
fn the_default_and_latest_selection_prefer_the_newest_stable_release() {
    let releases = [
        Release {
            version: "HD_U_H9".into(),
            stable: true,
        },
        Release {
            version: "HD_U_I6".into(),
            stable: true,
        },
        Release {
            version: "HD_U_pre6".into(),
            stable: false,
        },
    ];

    for requested in [None, Some(""), Some("  "), Some("latest")] {
        assert_eq!(
            select("1.20.1", &releases, requested).map(|release| release.version),
            Some("HD_U_I6".into()),
            "{requested:?}"
        );
    }
    assert_eq!(
        select("1.20.1", &releases, Some("stable")).map(|release| release.version),
        Some("HD_U_I6".into())
    );
}

#[test]
fn a_listing_without_a_stable_release_falls_back_to_the_last_entry() {
    let releases = [
        Release {
            version: "HD_U_pre5".into(),
            stable: false,
        },
        Release {
            version: "HD_U_pre6".into(),
            stable: false,
        },
    ];

    for requested in [None, Some("latest"), Some("stable")] {
        assert_eq!(
            select("1.20.1", &releases, requested).map(|release| release.version),
            Some("HD_U_pre6".into()),
            "{requested:?}"
        );
    }
}

#[test]
fn a_pinned_release_accepts_a_loader_prefixed_or_game_prefixed_spelling() {
    let releases = [Release {
        version: "HD_U_I6".into(),
        stable: true,
    }];

    for pinned in ["OptiFine_HD_U_I6", "1.20.1_HD_U_I6", "HD_U_I6"] {
        assert_eq!(
            select("1.20.1", &releases, Some(pinned)).map(|release| release.version),
            Some("HD_U_I6".into()),
            "pinned {pinned}"
        );
    }
}

#[test]
fn a_pinned_release_absent_from_the_listing_is_rejected() {
    let releases = [Release {
        version: "HD_U_I6".into(),
        stable: true,
    }];

    assert_eq!(select("1.20.1", &releases, Some("HD_U_pre7")), None);
    assert_eq!(select("1.20.1", &releases, Some("../../etc")), None);
}

#[test]
fn a_listing_with_unsafe_names_is_dropped() {
    let body = r#"[
  {"mcversion": "1.20.1", "type": "HD_U", "patch": "../../evil"},
  {"mcversion": "1.20.1", "type": "HD_U", "patch": "I6"}
]"#;
    let network = FakeNetwork::default().with(LISTING_URL, body.as_bytes());

    let releases = block_on(releases(&network, "1.20.1")).expect("releases");

    assert_eq!(
        releases
            .iter()
            .map(|release| release.version.as_str())
            .collect::<Vec<_>>(),
        ["HD_U_I6"]
    );
}

#[test]
fn an_unsafe_release_has_no_plan() {
    for version in [
        "../HD_U_I6",
        "HD_U/../I6",
        "HD_U_I6/../../x",
        "no-separator",
    ] {
        let release = Release {
            version: version.into(),
            stable: true,
        };
        assert_eq!(plan("1.20.1", &release), None, "{version}");
    }
}

#[test]
fn a_plan_names_the_library_module_and_installer_of_a_release() {
    let release = Release {
        version: "HD_U_I6".into(),
        stable: true,
    };

    let plan = plan("1.20.1", &release).expect("plan");

    assert_eq!(
        plan.library,
        "optifine/OptiFine/1.20.1_HD_U_I6/OptiFine-1.20.1_HD_U_I6.jar"
    );
    assert_eq!(plan.module, "OptiFine_1.20.1_HD_U_I6.jar");
    assert_eq!(
        plan.installer.url,
        "https://bmclapi2.bangbang93.com/optifine/1.20.1/HD_U/I6"
    );
    assert_eq!(
        plan.installer.path,
        "optifine/OptiFine/1.20.1_HD_U_I6/OptiFine-1.20.1_HD_U_I6-installer.jar"
    );
    assert!(plan.installer.sha1.is_none());
}

#[test]
fn an_installer_that_ships_a_patcher_requires_patching() {
    let patcher = archive(&[("optifine/Patcher.class", b"patcher")]);
    let plain = archive(&[("optifine/OptiFineTweaker.class", b"tweaker")]);

    assert_eq!(output(&patcher), Output::Patcher);
    assert_eq!(output(&plain), Output::Installer);
    assert_eq!(output(b"not a zip"), Output::Installer);
}

#[test]
fn an_installed_jar_needs_a_non_empty_tweaker_entry() {
    assert!(complete(&archive(&[(
        "optifine/OptiFineTweaker.class",
        b"tweaker"
    )])));
    assert!(!complete(&archive(&[(
        "optifine/OptiFineTweaker.class",
        b""
    )])));
    assert!(!complete(&archive(&[("unrelated.class", b"other")])));
    assert!(!complete(b"not a zip"));
}

#[test]
fn the_patcher_main_class_is_the_installer_entry_point() {
    assert_eq!(patcher_class(), "optifine.Patcher");
}

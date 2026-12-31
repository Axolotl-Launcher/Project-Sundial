// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use serde_json::json;

fn entry(status: &str, here: bool) -> serde_json::Value {
    json!({"query":"modrinth:w7ThoJFB","found":true,"malware_on_this_platform":here,
        "project":{"url":"https://modgrade.com/minecraft/mods/zoomify","security":status,
        "malware_confirmed":true,"modrinth_id":"w7ThoJFB","curseforge_id":574741,
        "coverage":{"checked":21,"latest_files":21},"checked_at":"2026-12-09T17:05:52Z"}})
}

fn read(row: serde_json::Value) -> Result<Report, Error> {
    let key = Project::modrinth("w7ThoJFB").unwrap();
    let bytes = json!({"version":1,"results":[{"query":"curseforge:7","found":false},row]});
    parse(&key, &serde_json::to_vec(&bytes).unwrap())?.ok_or(Error::Invalid)
}

#[test]
fn report_matches_source_and_preserves_coverage() {
    let report = read(entry("passed", false)).unwrap();
    assert_eq!(report.status, Status::Passed);
    assert_eq!(report.coverage, Some((21, 21)));
    assert_eq!(report.checked_at.as_deref(), Some("2026-12-09T17:05:52Z"));
    assert_eq!(report.page(), "https://modgrade.com/minecraft/mods/zoomify");
    let mut row = entry("malware", true);
    row["query"] = json!("curseforge:574741");
    let result = json!({"version":1,"results":[row]});
    let id = Project::curseforge("574741").unwrap();
    assert_eq!(id.url().unwrap().query(), Some("curseforge=574741"));
    assert_eq!(
        parse(&id, &serde_json::to_vec(&result).unwrap())
            .unwrap()
            .unwrap()
            .status,
        Status::Malware
    );
    assert!(Project::modrinth("a,b").is_none());
    assert!(Project::curseforge("0").is_none());
}

#[test]
fn risk_is_not_transferred_between_platforms_or_inferred_from_partial_checks() {
    for (status, here, expected) in [
        ("malware", true, Status::Malware),
        ("malware", false, Status::OtherPlatform),
        ("warning", false, Status::Warning),
        ("not_checked", false, Status::NotChecked),
    ] {
        assert_eq!(read(entry(status, here)).unwrap().status, expected);
    }
    let mut pack = entry("malware", true);
    pack["project"]["malware_confirmed"] = json!(false);
    pack["project"]["coverage"] = json!(null);
    assert_eq!(read(pack).unwrap().status, Status::Unconfirmed);
    let mut partial = entry("passed", false);
    partial["project"]["coverage"]["checked"] = json!(17);
    assert_eq!(read(partial).unwrap().status, Status::NotChecked);
}

#[test]
fn missing_untrusted_and_mismatched_results_never_pass() {
    let id = Project::modrinth("abc").unwrap();
    let missing = br#"{"version":1,"results":[{"query":"modrinth:abc","found":false}]}"#;
    assert!(parse(&id, missing).unwrap().is_none());
    for (key, value) in [
        ("url", "https://modgrade.com.bad/minecraft/mods/test"),
        ("modrinth_id", "unknown"),
        ("security", "new"),
    ] {
        let mut row = entry("passed", false);
        row["project"][key] = json!(value);
        assert!(read(row).is_err());
    }
}

#[test]
fn cached_misses_expire_and_service_cooldowns_outlast_the_request_window() {
    let mut cache = Cache::default();
    let now = Instant::now();
    let key = Project::modrinth("abc").unwrap();
    cache.store(key.clone(), None, now);
    for _ in 0..60 {
        cache.reserve(now).unwrap();
    }
    assert_eq!(cache.reserve(now), Err(Error::Throttled));
    assert!(matches!(cache.cached(&key, now), Some(None)));
    cache.pause(now, 90);
    cache.pause(now, 5);
    assert_eq!(cache.reserve(now + MINUTE), Err(Error::Throttled));
    assert!(cache.reserve(now + Duration::from_secs(90)).is_ok());
    assert!(cache.cached(&key, now + TTL).is_none());
}

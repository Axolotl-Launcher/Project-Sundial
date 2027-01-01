// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn project_metadata_preserves_supported_sides_and_web_links() -> serde_json::Result<()> {
    let project: Project = serde_json::from_value(serde_json::json!({
        "id": "example", "slug": "example", "project_type": "mod",
        "title": "Example", "description": "Example", "body": "", "downloads": 10,
        "client_side": "required", "server_side": "unsupported",
        "license": {"id": "LicenseRef-Example", "name": ""},
        "source_url": "https://example.com/source",
        "issues_url": "file:///tmp/example",
        "game_versions": ["1.21", "1.21.1"], "loaders": ["fabric"],
        "donation_urls": [{"platform": "Sponsor", "url": "https://example.com/support"}]
    }))?;
    let profile = ProjectProfile::modrinth(&project);
    assert!(profile.client && !profile.server);
    assert_eq!(profile.games, ["1.21.1", "1.21"]);
    assert_eq!(profile.loaders, ["fabric"]);
    assert_eq!(profile.license.as_deref(), Some("Example"));
    assert!(matches!(profile.links.as_slice(),
        [(ProjectLink::Source, _), (ProjectLink::Donate(platform), _)] if platform == "Sponsor"
    ));
    Ok(())
}

#[test]
fn curseforge_combines_indexed_loaders_and_file_tags_once() -> serde_json::Result<()> {
    let indexes = [0, 4, 5, 6, 6, 99].map(|loader| {
        serde_json::json!({
            "fileId": 123, "gameVersion": "1.21.1", "modLoader": loader, "releaseType": 1
        })
    });
    let project: Mod = serde_json::from_value(serde_json::json!({
        "id": 42, "gameId": 432, "name": "Example", "slug": "example", "summary": "",
        "links": {}, "latestFilesIndexes": indexes,
        "latestFiles": [{
            "id": 123, "modId": 42, "gameId": 432, "displayName": "Example",
            "fileName": "example.jar", "fileLength": 42, "isAvailable": true,
            "gameVersions": ["1.21.1", "Forge", "Fabric"]
        }]
    }))?;
    let profile = ProjectProfile::curseforge(&project);
    assert_eq!(profile.loaders, ["forge", "fabric", "quilt", "neoforge"]);
    Ok(())
}

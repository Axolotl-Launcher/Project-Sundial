// SPDX-FileCopyrightText: 2026 Axolotl Team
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

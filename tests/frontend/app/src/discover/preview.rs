// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn origin(source: Provider, id: &str) -> PreviewOrigin {
    PreviewOrigin {
        source,
        id: id.into(),
        name: id.into(),
        summary: None,
    }
}

#[test]
fn a_preview_matches_its_project_and_confirmed_equivalents_only() {
    let counterpart = (Provider::CurseForge, "394468".to_owned());
    let sodium = |origin: PreviewOrigin| {
        origin.identifies(Provider::Modrinth, "AANobbMI", Some(&counterpart))
    };
    assert!(sodium(origin(Provider::Modrinth, "AANobbMI")));
    assert!(sodium(origin(Provider::CurseForge, "394468")));
    // The same identifier on another source is a different project.
    assert!(!sodium(origin(Provider::CurseForge, "AANobbMI")));
    assert!(!sodium(origin(Provider::Modrinth, "394468")));
    assert!(!origin(Provider::CurseForge, "394468").identifies(
        Provider::Modrinth,
        "AANobbMI",
        None
    ));
}

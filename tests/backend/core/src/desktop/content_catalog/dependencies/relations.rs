// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::desktop::content_catalog::RelationKind;
use crate::desktop::content_catalog::model::Relations;
use axlauncher_spi::modrinth::{DependencyType, VersionDependency};

#[test]
fn reverse_search_requires_a_pack_and_either_direct_or_embedded_dependency() {
    let query = pack_search("w7ThoJFB", 16).unwrap();
    let parameters = query.parameters();
    assert_eq!(parameters.offset, 16);
    assert_eq!(parameters.index, "downloads");
    assert_eq!(
        parameters.facets,
        [
            vec!["project_type:modpack"],
            vec![
                "required_dependency_project_ids:w7ThoJFB",
                "embedded_dependency_project_ids:w7ThoJFB"
            ]
        ]
    );
    assert!(pack_search("abc:xyz", 0).is_err());
}

#[test]
fn optional_pins_and_incompatibilities_stay_visible_and_out_of_the_install_plan() {
    let published = [
        DependencyType::Required,
        DependencyType::Optional,
        DependencyType::Incompatible,
        DependencyType::Embedded,
    ]
    .map(|kind| VersionDependency {
        project_id: None,
        version_id: Some("abc".into()),
        file_name: None,
        dependency_type: kind,
    });
    let mut refs = Relations::modrinth(&published).all;
    refs.push(refs[0].clone());
    let rows = join(refs, Vec::new());
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[1].name, "abc");
    assert!(rows[1].id.is_none());
    assert_eq!(rows[1].relation.kind, RelationKind::Optional);
    assert_eq!(rows[2].relation.kind, RelationKind::Incompatible);
    assert_eq!(rows[3].relation.kind, RelationKind::Embedded);
    assert_eq!(Relations::modrinth(&published).required.len(), 1);
}

#[test]
fn curseforge_file_relations_are_distinct_from_required_downloads() {
    use crate::desktop::curseforge::FileDependency;
    use RelationKind::{Embedded, Included, Incompatible, Optional, Required, Tool};
    let published = [1, 2, 3, 4, 5, 6, 7].map(|relation_type| FileDependency {
        mod_id: 101,
        relation_type,
    });
    let kinds = Relations::curseforge(&published)
        .all
        .into_iter()
        .map(|r| r.kind)
        .collect::<Vec<_>>();
    assert_eq!(
        kinds,
        [Embedded, Optional, Required, Tool, Incompatible, Included]
    );
    assert_eq!(Relations::curseforge(&published).required.len(), 1);
}

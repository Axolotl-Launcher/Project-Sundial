// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::time::Duration;

use axlauncher_spi::modrinth::{CatalogError, ProjectKey};

use super::super::Contributor;
use super::DesktopModrinth;

/// Timeout for Modrinth contributor lookups.
const CONTRIBUTORS_TIMEOUT: std::time::Duration = Duration::from_secs(2);

/// Bound optional author lookups independently of the required project data.
async fn optional<T>(request: impl Future<Output = Result<T, CatalogError>>) -> Option<T> {
    match tokio::time::timeout(CONTRIBUTORS_TIMEOUT, request).await {
        Ok(Ok(value)) => Some(value),
        Ok(Err(error)) => {
            tracing::debug!(%error, "project contributor lookup failed");
            None
        }
        Err(_) => None,
    }
}

pub(super) async fn load(
    service: &DesktopModrinth,
    id: &str,
    group: Option<&str>,
) -> Vec<Contributor> {
    let organization = async {
        let key = ProjectKey::new(group?).ok()?;
        optional(service.get_organization(key)).await
    };
    let members = async {
        let key = ProjectKey::new(id).ok()?;
        optional(service.project_members(key)).await
    };
    let (organization, members) = tokio::join!(organization, members);
    let mut authors = Vec::new();
    if let Some(group) = organization {
        authors.push(Contributor {
            name: group.name,
            avatar: group.icon_url,
            role: None,
            organization: true,
        });
    }
    let mut members = members.unwrap_or_default();
    members.sort_by_key(|member| {
        (
            member.is_owner != Some(true),
            member.ordering.unwrap_or(i32::MAX),
        )
    });
    authors.extend(members.into_iter().map(|member| Contributor {
        name: member.user.username,
        avatar: member.user.avatar_url,
        role: Some(member.role),
        organization: false,
    }));
    authors
}

// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use serde::Deserialize;

use super::CatalogError;

const MAX_PAGE_SIZE: u8 = 50;
const MAX_RESULT_WINDOW: u32 = 10_000;
const MAX_QUERY_BYTES: usize = 512;

/// A bounded, zero-based page request for search or file listing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageRequest {
    index: u32,
    size: u8,
}

impl PageRequest {
    pub fn new(index: u32, size: u8) -> Result<Self, CatalogError> {
        if !(1..=MAX_PAGE_SIZE).contains(&size) || index > MAX_RESULT_WINDOW - u32::from(size) {
            return Err(CatalogError::InvalidRequest);
        }
        Ok(Self { index, size })
    }

    pub fn index(self) -> u32 {
        self.index
    }

    pub fn size(self) -> u8 {
        self.size
    }
}

/// Optional filters for the files published by one project.
#[derive(Debug, Clone, Default)]
pub struct FileFilters {
    pub game_version: Option<String>,
    pub loader: Option<ModLoaderType>,
    pub game_version_type_id: Option<u32>,
}

impl FileFilters {
    pub fn validate(&self) -> Result<(), CatalogError> {
        if let Some(version) = &self.game_version {
            validate_game_version(version)?;
        }
        if self.game_version_type_id == Some(0) {
            return Err(CatalogError::InvalidRequest);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum ModLoaderType {
    Any = 0,
    Forge = 1,
    Cauldron = 2,
    LiteLoader = 3,
    Fabric = 4,
    Quilt = 5,
    NeoForge = 6,
}

pub fn validate_game_version(version: &str) -> Result<(), CatalogError> {
    if version.trim().is_empty()
        || version.len() > MAX_QUERY_BYTES
        || version.chars().any(char::is_control)
    {
        return Err(CatalogError::InvalidRequest);
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
pub struct Page<T> {
    #[serde(rename = "data")]
    pub items: Vec<T>,
    pagination: Pagination,
}

impl<T> Page<T> {
    /// The results from this page in provider order.
    pub fn into_items(self) -> Vec<T> {
        self.items
    }

    pub fn total_count(&self) -> u32 {
        self.pagination.total_count
    }

    /// Number of hits reachable within the catalog's pagination window.
    pub fn accessible_count(&self) -> u32 {
        self.total_count().min(MAX_RESULT_WINDOW)
    }

    pub fn next_request(&self) -> Option<PageRequest> {
        let next = self.pagination.next_index()?;
        let remaining = self.accessible_count().saturating_sub(next);
        let size = u32::from(self.pagination.page_size).min(remaining) as u8;
        PageRequest::new(next, size).ok()
    }

    pub fn into_unique_item(mut self) -> Result<T, CatalogError> {
        if self.total_count() > 1 || self.items.len() > 1 {
            return Err(CatalogError::InvalidResponse);
        }
        self.items.pop().ok_or(CatalogError::NotFound)
    }

    pub fn validate(self, request: PageRequest) -> Result<Self, CatalogError> {
        let pagination = &self.pagination;
        if pagination.index != request.index
            || pagination.page_size != request.size
            || pagination.result_count as usize != self.items.len()
            || pagination.result_count > u32::from(request.size)
        {
            return Err(CatalogError::InvalidResponse);
        }
        Ok(self)
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pagination {
    index: u32,
    page_size: u8,
    result_count: u32,
    total_count: u32,
}

impl Pagination {
    fn next_index(&self) -> Option<u32> {
        if self.result_count == 0 {
            return None;
        }
        self.index.checked_add(self.result_count)
    }
}

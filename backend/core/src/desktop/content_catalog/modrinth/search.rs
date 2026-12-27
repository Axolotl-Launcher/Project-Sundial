use super::super::{PAGE_SIZE, ProjectKind, SearchOrder, SearchRequest, SearchTarget};
use axlauncher_spi::modrinth::{
    CatalogError, Comparison, Facet, FacetField, Search, SearchSort as ModrinthSort,
};

pub(in crate::desktop::content_catalog) fn filtered_search(
    term: String,
    search: &SearchRequest,
    offset: u32,
) -> Result<Search, CatalogError> {
    let mut request = search_request(
        term,
        search.kind,
        search.order,
        search.target.as_ref(),
        offset,
    )?;
    let filters = &search.filters;
    if let Some(version) = &filters.version {
        request.require_any([equals(FacetField::Versions, version)]);
    }
    if let Some(loader) = filters.loader {
        request.require_any([equals(FacetField::Categories, loader)]);
    }
    if !filters.tags.is_empty() {
        request.require_any(
            filters
                .tags
                .iter()
                .map(|tag| equals(FacetField::Categories, tag)),
        );
    }
    Ok(request)
}

pub(in crate::desktop::content_catalog) fn search_request(
    term: String,
    kind: ProjectKind,
    order: SearchOrder,
    target: Option<&SearchTarget>,
    offset: u32,
) -> Result<Search, CatalogError> {
    let mut request = Search::new(term, offset, PAGE_SIZE)?;
    let project_type = kind.modrinth_type().ok_or(CatalogError::InvalidRequest)?;
    request.require_any([equals(FacetField::ProjectType, project_type)]);
    if let Some(target) = target {
        request.require_any([equals(FacetField::Versions, target.minecraft())]);
        request.require_any(
            target
                .loaders()
                .iter()
                .map(|loader| equals(FacetField::Categories, loader)),
        );
    }
    Ok(request.with_sort(match order {
        SearchOrder::Automatic => ModrinthSort::Relevance,
        SearchOrder::Downloads => ModrinthSort::Downloads,
        SearchOrder::Follows => ModrinthSort::Follows,
        SearchOrder::Updated => ModrinthSort::Updated,
        SearchOrder::Newest => ModrinthSort::Newest,
    }))
}

pub(in crate::desktop::content_catalog) fn equals(field: FacetField, value: &str) -> Facet {
    Facet {
        field,
        comparison: Comparison::Equal,
        value: value.to_owned(),
    }
}

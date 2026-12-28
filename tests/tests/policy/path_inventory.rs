// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only
//! Every storage path enum variant must be documented in the path guide.
const GUIDE: &str = include_str!("../../../.agents/docs/filesystem-paths.md");
const PATHS: &str = include_str!("../../../backend/owners/storage/layout/src/paths.rs");
const DOCUMENTS: &str = include_str!("../../../backend/owners/storage/layout/src/documents.rs");
#[test]
fn every_storage_path_variant_is_documented() {
    let missing = undocumented(&[(PATHS, "DataPath"), (DOCUMENTS, "ManagedFile")]);
    assert!(
        missing.is_empty(),
        "Document these storage path variants in .agents/docs/filesystem-paths.md:\n{}",
        missing.join("\n")
    );
}
#[test]
fn every_document_variant_is_documented() {
    let missing = undocumented(&[
        (DOCUMENTS, "Document"),
        (DOCUMENTS, "DirectoryDocument"),
        (DOCUMENTS, "InstanceArt"),
    ]);
    assert!(
        missing.is_empty(),
        "Document these storage document variants in .agents/docs/filesystem-paths.md:\n{}",
        missing.join("\n")
    );
}
fn undocumented(sources: &[(&str, &str)]) -> Vec<String> {
    sources
        .iter()
        .flat_map(|&(source, name)| {
            variants(source, name)
                .into_iter()
                .map(move |variant| format!("{name}::{variant}"))
        })
        .filter(|entry| !GUIDE.contains(entry))
        .collect()
}
fn variants(source: &str, name: &str) -> Vec<String> {
    let file = syn::parse_file(source).expect("parse storage layout source");
    let item = file
        .items
        .into_iter()
        .find_map(|item| match item {
            syn::Item::Enum(item) if item.ident == name => Some(item),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{name} must exist"));
    assert!(!item.variants.is_empty(), "{name} must have variants");
    item.variants
        .into_iter()
        .map(|variant| variant.ident.to_string())
        .collect()
}

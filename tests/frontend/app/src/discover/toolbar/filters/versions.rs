use super::{MinecraftCatalog, matching_versions};

#[test]
fn channels_and_search_keep_manifest_order_and_original_ids() {
    let catalog = MinecraftCatalog::new(
        "26.3".into(),
        [
            ("26.4-rc-1", "snapshot"),
            ("26.4-pre-2", "snapshot"),
            ("26.3", "release"),
            ("1.21.1", "release"),
            ("24w14a", "snapshot"),
            ("1.20.1", "release"),
            ("b1.7.3", "old_beta"),
        ]
        .into_iter()
        .map(|(id, kind)| (id.to_owned(), kind.to_owned())),
    );
    assert_eq!(
        matching_versions(&catalog, false, ""),
        ["26.3", "1.21.1", "1.20.1"]
    );
    assert_eq!(
        matching_versions(&catalog, true, ""),
        ["26.4-rc-1", "26.4-pre-2", "24w14a"]
    );
    assert_eq!(
        matching_versions(&catalog, false, " 1.2 "),
        ["1.21.1", "1.20.1"]
    );
    assert_eq!(matching_versions(&catalog, true, " W14A "), ["24w14a"]);
    assert!(matching_versions(&catalog, false, "24w").is_empty());
    assert!(matching_versions(&catalog, true, "1.21").is_empty());
}

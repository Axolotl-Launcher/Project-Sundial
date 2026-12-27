// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;

use super::*;
use crate::model::Index;

fn index_json(version: u32, provider_bytes: u64) -> Vec<u8> {
    format!(
        r#"{{"version":{version},"providers":{{"valid-id":{{"id":"valid-id","name":"Valid","env":["KEY"],"bytes":{provider_bytes},"model_count":1,"types":["chat"]}}}}}}"#
    )
    .into_bytes()
}

#[test]
fn provider_identifiers_reject_traversal_case_and_control_characters() {
    for valid in ["anthropic", "302ai", "wafer.ai", "z-ai", "a_b"] {
        assert!(is_valid_provider_id(valid), "{valid}");
    }
    let invalid = "a".repeat(129);
    for invalid in [
        "",
        "-leading",
        ".hidden",
        "../escape",
        "a/b",
        "a\\b",
        "Upper",
        "a b",
        "a\0b",
        invalid.as_str(),
    ] {
        assert!(!is_valid_provider_id(invalid), "{invalid:?}");
    }
}

#[test]
fn index_validation_checks_version_ids_sizes_and_model_counts() {
    let parsed = parse_index(&index_json(1, 100)).unwrap();
    assert_eq!(parsed.version, 1);
    assert_eq!(parsed.providers.get("valid-id").unwrap().name, "Valid");

    assert!(matches!(
        parse_index(&index_json(2, 100)),
        Err(AiError::InvalidData(_))
    ));
    assert!(parse_index(&index_json(1, MAX_PROVIDER_BYTES as u64 + 1)).is_err());
    let wrong_key = br#"{"version":1,"providers":{"other":{"id":"valid","name":"X","env":[]}}}"#;
    assert!(parse_index(wrong_key).is_err());
    let empty_name = br#"{"version":1,"providers":{"valid":{"id":"valid","name":" ","env":[]}}}"#;
    assert!(parse_index(empty_name).is_err());
    let bad_id = br#"{"version":1,"providers":{"../bad":{"id":"../bad","name":"X","env":[]}}}"#;
    assert!(parse_index(bad_id).is_err());
    let too_big = vec![b' '; MAX_INDEX_BYTES + 1];
    assert!(matches!(
        parse_index(&too_big),
        Err(AiError::InvalidData(_))
    ));
}

#[test]
fn provider_validation_requires_matching_ids_and_model_keys() {
    let valid = br#"{"id":"alpha","name":"Alpha","env":["KEY"],"models":{"m":{"id":"m","type":"chat","name":"M"}}}"#;
    assert_eq!(parse_provider(valid, "alpha").unwrap().models.len(), 1);
    assert!(matches!(
        parse_provider(valid, "beta"),
        Err(AiError::InvalidData(_))
    ));
    let mismatch =
        br#"{"id":"alpha","name":"Alpha","models":{"other":{"id":"m","type":"chat","name":"M"}}}"#;
    assert!(parse_provider(mismatch, "alpha").is_err());
    let empty_name =
        br#"{"id":"alpha","name":"Alpha","models":{"m":{"id":"m","type":"chat","name":" "}}}"#;
    assert!(parse_provider(empty_name, "alpha").is_err());
    let no_id = br#"{"id":"alpha","name":"Alpha","env":["KEY"]}"#;
    assert!(parse_provider(no_id, "alpha").is_err());
    assert!(matches!(
        parse_provider(valid, "../alpha"),
        Err(AiError::InvalidProviderId(_))
    ));
    assert!(
        validate_index(&Index {
            version: 1,
            providers: BTreeMap::default(),
        })
        .is_ok()
    );
}

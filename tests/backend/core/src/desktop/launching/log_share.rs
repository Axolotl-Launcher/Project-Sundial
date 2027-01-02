// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn deduplication_preserves_an_owned_deletion_token() {
    let record = |deduplicated, token| UploadRecord {
        provider: Provider::LogShare,
        uploaded: serde_json::from_value(serde_json::json!({
            "id": "example",
            "url": "https://logshare.cn/example",
            "deduplicated": deduplicated,
            "token": token,
        }))
        .unwrap(),
    };
    let original = record(false, Some("original-token"));
    let duplicate = record(true, None);
    let mut history = Vec::new();
    remember_upload(&mut history, &original);
    remember_upload(&mut history, &duplicate);
    assert!(!duplicate.is_deletable());
    assert_eq!(history.len(), 1);
    assert!(history[0].is_deletable());
    let mut other = original;
    other.provider = Provider::McLogs;
    remember_upload(&mut history, &other);
    assert_eq!(history.len(), 2);
    assert!(!history[0].same_log(&history[1]));
}

#[test]
fn upload_preview_fits_the_encoded_request_limit() {
    let files = [
        Candidate {
            name: "logs/console.log".to_owned(),
            content: "\n\"\\".repeat(500),
            priority: 0,
        },
        Candidate {
            name: "logs/debug.log".to_owned(),
            content: "more details".repeat(20),
            priority: 1,
        },
    ];
    for (max_files, candidates) in [(5, &files[..1]), (1, &files[..])] {
        let mut upload = Upload {
            files: Vec::new(),
            metadata: Vec::new(),
            source: "axolotl/test".to_owned(),
        };
        let limits = axlauncher_log_share::Limits {
            max_files,
            max_total_bytes: 1600,
            max_request_body_bytes: 1700,
        };
        fit_upload(&mut upload, candidates, &limits).unwrap();
        assert_eq!(upload.files.len(), 1);
        let changes = coverage(candidates, &upload);
        assert_eq!(changes.shortened, ["logs/console.log"]);
        if candidates.len() == 1 {
            assert!(changes.omitted.is_empty());
        } else {
            assert_eq!(changes.omitted, ["logs/debug.log"]);
        }
        assert!(upload.files[0].content.contains("lines omitted"));
        assert!(serde_json::to_vec(&upload).unwrap().len() <= limits.max_request_body_bytes);
    }
}

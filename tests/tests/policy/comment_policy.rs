// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

#[path = "comment_policy/lexer.rs"]
mod lexer;
#[path = "comment_policy/nix_lexer.rs"]
mod nix_lexer;

use std::fs;
use std::path::{Path, PathBuf};

use lexer::{Comment, Language};

const WORKSPACE_ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
const SPDX_COPYRIGHT: &str = concat!("SPDX-", "FileCopyrightText: 2026-2027 Axolotl Team");
const SPDX_LICENSE: &str = concat!("SPDX-", "License-Identifier: GPL-3.0-only");
const IGNORED_DIRECTORIES: [&str; 6] =
    ["target", "node_modules", "vendor", ".git", "dist", "plans"];
const MACHINE_DIRECTIVES: [&str; 11] = [
    "rustfmt::",
    "clippy::",
    "@ts-ignore",
    "@ts-expect-error",
    "@ts-nocheck",
    "@ts-check",
    "eslint-disable",
    "eslint-enable",
    "prettier-ignore",
    "tombi:",
    "biome-ignore",
];

fn header(prefix: &str) -> String {
    format!("{prefix} {SPDX_COPYRIGHT}\n{prefix} {SPDX_LICENSE}\n")
}

#[test]
fn allowed_headers_and_machine_directives_pass() {
    let cases = [
        (
            "fixture.rs",
            format!(
                "{}// no-trace: pure in-memory lookup\n// rustfmt::skip\nfn value() -> usize {{ 1 }}\n",
                header("//")
            ),
        ),
        (
            "fixture.ts",
            format!(
                "{}// @ts-expect-error\n// eslint-disable-next-line no-console\nconst value = 1;\n",
                header("//")
            ),
        ),
        ("fixture.nix", format!("{}{{ value = 1; }}\n", header("#"))),
        ("fixture.sh", format!("#!/bin/sh\n{}set -eu\n", header("#"))),
        ("fixture.sql", format!("{}SELECT 1;\n", header("--"))),
    ];
    for (name, source) in cases {
        assert!(
            check_source(name, &source).is_empty(),
            "allowed comments were rejected in {name}"
        );
    }
}

#[test]
fn explanatory_line_comments_are_rejected() {
    let cases = [
        ("fixture.rs", "// explains the next statement\n"),
        ("fixture.ts", "// explains the next statement\n"),
        ("fixture.c", "// explains the next statement\n"),
        ("fixture.wgsl", "// explains the next statement\n"),
        ("fixture.nix", "# explains the next statement\n"),
        ("fixture.sh", "# explains the next statement\n"),
        ("fixture.sql", "-- explains the next statement\n"),
    ];
    for (name, source) in cases {
        assert_eq!(check_source(name, source).len(), 1, "{name}");
    }
}

#[test]
fn doc_and_inner_doc_comments_are_rejected() {
    for source in [
        "/// Returns the value.\nfn value() {}\n",
        "//! Module summary.\n",
    ] {
        assert_eq!(check_source("fixture.rs", source).len(), 1);
    }
}

#[test]
fn block_comments_are_rejected() {
    let cases = [
        ("fixture.rs", "/* outer /* inner */ outer */\n"),
        ("fixture.ts", "/* explains the next statement */\n"),
        ("fixture.c", "/* explains the next statement */\n"),
        ("fixture.nix", "/* explains the next statement */\n"),
        ("fixture.sql", "/* explains the next statement */\n"),
    ];
    for (name, source) in cases {
        assert_eq!(check_source(name, source).len(), 1, "{name}");
    }
}

#[test]
fn inline_comments_after_code_are_rejected() {
    let cases = [
        ("fixture.rs", "let value = 1; // note\n"),
        ("fixture.ts", "const value = 1; // note\n"),
        ("fixture.c", "int value = 1; // note\n"),
        ("fixture.nix", "{ value = 1; # note\n}\n"),
        ("fixture.sh", "value=1 # note\n"),
        ("fixture.sql", "SELECT 1; -- note\n"),
    ];
    for (name, source) in cases {
        assert_eq!(check_source(name, source).len(), 1, "{name}");
    }
}

#[test]
fn no_trace_directive_requires_a_reason() {
    assert_eq!(check_source("fixture.rs", "// no-trace:\n").len(), 1);
    assert_eq!(check_source("fixture.rs", "// no-trace:   \n").len(), 1);
    assert!(check_source("fixture.rs", "// no-trace: pure lookup\n").is_empty());
}

#[test]
fn comment_markers_inside_literals_are_allowed() {
    let cases = [
        (
            "fixture.rs",
            r##"const URL: &str = "https://example.invalid/a//b";
const RAW: &str = r#"// not a comment"#;
const CH: char = '/';
"##,
        ),
        (
            "fixture.ts",
            r#"const url = "https://example.invalid/a//b";
const pattern = /https?:\/\/example\.invalid\//;
const template = `// not a comment`;
"#,
        ),
        ("fixture.c", "const char *text = \"/* not a comment */\";\n"),
        ("fixture.sh", "echo \"# not a comment\" '/* also text */'\n"),
        (
            "fixture.sql",
            "SELECT '-- not a comment', '/* also text */';\n",
        ),
        (
            "fixture.nix",
            "let\n  script = ''\n    #include <unistd.h>\n  '';\n  merged = { a = 1; } // { b = 2; };\nin script\n",
        ),
    ];
    for (name, source) in cases {
        assert!(
            check_source(name, source).is_empty(),
            "literal was rejected in {name}"
        );
    }
}

#[test]
fn repository_program_code_has_only_allowed_comments() {
    let root = Path::new(WORKSPACE_ROOT);
    let mut files = Vec::new();
    collect_files(root, &mut files);
    files.sort();
    assert!(
        files.len() > 500,
        "scanned too few source files: {}",
        files.len()
    );
    let mut offences = Vec::new();
    for path in files {
        let source = match fs::read_to_string(&path) {
            Ok(source) => source,
            Err(error) => {
                offences.push(format!("{}: unreadable: {error}", path.display()));
                continue;
            }
        };
        offences.extend(check_source(&path.to_string_lossy(), &source));
    }
    assert!(
        offences.is_empty(),
        "program code comments must be removed or replaced by allowed directives:\n{}",
        offences.join("\n")
    );
}

fn check_source(name: &str, source: &str) -> Vec<String> {
    let Some(language) = Language::from_name(name) else {
        return vec![format!("{name}: unsupported source language")];
    };
    let comments = lexer::comments(language, source).unwrap_or_else(|| nix_lexer::comments(source));
    comments
        .into_iter()
        .filter(|comment| !allowed(comment, source))
        .map(|comment| format!("{name}:{}", line_number(source, comment.start)))
        .collect()
}

fn allowed(comment: &Comment, source: &str) -> bool {
    let text = &source[comment.start..comment.end];
    if comment.start == 0 && text.starts_with("#!") {
        return true;
    }
    let trimmed = text.trim();
    let body = trimmed
        .strip_prefix("//")
        .or_else(|| trimmed.strip_prefix("/*"))
        .or_else(|| trimmed.strip_prefix("#"))
        .or_else(|| trimmed.strip_prefix("--"))
        .map(str::trim_start)
        .unwrap_or_default();
    body.starts_with(concat!("SPDX-", "FileCopyrightText:"))
        || body.starts_with(concat!("SPDX-", "License-Identifier:"))
        || body
            .strip_prefix("no-trace:")
            .is_some_and(|reason| !reason.trim().is_empty())
        || MACHINE_DIRECTIVES
            .iter()
            .any(|directive| body.starts_with(directive))
}

fn line_number(source: &str, offset: usize) -> usize {
    source.as_bytes()[..offset]
        .iter()
        .filter(|&&byte| byte == b'\n')
        .count()
        + 1
}

fn ignored_directory(name: &std::ffi::OsStr) -> bool {
    name.to_str()
        .is_some_and(|name| IGNORED_DIRECTORIES.contains(&name))
}

fn source_file(name: &std::ffi::OsStr) -> bool {
    name.to_str()
        .is_some_and(|name| Language::from_name(name).is_some())
}

fn collect_files(root: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() && !ignored_directory(&entry.file_name()) {
            collect_files(&path, files);
        }
        if file_type.is_file() && source_file(&entry.file_name()) {
            files.push(path);
        }
    }
}

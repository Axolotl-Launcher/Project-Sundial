// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[path = "ui_element_ids/allowlist.rs"]
mod allowlist;
#[path = "ui_element_ids/scan.rs"]
mod scan;
#[path = "ui_element_ids/syntax.rs"]
mod syntax;

use allowlist::ALLOWLIST;
use scan::{Scan, Site, SiteKind, crate_of, describe, scan_file};

const WORKSPACE_ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");

#[test]
fn frontend_elements_keep_unique_ids_under_repetition() {
    let root = Path::new(WORKSPACE_ROOT).join("frontend");
    let mut scan = Scan::default();
    let mut scanned = 0;
    for file in rust_files(&root) {
        let relative = file
            .strip_prefix(Path::new(WORKSPACE_ROOT))
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        let source = fs::read_to_string(&file).expect("read frontend source");
        let parsed = syn::parse_file(&source).expect("parse frontend source");
        scanned += 1;
        scan_file(&relative, &parsed, &mut scan);
    }
    assert!(scanned > 0, "scanned no frontend files");
    let offences = offences(&scan);
    assert!(
        offences.is_empty(),
        "element ids repeat under iteration or helper reuse, which duplicates \
         accessibility node ids; give each element a stable unique .id(...) \
         derived from its business key, or register the site in ALLOWLIST \
         with the reason an ancestor id already distinguishes it:\n{}",
        offences.join("\n")
    );
}

fn offences(scan: &Scan) -> Vec<String> {
    let mut offences: Vec<String> = scan
        .sites
        .iter()
        .filter_map(|site| site_offence(scan, site))
        .collect();
    offences.extend(duplicate_constant_offences(scan));
    offences.extend(track_caller_offences(scan));
    offences.retain(|offence| !allowlisted(offence));
    offences.sort();
    offences
}

fn site_offence(scan: &Scan, site: &Site) -> Option<String> {
    if site.in_iteration {
        return Some(format!(
            "{}:{}: {} inside an iteration closure or loop repeats for every item",
            site.file,
            site.line,
            describe(&site.kind)
        ));
    }
    let function = site.function.as_ref()?;
    if function == "render" || function == "main" {
        return None;
    }
    let info = scan
        .functions
        .iter()
        .find(|info| info.file == site.file && &info.name == function);
    if info.is_some_and(|info| info.id_param_used) {
        return None;
    }
    if info.is_some_and(|info| info.track_caller) && matches!(site.kind, SiteKind::LabelWithoutId) {
        return None;
    }
    let (calls, in_iteration) = call_repetition(scan, site, function);
    let repeated = in_iteration || (calls >= 2 && matches!(site.kind, SiteKind::LabelWithoutId));
    repeated.then(|| {
        format!(
            "{}:{}: {} inside {function}(), which is called {calls} times{}; \
             every call shares this id unless an ancestor element id distinguishes it",
            site.file,
            site.line,
            describe(&site.kind),
            if in_iteration {
                " including from an iteration"
            } else {
                ""
            }
        )
    })
}

fn call_repetition(scan: &Scan, site: &Site, function: &str) -> (usize, bool) {
    let definition_files: HashSet<&str> = scan
        .functions
        .iter()
        .filter(|info| info.name == function)
        .map(|info| info.file.as_str())
        .collect();
    let unique_definition = definition_files.len() == 1;
    let calls = if unique_definition {
        scan.crate_call_counts
            .get(&(crate_of(&site.file), function.to_owned()))
            .copied()
            .unwrap_or(0)
    } else {
        scan.call_counts
            .get(&(site.file.clone(), function.to_owned()))
            .copied()
            .unwrap_or(0)
    };
    let in_iteration = scan
        .iteration_calls
        .contains(&(site.file.clone(), function.to_owned()))
        || (unique_definition
            && scan
                .crate_iteration_calls
                .contains(&(crate_of(&site.file), function.to_owned())));
    (calls, in_iteration)
}

fn duplicate_constant_offences(scan: &Scan) -> Vec<String> {
    let mut constant_ids: HashMap<(&str, &str), Vec<&Site>> = HashMap::new();
    for site in &scan.sites {
        if let SiteKind::ConstantId(id) = &site.kind {
            constant_ids
                .entry((site.file.as_str(), id.as_str()))
                .or_default()
                .push(site);
        }
    }
    constant_ids
        .into_iter()
        .filter(|(_, sites)| sites.len() >= 2)
        .map(|((file, id), sites)| {
            let lines: Vec<String> = sites.iter().map(|site| site.line.to_string()).collect();
            format!(
                "{file}:{}: constant element id {id:?} is created {} times in one file; \
                 if two instances can render in one frame under one ancestor id they collide",
                lines.join(","),
                sites.len()
            )
        })
        .collect()
}

fn allowlisted(offence: &str) -> bool {
    ALLOWLIST.iter().any(|(file, line, marker, _reason)| {
        let Some(rest) = offence.strip_prefix(&format!("{file}:")) else {
            return false;
        };
        let Some((lines, _)) = rest.split_once(": ") else {
            return false;
        };
        lines
            .split(',')
            .any(|candidate| candidate.parse::<usize>() == Ok(*line))
            && offence.contains(marker)
    })
}

fn track_caller_offences(scan: &Scan) -> Vec<String> {
    let helpers: Vec<_> = scan
        .functions
        .iter()
        .filter(|info| info.track_caller)
        .collect();
    let mut offences: Vec<String> = scan
        .iteration_call_sites
        .iter()
        .filter(|(file, _, name)| track_caller_defined(&helpers, file, name))
        .map(|(file, line, name)| {
            format!(
                "{file}:{line}: #[track_caller] helper {name}() builds a label with the \
                 call-site element id inside an iteration, so every item repeats it"
            )
        })
        .collect();
    offences.extend(
        helpers
            .iter()
            .filter(|info| track_caller_label_count(scan, info) >= 2)
            .map(|info| {
                format!(
                    "{}:1: #[track_caller] helper {}() builds several labels without ids; \
                     they all inherit the one call-site element id and collide",
                    info.file, info.name
                )
            }),
    );
    offences
}

fn track_caller_defined(helpers: &[&scan::FunctionInfo], file: &str, name: &str) -> bool {
    helpers.iter().any(|info| {
        info.name == name
            && (info.file == file
                || helpers
                    .iter()
                    .filter(|other| other.name == info.name)
                    .count()
                    == 1)
    })
}

fn track_caller_label_count(scan: &Scan, info: &scan::FunctionInfo) -> usize {
    scan.sites
        .iter()
        .filter(|site| {
            site.file == info.file
                && site.function.as_deref() == Some(info.name.as_str())
                && matches!(site.kind, SiteKind::LabelWithoutId)
        })
        .count()
}

fn rust_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect_rust_files(root, &mut files);
    files.sort();
    files
}

fn collect_rust_files(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("read frontend directory") {
        let path = entry.expect("read frontend entry").path();
        if path.is_dir() {
            collect_rust_files(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
}

#[test]
fn label_without_id_in_map_closure_is_an_offence() {
    let offences = offences_of(
        "fn view(items: Vec<String>) { let _ = items.into_iter().map(|item| Label::new(item)); }",
    );
    assert_eq!(offences.len(), 1, "{offences:?}");
}

#[test]
fn label_with_business_key_id_in_map_closure_is_allowed() {
    let offences = offences_of(
        "fn view(items: Vec<String>) { let _ = items.into_iter().map(|item| \
         Label::new(item.clone()).id((\"row\", item))); }",
    );
    assert!(offences.is_empty(), "{offences:?}");
}

#[test]
fn constant_id_in_for_loop_is_an_offence() {
    let offences = offences_of("fn view() { for _ in 0..3 { let _ = div().id(\"row\"); } }");
    assert_eq!(offences.len(), 1, "{offences:?}");
}

#[test]
fn helper_called_twice_without_id_is_an_offence() {
    let offences = offences_of(
        "fn row(text: String) -> Label { Label::new(text) } \
         fn view() { let _ = (row(a), row(b)); }",
    );
    assert_eq!(offences.len(), 1, "{offences:?}");
}

#[test]
fn helper_with_id_parameter_is_allowed() {
    let offences = offences_of(
        "fn row(id: impl Into<ElementId>, text: String) -> Div { \
         div().id(id).child(Label::new(text)) } \
         fn view() { let _ = (row(\"a\", a), row(\"b\", b)); }",
    );
    assert!(offences.is_empty(), "{offences:?}");
}

#[test]
fn single_label_in_render_is_allowed() {
    let offences = offences_of("fn render() { let _ = Label::new(title); }");
    assert!(offences.is_empty(), "{offences:?}");
}

#[test]
fn track_caller_label_helper_in_map_closure_is_an_offence() {
    let offences = offences_of(
        "#[track_caller] fn muted(text: String) -> Label { Label::new(text) } \
         fn view(items: Vec<String>) { \
         let _ = items.into_iter().map(|item| muted(item)); }",
    );
    assert_eq!(offences.len(), 1, "{offences:?}");
}

#[test]
fn track_caller_label_helper_at_distinct_call_sites_is_allowed() {
    let offences = offences_of(
        "#[track_caller] fn muted(text: String) -> Label { Label::new(text) } \
         fn view() { let _ = (muted(a), muted(b)); }",
    );
    assert!(offences.is_empty(), "{offences:?}");
}

#[test]
fn label_without_id_in_option_map_is_allowed() {
    let offences = offences_of(
        "fn view(status: Option<String>) { let _ = status.map(|text| Label::new(text)); }",
    );
    assert!(offences.is_empty(), "{offences:?}");
}

#[test]
fn duplicate_constant_id_in_one_file_is_an_offence() {
    let offences = offences_of("fn view() { let _ = (div().id(\"row\"), div().id(\"row\")); }");
    assert_eq!(offences.len(), 1, "{offences:?}");
}

#[test]
fn track_caller_helper_with_two_labels_is_an_offence() {
    let offences = offences_of(
        "#[track_caller] fn header() -> Div { div().child(Label::new(a)).child(Label::new(b)) }          fn view() { let _ = header(); }",
    );
    assert_eq!(offences.len(), 1, "{offences:?}");
}

#[test]
fn constant_link_id_in_loop_is_an_offence() {
    let offences = offences_of("fn view() { for _ in 0..3 { let _ = Link::new(\"row\"); } }");
    assert_eq!(offences.len(), 1, "{offences:?}");
}

#[test]
fn duplicate_element_id_name_literal_is_an_offence() {
    let offences = offences_of(
        "fn view() { let _ = (div().id(ElementId::Name(\"row\".into())),          div().id(ElementId::Name(\"row\".into()))); }",
    );
    assert_eq!(offences.len(), 1, "{offences:?}");
}

#[test]
fn allowlist_entry_does_not_cover_a_new_line() {
    let parsed =
        syn::parse_file("fn view() { let _ = (div().id(\"map-go\"), div().id(\"map-go\")); }")
            .expect("parse snippet");
    let mut scan = Scan::default();
    scan_file(
        "frontend/lab/src/seed_map/controls/toolbar.rs",
        &parsed,
        &mut scan,
    );
    assert_eq!(offences(&scan).len(), 1);
}

fn offences_of(source: &str) -> Vec<String> {
    let parsed = syn::parse_file(source).expect("parse snippet");
    let mut scan = Scan::default();
    scan_file("frontend/app/src/example.rs", &parsed, &mut scan);
    offences(&scan)
}

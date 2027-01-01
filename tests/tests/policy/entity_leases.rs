// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

#[path = "entity_leases/binding.rs"]
mod binding;
#[path = "entity_leases/scanner.rs"]
mod scanner;

use std::fs;
use std::path::{Path, PathBuf};

use scanner::offences_in;

#[test]
fn frontend_code_never_synchronously_updates_the_entity_it_leases() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    collect_rust_files(&root.join("frontend"), &mut files);
    files.sort();
    let mut scanned = 0;
    let mut offences = Vec::new();
    for file in &files {
        let relative = file
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let source = fs::read_to_string(file).expect("read frontend source");
        let parsed = syn::parse_file(&source).expect("parse frontend source");
        scanned += 1;
        offences.extend(offences_in(&relative, &parsed));
    }
    assert!(scanned > 0, "scanned no frontend files");
    assert!(
        offences.is_empty(),
        "frontend code synchronously updates an entity it already leases:\n{}",
        offences.join("\n")
    );
}

#[test]
fn updating_another_entity_from_a_listener_is_allowed() {
    let source = r#"
        fn view(cx: &mut Context<Self>) {
            button.on_click(cx.listener(|view, _, _, cx| {
                view.panel.update(cx, |panel, cx| panel.refresh(cx));
            }));
        }
    "#;
    assert!(offences_from(source).is_empty());
}

#[test]
fn deferring_the_update_of_the_listener_entity_is_allowed() {
    let source = r#"
        fn view(cx: &mut Context<Self>, window: &mut Window) {
            let weak = cx.weak_entity();
            button.on_click(cx.listener(move |_, _, window, cx| {
                let deferred = weak.clone();
                cx.defer_in(window, move |_, _, cx| {
                    deferred.update(cx, |view, _| view.refresh());
                });
                let built = weak.clone();
                open_quiet_dialog(window, cx, move |dialog, _, cx| {
                    built.update(cx, |view, _| view.refresh());
                    dialog
                });
            }));
        }
    "#;
    assert!(offences_from(source).is_empty());
}

#[test]
fn a_free_click_handler_may_update_the_owner_directly() {
    let source = r#"
        fn view(cx: &mut Context<Self>) {
            let weak = cx.weak_entity();
            button.on_click(move |_, _, cx| {
                weak.update(cx, |view, _| view.refresh());
            });
        }
    "#;
    assert!(offences_from(source).is_empty());
}

#[test]
fn a_shadowing_listener_parameter_is_not_the_captured_self_handle() {
    let source = r#"
        fn render(cx: &mut Context<Self>) {
            let view = cx.entity();
            button.on_click(cx.listener(|view, _, _, cx| {
                view.panel.update(cx, |panel, _| panel.refresh());
            }));
        }
    "#;
    assert!(offences_from(source).is_empty());
}

#[test]
fn a_direct_self_update_inside_a_listener_is_an_offence() {
    let source = r#"
        fn view(cx: &mut Context<Self>) {
            button.on_click(cx.listener(|_, _, _, cx| {
                cx.weak_entity().update(cx, |view, _| view.refresh());
            }));
        }
    "#;
    assert_eq!(offences_from(source).len(), 1);
}

#[test]
fn a_captured_self_handle_updated_from_a_listener_is_an_offence() {
    let source = r#"
        fn view(cx: &mut Context<Self>) {
            let handle = cx.entity();
            button.on_click(cx.listener(move |_, _, _, cx| {
                let _ = handle.update(cx, |view, _| view.refresh());
            }));
        }
    "#;
    assert_eq!(offences_from(source).len(), 1);
}

#[test]
fn a_self_handle_created_inside_a_listener_is_an_offence() {
    let source = r#"
        fn view(cx: &mut Context<Self>) {
            button.on_click(cx.listener(|_, _, _, cx| {
                let weak = cx.weak_entity();
                weak.update(cx, |view, _| view.refresh());
            }));
        }
    "#;
    assert_eq!(offences_from(source).len(), 1);
}

#[test]
fn a_helper_method_updating_its_own_entity_is_an_offence() {
    let source = r#"
        impl View {
            fn open_all(&mut self, cx: &mut Context<Self>) {
                let view = cx.entity();
                view.update(cx, |view, _| view.refresh());
            }
        }
    "#;
    assert_eq!(offences_from(source).len(), 1);
}

#[test]
fn a_helper_updating_a_handle_argument_is_an_offence() {
    let source = r#"
        impl View {
            fn persist(root: &Entity<Self>, cx: &mut App) {
                root.update(cx, |view, _| view.refresh());
            }
            fn view(cx: &mut Context<Self>) {
                let handle = cx.entity();
                button.on_click(cx.listener(move |_, _, _, cx| {
                    Self::persist(&handle, cx);
                }));
            }
        }
    "#;
    assert_eq!(offences_from(source).len(), 1);
}

#[test]
fn a_helper_that_never_updates_its_handle_argument_is_allowed() {
    let source = r#"
        impl View {
            fn inspect(root: &Entity<Self>, cx: &App) {
                let _ = root.read(cx);
            }
            fn view(cx: &mut Context<Self>) {
                let handle = cx.entity();
                button.on_click(cx.listener(move |_, _, _, cx| {
                    Self::inspect(&handle, cx);
                }));
            }
        }
    "#;
    assert!(offences_from(source).is_empty());
}

#[test]
fn a_handle_created_inside_an_immediate_closure_is_an_offence() {
    let source = r#"
        fn view(cx: &mut Context<Self>) {
            button.on_click(cx.listener(|_, _, _, cx| {
                [0, 1].into_iter().for_each(|_| {
                    let weak = cx.weak_entity();
                    weak.update(cx, |view, _| view.refresh());
                });
            }));
        }
    "#;
    assert_eq!(offences_from(source).len(), 1);
}

#[test]
fn a_captured_handle_updated_inside_an_immediate_closure_is_an_offence() {
    let source = r#"
        fn view(cx: &mut Context<Self>) {
            let handle = cx.entity();
            button.on_click(cx.listener(move |_, _, _, cx| {
                [0, 1].iter().any(|_| handle.update(cx, |view, _| view.refresh()).is_ok());
            }));
        }
    "#;
    assert_eq!(offences_from(source).len(), 1);
}

#[test]
fn an_owner_handle_stored_in_a_struct_field_is_an_offence() {
    let source = r#"
        struct State {
            owner: WeakEntity<Self>,
            panel: Entity<Panel>,
        }
        fn view(cx: &mut Context<Self>) {
            let state = State {
                owner: cx.weak_entity(),
                panel: cx.new(|cx| Panel::new(cx)),
            };
            button.on_click(cx.listener(move |_, _, _, cx| {
                state.panel.update(cx, |panel, _| panel.refresh());
                state.owner.update(cx, |view, _| view.refresh());
            }));
        }
    "#;
    assert_eq!(offences_from(source).len(), 1);
}

#[test]
fn an_alias_of_a_stored_owner_handle_is_an_offence() {
    let source = r#"
        struct State {
            owner: WeakEntity<Self>,
        }
        fn view(cx: &mut Context<Self>) {
            let state = State {
                owner: cx.weak_entity(),
            };
            let owner = state.owner.clone();
            button.on_click(cx.listener(move |_, _, _, cx| {
                owner.update(cx, |view, _| view.refresh());
            }));
        }
    "#;
    assert_eq!(offences_from(source).len(), 1);
}

#[test]
fn a_processor_updating_the_entity_it_leases_is_an_offence() {
    let source = r#"
        fn view(cx: &mut Context<Self>) {
            let handle = cx.entity().downgrade();
            input.on_input(cx.processor(move |_, _, _, cx| {
                handle.update_in(cx, |view, _, _| view.refresh());
            }));
        }
    "#;
    assert_eq!(offences_from(source).len(), 1);
}

fn offences_from(source: &str) -> Vec<String> {
    let parsed = syn::parse_file(source).expect("parse snippet");
    offences_in("frontend/app/src/example.rs", &parsed)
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

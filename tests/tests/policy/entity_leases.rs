// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Block, Expr, ExprClosure, ExprMethodCall, Pat};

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

fn offences_in(file: &str, parsed: &syn::File) -> Vec<String> {
    let mut offences = Vec::new();
    let mut visitor = FunctionVisitor {
        file,
        offences: &mut offences,
    };
    visitor.visit_file(parsed);
    offences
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

struct FunctionVisitor<'a> {
    file: &'a str,
    offences: &'a mut Vec<String>,
}

impl FunctionVisitor<'_> {
    fn scan(&mut self, block: &Block) {
        let mut collector = HandleCollector::new(HashSet::new());
        collector.visit_block(block);
        let handles = collector.handles;
        let mut body = CallbackBody {
            file: self.file,
            handles: handles.clone(),
            offences: self.offences,
        };
        body.visit_block(block);
        let mut scanner = CallbackScanner {
            file: self.file,
            handles,
            offences: self.offences,
        };
        scanner.visit_block(block);
    }
}

impl<'ast> Visit<'ast> for FunctionVisitor<'_> {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        self.scan(&node.block);
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        self.scan(&node.block);
    }
}

struct HandleCollector {
    handles: HashSet<String>,
}

impl HandleCollector {
    fn new(handles: HashSet<String>) -> Self {
        Self { handles }
    }
}

impl<'ast> Visit<'ast> for HandleCollector {
    fn visit_local(&mut self, node: &'ast syn::Local) {
        if let Some(init) = &node.init
            && is_self_handle(&init.expr, &self.handles)
        {
            collect_pattern(&node.pat, &mut self.handles);
        }
        visit::visit_local(self, node);
    }

    fn visit_expr_assign(&mut self, node: &'ast syn::ExprAssign) {
        if is_self_handle(&node.right, &self.handles)
            && let Expr::Path(path) = &*node.left
            && let Some(ident) = path.path.get_ident()
        {
            self.handles.insert(ident.to_string());
        }
        visit::visit_expr_assign(self, node);
    }

    fn visit_expr_closure(&mut self, _: &'ast ExprClosure) {}

    fn visit_expr_async(&mut self, _: &'ast syn::ExprAsync) {}
}

struct CallbackScanner<'a> {
    file: &'a str,
    handles: HashSet<String>,
    offences: &'a mut Vec<String>,
}

impl CallbackScanner<'_> {
    fn scan_callback(&mut self, closure: &ExprClosure) {
        let mut handles = self.handles.clone();
        for input in &closure.inputs {
            remove_pattern(input, &mut handles);
        }
        let mut collector = HandleCollector::new(handles);
        collector.visit_expr(&closure.body);
        let mut callback = CallbackBody {
            file: self.file,
            handles: collector.handles,
            offences: self.offences,
        };
        callback.visit_expr(&closure.body);
    }
}

impl<'ast> Visit<'ast> for CallbackScanner<'_> {
    fn visit_expr_method_call(&mut self, node: &'ast ExprMethodCall) {
        if matches!(node.method.to_string().as_str(), "listener" | "processor")
            && let Some(Expr::Closure(closure)) = node.args.first()
        {
            self.scan_callback(closure);
        }
        visit::visit_expr_method_call(self, node);
    }
}

struct CallbackBody<'a> {
    file: &'a str,
    handles: HashSet<String>,
    offences: &'a mut Vec<String>,
}

impl<'ast> Visit<'ast> for CallbackBody<'_> {
    fn visit_expr_method_call(&mut self, node: &'ast ExprMethodCall) {
        if matches!(node.method.to_string().as_str(), "update" | "update_in")
            && is_self_handle(&node.receiver, &self.handles)
        {
            self.offences.push(format!(
                "{}:{}: sync callback or method re-enters an entity it already leases; defer the work first",
                self.file,
                node.span().start().line
            ));
        }
        visit::visit_expr_method_call(self, node);
    }

    fn visit_expr_closure(&mut self, _: &'ast ExprClosure) {}

    fn visit_expr_async(&mut self, _: &'ast syn::ExprAsync) {}
}

fn is_self_handle(expr: &Expr, handles: &HashSet<String>) -> bool {
    match expr {
        Expr::Path(path) => path
            .path
            .get_ident()
            .is_some_and(|ident| handles.contains(&ident.to_string())),
        Expr::Paren(paren) => is_self_handle(&paren.expr, handles),
        Expr::Group(group) => is_self_handle(&group.expr, handles),
        Expr::MethodCall(call) => match call.method.to_string().as_str() {
            "entity" | "weak_entity" => true,
            "clone" | "downgrade" | "upgrade" => is_self_handle(&call.receiver, handles),
            _ => false,
        },
        _ => false,
    }
}

fn collect_pattern(pat: &Pat, handles: &mut HashSet<String>) {
    match pat {
        Pat::Ident(ident) => {
            handles.insert(ident.ident.to_string());
        }
        Pat::Paren(paren) => collect_pattern(&paren.pat, handles),
        Pat::Reference(reference) => collect_pattern(&reference.pat, handles),
        Pat::Slice(slice) => slice
            .elems
            .iter()
            .for_each(|pat| collect_pattern(pat, handles)),
        Pat::Struct(structure) => structure
            .fields
            .iter()
            .for_each(|field| collect_pattern(&field.pat, handles)),
        Pat::Tuple(tuple) => tuple
            .elems
            .iter()
            .for_each(|pat| collect_pattern(pat, handles)),
        Pat::TupleStruct(tuple) => tuple
            .elems
            .iter()
            .for_each(|pat| collect_pattern(pat, handles)),
        Pat::Type(typed) => collect_pattern(&typed.pat, handles),
        _ => {}
    }
}

fn remove_pattern(pat: &Pat, handles: &mut HashSet<String>) {
    match pat {
        Pat::Ident(ident) => {
            handles.remove(&ident.ident.to_string());
        }
        Pat::Paren(paren) => remove_pattern(&paren.pat, handles),
        Pat::Reference(reference) => remove_pattern(&reference.pat, handles),
        Pat::Slice(slice) => slice
            .elems
            .iter()
            .for_each(|pat| remove_pattern(pat, handles)),
        Pat::Struct(structure) => structure
            .fields
            .iter()
            .for_each(|field| remove_pattern(&field.pat, handles)),
        Pat::Tuple(tuple) => tuple
            .elems
            .iter()
            .for_each(|pat| remove_pattern(pat, handles)),
        Pat::TupleStruct(tuple) => tuple
            .elems
            .iter()
            .for_each(|pat| remove_pattern(pat, handles)),
        Pat::Type(typed) => remove_pattern(&typed.pat, handles),
        _ => {}
    }
}

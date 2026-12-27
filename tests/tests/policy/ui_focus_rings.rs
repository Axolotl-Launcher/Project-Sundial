// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Rejects direct UI misuse that clips outward focus rings or bypasses the
//! quiet dialog helpers. Broad clipping growth is tracked by the ratchet.

use std::fs;
use std::path::{Path, PathBuf};

use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Expr, ExprCall, ExprLit, ExprMethodCall, ExprStruct, FieldValue, Lit, LitBool, Member};

const WORKSPACE_ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
/// The only functions allowed to open a raw dialog: the quiet dialog
/// helpers themselves and the fullscreen image preview. A raw call anywhere
/// else, including elsewhere in these files, is an offence.
const RAW_DIALOG_SITES: [(&str, &str); 3] = [
    ("frontend/ui/src/overlays.rs", "open_quiet_dialog"),
    ("frontend/ui/src/overlays.rs", "open_quiet_confirmation"),
    ("frontend/content-render/src/image_preview.rs", "open"),
];
const CLIPPING_METHODS: [&str; 6] = [
    "overflow_hidden",
    "overflow_y_scrollbar",
    "overflow_y_scroll",
    "overflow_x_scrollbar",
    "overflow_x_scroll",
    "overflow_scroll",
];
const FOCUS_METHODS: [&str; 3] = ["focus_visible", "focus_ring_style", "focus_ring"];
const FOCUSABLE_ROOTS: [&str; 41] = [
    "Button",
    "Input",
    "Checkbox",
    "Switch",
    "QuietSwitch",
    "SelectState",
    "QuietMenu",
    "QuietFilterMenu",
    "library",
    "primary_button",
    "secondary_button",
    "compact_secondary_button",
    "launch_button",
    "add_button",
    "play_button",
    "prepend_icon_button",
    "tonal_button",
    "glass_button",
    "outlined_button",
    "icon_button",
    "square_icon_button",
    "filled_icon_button",
    "active_filter_button",
    "filter_button",
    "quiet_dropdown",
    "quiet_popover",
    "quiet_view_popover",
    "compact_select",
    "active_select",
    "text_input",
    "search_input",
    "bare_search_input",
    "quiet_checkbox",
    "quiet_row_checkbox",
    "drawer_action",
    "card_action",
    "card_action_shape",
    "capsule_count",
    "capsule_next",
    "file_action",
    "checkout_action",
];
const RAW_DIALOG_METHODS: [&str; 2] = ["open_dialog", "open_alert_dialog"];

#[test]
fn frontend_controls_keep_outward_focus_rings() {
    let root = Path::new(WORKSPACE_ROOT).join("frontend");
    let mut offences = Vec::new();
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
        offences.extend(offences_in(&relative, &parsed));
    }

    assert!(scanned > 0, "scanned no frontend files");
    assert!(
        offences.is_empty(),
        "frontend focus-ring or dialog helper misuse:\n{}",
        offences.join("\n")
    );
}

fn offences_in(file: &str, parsed: &syn::File) -> Vec<String> {
    let mut offences = Vec::new();
    let mut visitor = FocusRingVisitor {
        file,
        functions: Vec::new(),
        offences: &mut offences,
    };
    visitor.visit_file(parsed);
    offences
}

#[test]
fn clipping_on_button_helpers_is_an_offence() {
    for helper in [
        "tonal_button",
        "prepend_icon_button",
        "glass_button",
        "launch_button",
        "add_button",
        "play_button",
        "outlined_button",
        "filled_icon_button",
        "active_filter_button",
        "filter_button",
    ] {
        let source = format!("fn view() {{ let _ = {helper}(id).overflow_hidden(); }}");
        let parsed = syn::parse_file(&source).expect("parse snippet");
        let offences = offences_in("frontend/app/src/example.rs", &parsed);
        assert_eq!(offences.len(), 1, "{helper}: {offences:?}");
    }
}

#[test]
fn clipping_on_focusable_helpers_is_an_offence() {
    for helper in [
        "compact_select",
        "active_select",
        "text_input",
        "search_input",
        "bare_search_input",
        "quiet_checkbox",
        "quiet_row_checkbox",
        "drawer_action",
        "card_action",
        "card_action_shape",
        "capsule_count",
        "capsule_next",
        "file_action",
        "checkout_action",
    ] {
        let source = format!("fn view() {{ let _ = {helper}(id).overflow_hidden(); }}");
        let parsed = syn::parse_file(&source).expect("parse snippet");
        let offences = offences_in("frontend/ui/src/example.rs", &parsed);
        assert_eq!(offences.len(), 1, "{helper}: {offences:?}");
    }
}

#[test]
fn raw_dialog_outside_helper_functions_is_an_offence() {
    let source =
        "fn sneaky(window: &mut Window, cx: &mut App) { window.open_dialog(cx, |_, _, _| {}); }";
    let parsed = syn::parse_file(source).expect("parse snippet");
    for file in [
        "frontend/ui/src/overlays.rs",
        "frontend/content-render/src/image_preview.rs",
    ] {
        let offences = offences_in(file, &parsed);
        assert_eq!(offences.len(), 1, "{file}: {offences:?}");
    }
}

#[test]
fn raw_dialog_inside_helper_functions_is_allowed() {
    for (file, function) in RAW_DIALOG_SITES {
        let source = format!(
            "fn {function}(window: &mut Window, cx: &mut App) {{ window.open_dialog(cx, |_, _, _| {{}}); }}"
        );
        let parsed = syn::parse_file(&source).expect("parse snippet");
        let offences = offences_in(file, &parsed);
        assert!(offences.is_empty(), "{file}::{function}: {offences:?}");
    }
}

#[test]
fn raw_dialog_in_nested_function_is_an_offence() {
    for nested in ["sneaky", "open_quiet_dialog"] {
        let source = format!(
            "fn open_quiet_dialog(window: &mut Window, cx: &mut App) {{ \
             fn {nested}(window: &mut Window, cx: &mut App) {{ window.open_dialog(cx, |_, _, _| {{}}); }} \
             {nested}(window, cx); }}"
        );
        let parsed = syn::parse_file(&source).expect("parse snippet");
        let offences = offences_in("frontend/ui/src/overlays.rs", &parsed);
        assert_eq!(offences.len(), 1, "nested {nested}: {offences:?}");
    }
}

#[test]
fn qualified_raw_dialog_outside_helper_functions_is_an_offence() {
    let source = "fn sneaky(window: &mut Window, cx: &mut App) { \
                  WindowExt::open_dialog(window, cx, |_, _, _| {}); }";
    let parsed = syn::parse_file(source).expect("parse snippet");
    let offences = offences_in("frontend/ui/src/overlays.rs", &parsed);
    assert_eq!(offences.len(), 1, "{offences:?}");
}

#[test]
fn qualified_raw_dialog_inside_helper_functions_is_allowed() {
    let source = "fn open_quiet_dialog(window: &mut Window, cx: &mut App) { \
                  WindowExt::open_dialog(window, cx, |_, _, _| {}); }";
    let parsed = syn::parse_file(source).expect("parse snippet");
    let offences = offences_in("frontend/ui/src/overlays.rs", &parsed);
    assert!(offences.is_empty(), "{offences:?}");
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

struct FocusRingVisitor<'a> {
    file: &'a str,
    functions: Vec<String>,
    offences: &'a mut Vec<String>,
}

impl FocusRingVisitor<'_> {
    fn raw_dialog_allowed(&self) -> bool {
        // Only a call directly in an approved helper counts. A nested
        // function inside the helper (even one reusing the helper's name)
        // is a different function and stays an offence.
        self.functions.len() == 1
            && RAW_DIALOG_SITES.contains(&(self.file, self.functions[0].as_str()))
    }

    fn check_raw_dialog(&mut self, name: &str, line: usize) {
        if !self.raw_dialog_allowed() && RAW_DIALOG_METHODS.contains(&name) {
            self.offence(line, &format!("{name}() bypasses the quiet dialog helpers"));
        }
    }

    fn offence(&mut self, line: usize, message: &str) {
        self.offences
            .push(format!("{}:{}: {message}", self.file, line));
    }
}

impl<'ast> Visit<'ast> for FocusRingVisitor<'_> {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        self.functions.push(node.sig.ident.to_string());
        visit::visit_item_fn(self, node);
        self.functions.pop();
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        self.functions.push(node.sig.ident.to_string());
        visit::visit_impl_item_fn(self, node);
        self.functions.pop();
    }

    fn visit_trait_item_fn(&mut self, node: &'ast syn::TraitItemFn) {
        self.functions.push(node.sig.ident.to_string());
        visit::visit_trait_item_fn(self, node);
        self.functions.pop();
    }

    fn visit_expr_method_call(&mut self, node: &'ast ExprMethodCall) {
        let method = node.method.to_string();
        let line = node.method.span().start().line;
        if method == "focus_ring" && has_false_argument(&node.args) {
            self.offence(line, "focus_ring(false) disables keyboard focus feedback");
        }
        if CLIPPING_METHODS.contains(&method.as_str()) && chain_is_focusable(&node.receiver) {
            self.offence(
                line,
                &format!(".{method}() clips a focusable control's outward focus ring"),
            );
        }
        self.check_raw_dialog(&method, line);
        visit::visit_expr_method_call(self, node);
    }

    fn visit_expr_call(&mut self, node: &'ast ExprCall) {
        // Qualified trait-function syntax (WindowExt::open_dialog(window, ..))
        // is a plain call, not a method call, and must not evade the gate.
        let called = match &*node.func {
            Expr::Path(path) => path.path.segments.last().map(|segment| &segment.ident),
            _ => None,
        };
        if let Some(ident) = called {
            self.check_raw_dialog(&ident.to_string(), ident.span().start().line);
        }
        visit::visit_expr_call(self, node);
    }

    fn visit_expr_struct(&mut self, node: &'ast ExprStruct) {
        for field in node
            .fields
            .iter()
            .filter(|field| disables_focus_ring(field))
        {
            self.offence(
                field.span().start().line,
                "focus_ring_enabled: false disables keyboard focus feedback",
            );
        }
        visit::visit_expr_struct(self, node);
    }
}

fn disables_focus_ring(field: &FieldValue) -> bool {
    let Member::Named(name) = &field.member else {
        return false;
    };
    name == "focus_ring_enabled" && is_false_literal(&field.expr)
}

fn is_false_literal(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::Lit(ExprLit {
            lit: Lit::Bool(LitBool { value: false, .. }),
            ..
        })
    )
}

fn has_false_argument(args: &syn::punctuated::Punctuated<Expr, syn::Token![,]>) -> bool {
    args.iter().any(is_false_literal)
}

fn chain_is_focusable(expr: &Expr) -> bool {
    match expr {
        Expr::MethodCall(call) => {
            let method = call.method.to_string();
            FOCUS_METHODS.contains(&method.as_str()) || chain_is_focusable(&call.receiver)
        }
        Expr::Call(call) => call_is_focusable(call),
        Expr::Path(path) => path_is_focusable(&path.path),
        Expr::Paren(paren) => chain_is_focusable(&paren.expr),
        Expr::Try(try_expr) => chain_is_focusable(&try_expr.expr),
        Expr::Field(field) => chain_is_focusable(&field.base),
        _ => false,
    }
}

fn call_is_focusable(call: &ExprCall) -> bool {
    match &*call.func {
        Expr::Path(path) => path_is_focusable(&path.path),
        other => chain_is_focusable(other),
    }
}

fn path_is_focusable(path: &syn::Path) -> bool {
    path.segments.iter().any(|segment| {
        let name = segment.ident.to_string();
        FOCUSABLE_ROOTS.contains(&name.as_str())
    })
}

// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use proc_macro2::{TokenStream, TokenTree};
use syn::visit::Visit;
use syn::{Expr, ExprCall, ExprMethodCall, ItemConst, ItemStatic, Lit, Type};

const WORKSPACE_ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
const FRONTEND_SOURCES: &str = "frontend/app/src";
const SOURCE_CATALOG: &str = "shared/i18n/locales/en-US.json";

struct Literal {
    value: String,
    file: PathBuf,
    line: usize,
    admission: bool,
}

#[test]
fn every_message_key_literal_exists_in_the_source_catalog() {
    let catalog = source_catalog();
    assert!(catalog.keys().all(|key| starts_with_letter(key)));
    let literals = frontend_literals();
    let found = literals
        .iter()
        .filter(|literal| is_message_key(&literal.value) && !literal.admission)
        .collect::<Vec<_>>();
    assert!(
        found.len() > 100,
        "scanned only {} message-key literals; the path logic is wrong",
        found.len()
    );

    let missing = found
        .iter()
        .filter(|literal| !catalog.contains_key(&literal.value))
        .map(|literal| offender(literal))
        .collect::<Vec<_>>();
    assert!(
        missing.is_empty(),
        "message keys absent from {SOURCE_CATALOG}:\n{}",
        missing.join("\n")
    );
}

#[test]
fn version_numbers_and_duration_labels_are_not_message_keys() {
    for value in ["1.21.6", "0.128.1", "4.1h"] {
        assert!(!is_message_key(value));
    }
    assert!(is_message_key("modpacks.version.1-21"));
}

#[test]
fn admission_keys_are_only_identified_by_ui_key_or_settings_calls() {
    let literals = frontend_literals();
    let admitted = literals
        .iter()
        .filter(|literal| literal.admission)
        .map(|literal| literal.value.as_str())
        .collect::<Vec<_>>();
    assert!(
        !admitted.is_empty(),
        "no admission literals found; the exemption logic is wrong"
    );
    let misused = admitted
        .iter()
        .filter(|value| value.contains(".label") || value.contains(".title"))
        .collect::<Vec<_>>();
    assert!(
        misused.is_empty(),
        "these look like messages typed as admission keys: {misused:?}"
    );
}

fn offender(literal: &Literal) -> String {
    format!(
        "{}:{}: {}",
        literal.file.display(),
        literal.line,
        literal.value
    )
}

fn source_catalog() -> BTreeMap<String, String> {
    let path = Path::new(WORKSPACE_ROOT).join(SOURCE_CATALOG);
    let bytes = fs::read(&path).expect("read the source catalog");
    serde_json::from_slice(&bytes).expect("parse the source catalog")
}

fn frontend_literals() -> Vec<Literal> {
    let root = Path::new(WORKSPACE_ROOT).join(FRONTEND_SOURCES);
    assert!(
        root.is_dir(),
        "frontend source root missing: {}",
        root.display()
    );
    let mut literals = Vec::new();
    for file in rust_files(&root).expect("read the frontend source tree") {
        collect_file(&file, &mut literals);
    }
    literals
}

fn rust_files(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == "target" || name == "node_modules" {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            found.extend(rust_files(&path)?);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
    Ok(found)
}

fn collect_file(path: &Path, literals: &mut Vec<Literal>) {
    let text = fs::read_to_string(path).expect("read a frontend source file");
    let file = syn::parse_file(&text).expect("parse a frontend source file");
    let mut visitor = LiteralVisitor {
        file: path.to_path_buf(),
        literals,
        admission: false,
    };
    visitor.visit_file(&file);
}

struct LiteralVisitor<'a> {
    file: PathBuf,
    literals: &'a mut Vec<Literal>,
    admission: bool,
}

impl Visit<'_> for LiteralVisitor<'_> {
    fn visit_attribute(&mut self, attribute: &syn::Attribute) {
        if attribute.path().is_ident("path") {
            return;
        }
        syn::visit::visit_attribute(self, attribute);
    }

    fn visit_item_const(&mut self, item: &ItemConst) {
        if admission_slot(&item.ident, &item.ty) {
            return;
        }
        syn::visit::visit_item_const(self, item);
    }

    fn visit_item_static(&mut self, item: &ItemStatic) {
        if admission_slot(&item.ident, &item.ty) {
            return;
        }
        syn::visit::visit_item_static(self, item);
    }

    fn visit_expr_call(&mut self, call: &ExprCall) {
        let submit_settings =
            matches!(call.func.as_ref(), Expr::Path(path) if path.path.is_ident("submit_settings"));
        if !submit_settings {
            syn::visit::visit_expr_call(self, call);
            return;
        }
        self.visit_expr(&call.func);
        self.visit_admission_argument(call.args.first());
        for argument in call.args.iter().skip(1) {
            self.visit_expr(argument);
        }
    }

    fn visit_expr_method_call(&mut self, call: &ExprMethodCall) {
        if call.method != "submit_settings" {
            syn::visit::visit_expr_method_call(self, call);
            return;
        }
        self.visit_expr(&call.receiver);
        self.visit_admission_argument(call.args.first());
        for argument in call.args.iter().skip(1) {
            self.visit_expr(argument);
        }
    }

    fn visit_macro(&mut self, invocation: &syn::Macro) {
        collect_token_literals(invocation.tokens.clone(), &self.file, self.literals);
    }

    fn visit_lit(&mut self, literal: &Lit) {
        if let Lit::Str(text) = literal {
            self.literals.push(Literal {
                value: text.value(),
                file: self.file.clone(),
                line: text.span().start().line,
                admission: self.admission,
            });
        }
    }
}

impl LiteralVisitor<'_> {
    fn visit_admission_argument(&mut self, argument: Option<&Expr>) {
        let Some(argument) = argument else {
            return;
        };
        let saved = self.admission;
        self.admission = true;
        self.visit_expr(argument);
        self.admission = saved;
    }
}

fn admission_slot(ident: &syn::Ident, ty: &Type) -> bool {
    ident.to_string().ends_with("_ID") || is_ui_key(ty)
}

fn is_ui_key(ty: &Type) -> bool {
    matches!(ty, Type::Path(path) if path.path.is_ident("UiKey"))
}

fn collect_token_literals(tokens: TokenStream, file: &Path, literals: &mut Vec<Literal>) {
    for token in tokens {
        match token {
            TokenTree::Group(group) => {
                collect_token_literals(group.stream(), file, literals);
            }
            TokenTree::Literal(literal) => {
                push_token_literal(literal, file, literals);
            }
            TokenTree::Ident(_) | TokenTree::Punct(_) => {}
        }
    }
}

fn push_token_literal(literal: proc_macro2::Literal, file: &Path, literals: &mut Vec<Literal>) {
    if let Lit::Str(text) = Lit::new(literal) {
        literals.push(Literal {
            value: text.value(),
            file: file.to_path_buf(),
            line: text.span().start().line,
            admission: false,
        });
    }
}

fn is_message_key(value: &str) -> bool {
    let mut segments = value.split('.');
    let Some(first) = segments.next() else {
        return false;
    };
    if !starts_with_letter(first) || !segment(first) || segments.clone().count() == 0 {
        return false;
    }
    segments.all(segment)
}

fn starts_with_letter(text: &str) -> bool {
    text.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
}

fn segment(text: &str) -> bool {
    let mut bytes = text.bytes();
    bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{HashMap, HashSet};

use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Expr, ExprCall, ExprMethodCall, Pat, Signature};

use super::syntax::{
    called_name, collect_path_names, constructor, flatten_chain, receiver_is_iteration,
    receiver_method_name, string_literal, type_names,
};

const ITERATION_METHODS: [&str; 5] = ["map", "filter_map", "flat_map", "for_each", "inspect"];
const ID_CONSTRUCTORS: [&str; 5] = ["Button", "Checkbox", "Switch", "QuietSwitch", "Link"];
const ID_FIRST_ARG_HELPERS: [&str; 24] = [
    "primary_button",
    "secondary_button",
    "compact_secondary_button",
    "tonal_button",
    "glass_button",
    "outlined_button",
    "add_button",
    "play_button",
    "icon_button",
    "square_icon_button",
    "filled_icon_button",
    "active_filter_button",
    "filter_button",
    "drawer_action",
    "card_action",
    "file_action",
    "checkout_action",
    "capsule_count",
    "capsule_next",
    "instance_card",
    "cart_row",
    "cart_progress_row",
    "quiet_checkbox",
    "quiet_row_checkbox",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SiteKind {
    LabelWithoutId,
    ConstantId(String),
}

#[derive(Clone, Debug)]
pub(crate) struct Site {
    pub(crate) file: String,
    pub(crate) line: usize,
    pub(crate) kind: SiteKind,
    pub(crate) function: Option<String>,
    pub(crate) in_iteration: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct FunctionInfo {
    pub(crate) file: String,
    pub(crate) name: String,
    pub(crate) id_param_used: bool,
    pub(crate) track_caller: bool,
}

#[derive(Default)]
pub(crate) struct Scan {
    pub(crate) sites: Vec<Site>,
    pub(crate) functions: Vec<FunctionInfo>,
    pub(crate) call_counts: HashMap<(String, String), usize>,
    pub(crate) crate_call_counts: HashMap<(String, String), usize>,
    pub(crate) iteration_calls: HashSet<(String, String)>,
    pub(crate) crate_iteration_calls: HashSet<(String, String)>,
    pub(crate) iteration_call_sites: Vec<(String, usize, String)>,
}

pub(crate) fn describe(kind: &SiteKind) -> String {
    match kind {
        SiteKind::LabelWithoutId => {
            "Label::new without .id(...) keeps its call-site element id".to_owned()
        }
        SiteKind::ConstantId(id) => format!("constant element id {id:?}"),
    }
}

fn id_params(signature: &Signature) -> Vec<String> {
    signature
        .inputs
        .iter()
        .filter_map(|input| match input {
            syn::FnArg::Typed(typed) => Some(typed),
            syn::FnArg::Receiver(_) => None,
        })
        .filter_map(|typed| match &*typed.pat {
            Pat::Ident(ident) => Some((ident.ident.to_string(), typed)),
            _ => None,
        })
        .filter(|(name, typed)| {
            ["id", "index", "key", "slot"].contains(&name.as_str())
                || type_names(&typed.ty).contains("ElementId")
        })
        .map(|(name, _)| name)
        .collect()
}

pub(crate) fn scan_file(file: &str, parsed: &syn::File, scan: &mut Scan) {
    let mut visitor = SiteVisitor {
        file,
        scan,
        functions: Vec::new(),
        iteration_depth: 0,
        recorded: HashSet::new(),
    };
    visitor.visit_file(parsed);
}

struct FunctionContext {
    name: String,
    id_params: Vec<String>,
    id_param_used: bool,
    track_caller: bool,
}

struct SiteVisitor<'a> {
    file: &'a str,
    scan: &'a mut Scan,
    functions: Vec<FunctionContext>,
    iteration_depth: usize,
    recorded: HashSet<(usize, usize, String)>,
}

impl SiteVisitor<'_> {
    fn record(&mut self, line: usize, column: usize, kind: SiteKind) {
        let key = (line, column, describe(&kind));
        if !self.recorded.insert(key) {
            return;
        }
        self.scan.sites.push(Site {
            file: self.file.to_owned(),
            line,
            kind,
            function: self.functions.last().map(|context| context.name.clone()),
            in_iteration: self.iteration_depth > 0,
        });
    }

    fn note_id_argument(&mut self, expr: &Expr) {
        let mut names = Vec::new();
        collect_path_names(expr, &mut names);
        if let Some(context) = self.functions.last_mut()
            && names.iter().any(|name| context.id_params.contains(name))
        {
            context.id_param_used = true;
        }
    }

    fn enter_function(&mut self, signature: &Signature, attrs: &[syn::Attribute]) {
        let id_params = id_params(signature);
        let track_caller = attrs
            .iter()
            .any(|attr| attr.path().is_ident("track_caller"));
        self.functions.push(FunctionContext {
            name: signature.ident.to_string(),
            id_params,
            id_param_used: false,
            track_caller,
        });
    }

    fn leave_function(&mut self) {
        if let Some(context) = self.functions.pop() {
            self.scan.functions.push(FunctionInfo {
                file: self.file.to_owned(),
                name: context.name,
                id_param_used: context.id_param_used,
                track_caller: context.track_caller,
            });
        }
    }

    fn check_call(&mut self, call: &ExprCall, chain_has_id: bool) {
        let Some((type_name, method)) = constructor(call) else {
            self.check_helper_call(call);
            return;
        };
        if type_name == "Label" && method == "new" {
            self.record_label(call, chain_has_id);
        }
        if ID_CONSTRUCTORS.contains(&type_name.as_str()) && method == "new" {
            self.record_constant_argument(call);
        }
    }

    fn record_label(&mut self, call: &ExprCall, chain_has_id: bool) {
        let span = call.func.span().start();
        if chain_has_id {
            self.recorded
                .insert((span.line, span.column, describe(&SiteKind::LabelWithoutId)));
        } else {
            self.record(span.line, span.column, SiteKind::LabelWithoutId);
        }
    }

    fn check_helper_call(&mut self, call: &ExprCall) {
        let Some(name) = called_name(call) else {
            return;
        };
        if ID_FIRST_ARG_HELPERS.contains(&name.as_str()) {
            self.record_constant_argument(call);
        }
    }

    fn record_constant_argument(&mut self, call: &ExprCall) {
        if let Some(id) = call.args.first().and_then(string_literal) {
            let span = call.func.span().start();
            self.record(span.line, span.column, SiteKind::ConstantId(id));
        }
        if let Some(first) = call.args.first() {
            self.note_id_argument(first);
        }
    }

    fn note_iteration_call_site(&mut self, node: &ExprCall, name: &str) {
        if self.iteration_depth == 0 {
            return;
        }
        let span = node.func.span().start();
        self.scan
            .iteration_call_sites
            .push((self.file.to_owned(), span.line, name.to_owned()));
    }

    fn note_call(&mut self, name: String) {
        *self
            .scan
            .call_counts
            .entry((self.file.to_owned(), name.clone()))
            .or_default() += 1;
        *self
            .scan
            .crate_call_counts
            .entry((crate_of(self.file), name.clone()))
            .or_default() += 1;
        if self.iteration_depth > 0 {
            self.scan
                .iteration_calls
                .insert((self.file.to_owned(), name.clone()));
            self.scan
                .crate_iteration_calls
                .insert((crate_of(self.file), name));
        }
    }
}

impl<'ast> Visit<'ast> for SiteVisitor<'_> {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        self.enter_function(&node.sig, &node.attrs);
        visit::visit_item_fn(self, node);
        self.leave_function();
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        self.enter_function(&node.sig, &node.attrs);
        visit::visit_impl_item_fn(self, node);
        self.leave_function();
    }

    fn visit_trait_item_fn(&mut self, node: &'ast syn::TraitItemFn) {
        self.enter_function(&node.sig, &node.attrs);
        visit::visit_trait_item_fn(self, node);
        self.leave_function();
    }

    fn visit_expr_for_loop(&mut self, node: &'ast syn::ExprForLoop) {
        self.visit_expr(&node.expr);
        self.iteration_depth += 1;
        self.visit_block(&node.body);
        self.iteration_depth -= 1;
    }

    fn visit_expr_while(&mut self, node: &'ast syn::ExprWhile) {
        self.visit_expr(&node.cond);
        self.iteration_depth += 1;
        self.visit_block(&node.body);
        self.iteration_depth -= 1;
    }

    fn visit_expr_loop(&mut self, node: &'ast syn::ExprLoop) {
        self.iteration_depth += 1;
        self.visit_block(&node.body);
        self.iteration_depth -= 1;
    }

    fn visit_expr_call(&mut self, node: &'ast ExprCall) {
        if let Some(name) = called_name(node) {
            self.note_iteration_call_site(node, &name);
            self.note_call(name);
        }
        self.check_call(node, false);
        visit::visit_expr_call(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &'ast ExprMethodCall) {
        let method = node.method.to_string();
        if let Some(name) = receiver_method_name(node) {
            self.note_call(name);
        }
        let (root, methods) = flatten_chain(node);
        if let Expr::Call(call) = root {
            self.check_call(call, methods.iter().any(|name| name == "id"));
        }
        if method == "id" {
            self.record_id_method(node, root, &methods);
        }
        if ITERATION_METHODS.contains(&method.as_str()) && receiver_is_iteration(&node.receiver) {
            self.visit_iteration_method(node);
            return;
        }
        visit::visit_expr_method_call(self, node);
    }
}

impl SiteVisitor<'_> {
    fn visit_iteration_method(&mut self, node: &ExprMethodCall) {
        self.visit_expr(&node.receiver);
        for arg in &node.args {
            self.visit_iteration_argument(arg);
        }
    }

    fn record_id_method(&mut self, node: &ExprMethodCall, root: &Expr, methods: &[String]) {
        if let Some(id) = node.args.first().and_then(string_literal) {
            let span = node.method.span().start();
            self.record(span.line, span.column, SiteKind::ConstantId(id));
        }
        let sibling_label = matches!(root, Expr::Call(call)
            if constructor(call).is_some_and(|(type_name, _)| type_name == "Label"));
        let container = !sibling_label
            || methods
                .iter()
                .any(|name| name == "child" || name == "children");
        if container && let Some(first) = node.args.first() {
            self.note_id_argument(first);
        }
    }

    fn visit_iteration_argument(&mut self, arg: &Expr) {
        match arg {
            Expr::Closure(closure) => {
                self.iteration_depth += 1;
                self.visit_expr_closure(closure);
                self.iteration_depth -= 1;
            }
            Expr::Path(path) => {
                self.note_iteration_path(path);
                self.visit_expr(arg);
            }
            other => self.visit_expr(other),
        }
    }
}

impl SiteVisitor<'_> {
    fn note_iteration_path(&mut self, path: &syn::ExprPath) {
        let Some(segment) = path.path.segments.last() else {
            return;
        };
        self.scan
            .iteration_calls
            .insert((self.file.to_owned(), segment.ident.to_string()));
        self.scan
            .crate_iteration_calls
            .insert((crate_of(self.file), segment.ident.to_string()));
    }
}

pub(crate) fn crate_of(file: &str) -> String {
    file.split('/').nth(1).unwrap_or_default().to_owned()
}

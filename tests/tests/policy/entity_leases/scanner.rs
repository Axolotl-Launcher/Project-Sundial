// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{HashMap, HashSet};

use super::binding::{HandleCollector, is_self_handle, remove_pattern};
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::token::Comma;
use syn::visit::{self, Visit};
use syn::{Block, Expr, ExprClosure, ExprMethodCall, FnArg, Pat};

type HelperUpdates = HashMap<String, HashSet<usize>>;

pub(super) fn offences_in(file: &str, parsed: &syn::File) -> Vec<String> {
    let helpers = helper_updates(parsed);
    let mut offences = Vec::new();
    let mut visitor = FunctionVisitor {
        file,
        helpers: &helpers,
        offences: &mut offences,
    };
    visitor.visit_file(parsed);
    offences
}

fn helper_updates(parsed: &syn::File) -> HelperUpdates {
    let mut collector = FunctionCollector {
        functions: Vec::new(),
    };
    collector.visit_file(parsed);
    let mut updates = HelperUpdates::new();
    loop {
        let mut changed = false;
        for function in &collector.functions {
            changed |= record_function_updates(function, &mut updates);
        }
        if !changed {
            break;
        }
    }
    updates
}

fn record_function_updates(function: &FunctionInfo<'_>, updates: &mut HelperUpdates) -> bool {
    let pending = pending_parameter_updates(function, updates);
    if pending.is_empty() {
        return false;
    }
    updates
        .entry(function.name.clone())
        .or_default()
        .extend(pending);
    true
}

fn pending_parameter_updates(function: &FunctionInfo<'_>, updates: &HelperUpdates) -> Vec<usize> {
    function
        .params
        .iter()
        .enumerate()
        .filter_map(|(index, param)| {
            let param = param.as_deref()?;
            let already = updates
                .get(&function.name)
                .is_some_and(|updated| updated.contains(&index));
            (!already && parameter_updates_entity(param, function.block, updates)).then_some(index)
        })
        .collect()
}

fn parameter_updates_entity(param: &str, block: &Block, helpers: &HelperUpdates) -> bool {
    let mut collector = HandleCollector::new(HashSet::from([param.to_owned()]));
    collector.visit_block(block);
    let mut offences = Vec::new();
    let mut body = CallbackBody {
        file: "",
        handles: collector.handles,
        helpers,
        offences: &mut offences,
    };
    body.visit_block(block);
    !offences.is_empty()
}

struct FunctionInfo<'ast> {
    name: String,
    params: Vec<Option<String>>,
    block: &'ast Block,
}

struct FunctionCollector<'ast> {
    functions: Vec<FunctionInfo<'ast>>,
}

impl<'ast> FunctionCollector<'ast> {
    fn push(&mut self, sig: &'ast syn::Signature, block: &'ast Block) {
        let params = sig
            .inputs
            .iter()
            .filter_map(|arg| match arg {
                FnArg::Typed(typed) => Some(match &*typed.pat {
                    Pat::Ident(ident) => Some(ident.ident.to_string()),
                    _ => None,
                }),
                FnArg::Receiver(_) => None,
            })
            .collect();
        self.functions.push(FunctionInfo {
            name: sig.ident.to_string(),
            params,
            block,
        });
    }
}

impl<'ast> Visit<'ast> for FunctionCollector<'ast> {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        self.push(&node.sig, &node.block);
        visit::visit_item_fn(self, node);
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        self.push(&node.sig, &node.block);
        visit::visit_impl_item_fn(self, node);
    }
}

struct FunctionVisitor<'a> {
    file: &'a str,
    helpers: &'a HelperUpdates,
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
            helpers: self.helpers,
            offences: self.offences,
        };
        body.visit_block(block);
        let mut scanner = CallbackScanner {
            file: self.file,
            handles,
            helpers: self.helpers,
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

struct CallbackScanner<'a> {
    file: &'a str,
    handles: HashSet<String>,
    helpers: &'a HelperUpdates,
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
            helpers: self.helpers,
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
    helpers: &'a HelperUpdates,
    offences: &'a mut Vec<String>,
}

impl CallbackBody<'_> {
    fn push_offence(&mut self, line: usize) {
        self.offences.push(format!(
            "{}:{}: sync callback or method re-enters an entity it already leases; defer the work first",
            self.file, line
        ));
    }

    fn check_helper_args(
        &mut self,
        positions: &HashSet<usize>,
        args: &Punctuated<Expr, Comma>,
        line: usize,
    ) {
        if positions.iter().any(|index| {
            args.iter()
                .nth(*index)
                .is_some_and(|arg| is_self_handle(arg, &self.handles))
        }) {
            self.push_offence(line);
        }
    }

    fn scan_closure(&mut self, closure: &ExprClosure) {
        let mut handles = self.handles.clone();
        for input in &closure.inputs {
            remove_pattern(input, &mut handles);
        }
        let mut collector = HandleCollector::new(handles);
        collector.visit_expr(&closure.body);
        let mut body = CallbackBody {
            file: self.file,
            handles: collector.handles,
            helpers: self.helpers,
            offences: self.offences,
        };
        body.visit_expr(&closure.body);
    }

    fn visit_argument(&mut self, arg: &Expr, deferred: bool) {
        match arg {
            Expr::Closure(closure) if !deferred => self.scan_closure(closure),
            Expr::Closure(_) | Expr::Async(_) => {}
            _ => self.visit_expr(arg),
        }
    }
}

impl<'ast> Visit<'ast> for CallbackBody<'_> {
    fn visit_expr_method_call(&mut self, node: &'ast ExprMethodCall) {
        let method = node.method.to_string();
        let line = node.span().start().line;
        if matches!(method.as_str(), "update" | "update_in")
            && is_self_handle(&node.receiver, &self.handles)
        {
            self.push_offence(line);
        }
        if !matches!(method.as_str(), "update" | "update_in")
            && let Some(positions) = self.helpers.get(&method)
        {
            self.check_helper_args(positions, &node.args, line);
        }
        self.visit_expr(&node.receiver);
        let deferred = is_deferred_method(&method);
        for arg in &node.args {
            self.visit_argument(arg, deferred);
        }
    }

    fn visit_expr_call(&mut self, node: &'ast syn::ExprCall) {
        let name = function_name(&node.func);
        if let Some(name) = &name
            && let Some(positions) = self.helpers.get(name)
        {
            self.check_helper_args(positions, &node.args, node.span().start().line);
        }
        self.visit_expr(&node.func);
        let deferred =
            name.as_deref().is_some_and(is_deferred_function) || is_deferred_call(&node.func);
        for arg in &node.args {
            self.visit_argument(arg, deferred);
        }
    }

    fn visit_expr_closure(&mut self, _: &'ast ExprClosure) {}

    fn visit_expr_async(&mut self, _: &'ast syn::ExprAsync) {}
}

fn is_deferred_method(name: &str) -> bool {
    matches!(
        name,
        "defer"
            | "defer_in"
            | "spawn"
            | "spawn_in"
            | "listener"
            | "processor"
            | "on_click"
            | "on_change"
            | "on_confirm"
            | "on_input"
            | "on_blur"
            | "on_focus"
            | "on_mouse_down"
            | "on_mouse_up"
            | "on_mouse_move"
            | "on_hover"
            | "on_scroll"
            | "on_scroll_end"
            | "on_prepaint"
            | "on_key_down"
            | "on_key_up"
            | "on_drop"
            | "on_drop_files"
            | "on_window_should_close"
            | "live_items"
            | "submit"
            | "submit_latest"
            | "submit_reliable"
            | "open_dialog"
            | "open_alert_dialog"
    )
}

fn is_deferred_function(name: &str) -> bool {
    matches!(
        name,
        "open_quiet_dialog"
            | "open_quiet_confirmation"
            | "quiet_dropdown"
            | "quiet_filter_dropdown"
            | "quiet_toast_action"
            | "open_dialog"
            | "open_alert_dialog"
            | "open_window"
            | "open_import"
            | "open_catalog_install"
            | "confirm_discard"
            | "options_header"
    )
}

fn is_deferred_call(expr: &Expr) -> bool {
    let Some(path) = call_path(expr) else {
        return false;
    };
    matches!(
        path.as_str(),
        "Rc::new"
            | "Arc::new"
            | "Box::new"
            | "dialog::open"
            | "editor::open"
            | "MemoryEditor::instance"
    )
}

fn call_path(expr: &Expr) -> Option<String> {
    let path = match expr {
        Expr::Path(path) => &path.path,
        Expr::Paren(paren) => return call_path(&paren.expr),
        Expr::Group(group) => return call_path(&group.expr),
        _ => return None,
    };
    let segments: Vec<_> = path
        .segments
        .iter()
        .map(|segment| segment.ident.to_string())
        .collect();
    let tail = segments.get(segments.len().saturating_sub(2)..)?;
    Some(tail.join("::"))
}

fn function_name(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Path(path) => path
            .path
            .segments
            .last()
            .map(|segment| segment.ident.to_string()),
        Expr::Paren(paren) => function_name(&paren.expr),
        Expr::Group(group) => function_name(&group.expr),
        _ => None,
    }
}

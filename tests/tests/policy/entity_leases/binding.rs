// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashSet;

use syn::visit::{self, Visit};
use syn::{Expr, ExprClosure, Member, Pat};

pub(super) struct HandleCollector {
    pub(super) handles: HashSet<String>,
}

impl HandleCollector {
    pub(super) fn new(handles: HashSet<String>) -> Self {
        Self { handles }
    }
}

impl<'ast> Visit<'ast> for HandleCollector {
    fn visit_local(&mut self, node: &'ast syn::Local) {
        if let Some(init) = &node.init {
            bind_local(&node.pat, &init.expr, &mut self.handles);
        }
        visit::visit_local(self, node);
    }

    fn visit_expr_assign(&mut self, node: &'ast syn::ExprAssign) {
        if is_self_handle(&node.right, &self.handles)
            && let Some(path) = expr_path(&node.left)
        {
            self.handles.insert(path);
        }
        visit::visit_expr_assign(self, node);
    }

    fn visit_expr_closure(&mut self, _: &'ast ExprClosure) {}

    fn visit_expr_async(&mut self, _: &'ast syn::ExprAsync) {}
}

pub(super) fn is_self_handle(expr: &Expr, handles: &HashSet<String>) -> bool {
    if let Some(path) = expr_path(expr) {
        return handles.contains(&path);
    }
    match expr {
        Expr::MethodCall(call) => match call.method.to_string().as_str() {
            "entity" | "weak_entity" => true,
            "clone" | "downgrade" | "upgrade" => is_self_handle(&call.receiver, handles),
            _ => false,
        },
        Expr::Paren(paren) => is_self_handle(&paren.expr, handles),
        Expr::Group(group) => is_self_handle(&group.expr, handles),
        Expr::Reference(reference) => is_self_handle(&reference.expr, handles),
        _ => false,
    }
}

fn expr_path(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Path(path) => path.path.get_ident().map(ToString::to_string),
        Expr::Field(field) => {
            let base = expr_path(&field.base)?;
            let member = member_name(&field.member)?;
            Some(format!("{base}.{member}"))
        }
        Expr::Paren(paren) => expr_path(&paren.expr),
        Expr::Group(group) => expr_path(&group.expr),
        Expr::Reference(reference) => expr_path(&reference.expr),
        _ => None,
    }
}

fn member_name(member: &Member) -> Option<String> {
    match member {
        Member::Named(ident) => Some(ident.to_string()),
        Member::Unnamed(index) => Some(index.index.to_string()),
    }
}

fn bind_local(pat: &Pat, init: &Expr, handles: &mut HashSet<String>) {
    match (pat, init) {
        (Pat::Tuple(pattern), Expr::Tuple(exprs)) if pattern.elems.len() == exprs.elems.len() => {
            for (pat, expr) in pattern.elems.iter().zip(&exprs.elems) {
                bind_local(pat, expr, handles);
            }
        }
        (Pat::Struct(pattern), Expr::Struct(data)) => bind_struct_fields(pattern, data, handles),
        (Pat::Paren(paren), _) => bind_local(&paren.pat, init, handles),
        (Pat::Reference(reference), _) => bind_local(&reference.pat, init, handles),
        (Pat::Type(typed), _) => bind_local(&typed.pat, init, handles),
        (Pat::Struct(pattern), source) => bind_struct_source(pattern, source, handles),
        (Pat::Ident(ident), _) => {
            if is_self_handle(init, handles) {
                handles.insert(ident.ident.to_string());
            } else {
                let mut collected = HashSet::new();
                collect_aggregate(init, &ident.ident.to_string(), handles, &mut collected);
                handles.extend(collected);
            }
        }
        _ if is_self_handle(init, handles) => collect_pattern(pat, handles),
        _ => {}
    }
}

fn bind_struct_fields(
    pattern: &syn::PatStruct,
    data: &syn::ExprStruct,
    handles: &mut HashSet<String>,
) {
    for field in &pattern.fields {
        let Some(name) = member_name(&field.member) else {
            continue;
        };
        let source = data
            .fields
            .iter()
            .find(|source| member_name(&source.member).as_deref() == Some(name.as_str()));
        if let Some(source) = source {
            bind_local(&field.pat, &source.expr, handles);
        }
    }
}

fn bind_struct_source(pattern: &syn::PatStruct, source: &Expr, handles: &mut HashSet<String>) {
    let Some(root) = expr_path(source) else {
        return;
    };
    for field in &pattern.fields {
        let Some(name) = member_name(&field.member) else {
            continue;
        };
        if handles.contains(&format!("{root}.{name}")) {
            collect_pattern(&field.pat, handles);
        }
    }
}

fn collect_aggregate(
    expr: &Expr,
    prefix: &str,
    handles: &HashSet<String>,
    collected: &mut HashSet<String>,
) {
    if is_self_handle(expr, handles) {
        collected.insert(prefix.to_owned());
        return;
    }
    match expr {
        Expr::Struct(data) => collect_struct(data, prefix, handles, collected),
        Expr::Tuple(tuple) => {
            for (index, element) in tuple.elems.iter().enumerate() {
                collect_aggregate(element, &format!("{prefix}.{index}"), handles, collected);
            }
        }
        Expr::Paren(paren) => collect_aggregate(&paren.expr, prefix, handles, collected),
        Expr::Group(group) => collect_aggregate(&group.expr, prefix, handles, collected),
        Expr::Reference(reference) => {
            collect_aggregate(&reference.expr, prefix, handles, collected);
        }
        _ => {}
    }
}

fn collect_struct(
    data: &syn::ExprStruct,
    prefix: &str,
    handles: &HashSet<String>,
    collected: &mut HashSet<String>,
) {
    for field in &data.fields {
        let Some(name) = member_name(&field.member) else {
            continue;
        };
        collect_aggregate(&field.expr, &format!("{prefix}.{name}"), handles, collected);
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

pub(super) fn remove_pattern(pat: &Pat, handles: &mut HashSet<String>) {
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

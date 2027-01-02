// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use syn::visit::{self, Visit};
use syn::{Expr, ExprCall, ExprLit, ExprMethodCall, Lit};

pub(crate) fn receiver_is_iteration(expr: &Expr) -> bool {
    const ITERATOR_METHODS: [&str; 13] = [
        "iter",
        "into_iter",
        "iter_mut",
        "enumerate",
        "filter",
        "filter_map",
        "flat_map",
        "zip",
        "chain",
        "step_by",
        "rev",
        "take",
        "skip",
    ];
    match expr {
        Expr::MethodCall(call) => {
            ITERATOR_METHODS.contains(&call.method.to_string().as_str())
                || receiver_is_iteration(&call.receiver)
        }
        Expr::Range(_) | Expr::Array(_) | Expr::Repeat(_) => true,
        Expr::Path(path) => path.path.segments.last().is_some_and(|segment| {
            let name = segment.ident.to_string();
            name.len() > 1
                && name
                    .chars()
                    .all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_')
        }),
        Expr::Paren(paren) => receiver_is_iteration(&paren.expr),
        Expr::Reference(reference) => receiver_is_iteration(&reference.expr),
        _ => false,
    }
}

pub(crate) fn flatten_chain(node: &ExprMethodCall) -> (&Expr, Vec<String>) {
    let mut methods = vec![node.method.to_string()];
    let mut current: &Expr = &node.receiver;
    while let Expr::MethodCall(inner) = current {
        methods.push(inner.method.to_string());
        current = &inner.receiver;
    }
    (current, methods)
}

pub(crate) fn constructor(call: &ExprCall) -> Option<(String, String)> {
    let Expr::Path(path) = &*call.func else {
        return None;
    };
    let segments: Vec<String> = path
        .path
        .segments
        .iter()
        .map(|segment| segment.ident.to_string())
        .collect();
    if segments.len() >= 2 {
        Some((
            segments[segments.len() - 2].clone(),
            segments[segments.len() - 1].clone(),
        ))
    } else {
        None
    }
}

pub(crate) fn called_name(call: &ExprCall) -> Option<String> {
    let Expr::Path(path) = &*call.func else {
        return None;
    };
    path.path
        .segments
        .last()
        .map(|segment| segment.ident.to_string())
}

pub(crate) fn receiver_method_name(node: &ExprMethodCall) -> Option<String> {
    match &*node.receiver {
        Expr::Path(path) if path.path.is_ident("self") => Some(node.method.to_string()),
        _ => None,
    }
}

pub(crate) fn string_literal(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Lit(ExprLit {
            lit: Lit::Str(text),
            ..
        }) => Some(text.value()),
        Expr::Call(call) if is_id_wrapper(call) => call.args.first().and_then(string_literal),
        Expr::MethodCall(call) if call.method == "into" => string_literal(&call.receiver),
        _ => None,
    }
}

fn is_id_wrapper(call: &ExprCall) -> bool {
    let Some((type_name, method)) = constructor(call) else {
        return false;
    };
    (type_name == "ElementId" && method == "Name")
        || (type_name == "SharedString" && method == "from")
}

struct PathNames<'a>(&'a mut Vec<String>);

impl<'ast> Visit<'ast> for PathNames<'_> {
    fn visit_expr_path(&mut self, node: &'ast syn::ExprPath) {
        if let Some(segment) = single_segment(&node.path) {
            self.0.push(segment);
        }
        visit::visit_expr_path(self, node);
    }
}

fn single_segment(path: &syn::Path) -> Option<String> {
    (path.segments.len() == 1).then(|| path.segments[0].ident.to_string())
}

pub(crate) fn collect_path_names(expr: &Expr, names: &mut Vec<String>) {
    PathNames(names).visit_expr(expr);
}

pub(crate) fn type_names(ty: &syn::Type) -> String {
    match ty {
        syn::Type::Path(path) => path
            .path
            .segments
            .iter()
            .map(|segment| segment.ident.to_string())
            .collect::<Vec<_>>()
            .join("::"),
        syn::Type::ImplTrait(trait_type) => trait_type
            .bounds
            .iter()
            .filter_map(|bound| match bound {
                syn::TypeParamBound::Trait(trait_bound) => Some(
                    trait_bound
                        .path
                        .segments
                        .iter()
                        .map(|segment| segment.ident.to_string())
                        .collect::<Vec<_>>()
                        .join("::"),
                ),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("+"),
        syn::Type::Reference(reference) => type_names(&reference.elem),
        _ => String::new(),
    }
}

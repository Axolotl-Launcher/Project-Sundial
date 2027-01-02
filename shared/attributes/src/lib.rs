// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

mod parse;
mod scope;

use proc_macro::{Delimiter, Group, Ident, Literal, Punct, Spacing, Span, TokenStream, TokenTree};

#[proc_macro_attribute]
pub fn compat(attr: TokenStream, item: TokenStream) -> TokenStream {
    let tokens = scope::collect_tokens(attr);
    if let Err(error) = parse::validate_args(&tokens, Span::call_site()) {
        return prepend_errors([compile_error(&error.message, error.span)], item);
    }
    item
}

#[proc_macro_attribute]
pub fn compat_scope(attr: TokenStream, item: TokenStream) -> TokenStream {
    if !attr.is_empty() {
        let error = compile_error(
            "#[compat_scope] does not accept arguments; put metadata on inner #[compat(...)] markers",
            Span::call_site(),
        );
        return prepend_errors([error], item);
    }
    let outcome = scope::rewrite_item(item);
    if outcome.errors.is_empty() {
        return outcome.stream;
    }
    let errors = outcome
        .errors
        .into_iter()
        .map(|error| compile_error(&error.message, error.span));
    prepend_errors(errors, outcome.stream)
}

pub(crate) fn compile_error(message: &str, span: Span) -> TokenStream {
    let mut literal = Literal::string(message);
    literal.set_span(span);
    let mut args = Group::new(
        Delimiter::Parenthesis,
        TokenStream::from(TokenTree::Literal(literal)),
    );
    args.set_span(span);
    let mut bang = Punct::new('!', Spacing::Alone);
    bang.set_span(span);
    let mut semicolon = Punct::new(';', Spacing::Alone);
    semicolon.set_span(span);
    TokenStream::from_iter([
        colon(span, Spacing::Joint),
        colon(span, Spacing::Alone),
        TokenTree::Ident(Ident::new("core", span)),
        colon(span, Spacing::Joint),
        colon(span, Spacing::Alone),
        TokenTree::Ident(Ident::new("compile_error", span)),
        TokenTree::Punct(bang),
        TokenTree::Group(args),
        TokenTree::Punct(semicolon),
    ])
}

fn colon(span: Span, spacing: Spacing) -> TokenTree {
    let mut punct = Punct::new(':', spacing);
    punct.set_span(span);
    TokenTree::Punct(punct)
}

fn prepend_errors(errors: impl IntoIterator<Item = TokenStream>, item: TokenStream) -> TokenStream {
    let mut combined = TokenStream::new();
    for error in errors {
        combined.extend(error);
    }
    combined.extend(item);
    combined
}

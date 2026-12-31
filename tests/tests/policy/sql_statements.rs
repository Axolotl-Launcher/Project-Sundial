// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only
use std::fs;
use std::path::Path;
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{BinOp, Expr, ExprBinary, ExprLit, ExprMacro, ExprMethodCall, Lit, Macro, Token};
const STATEMENT_KEYWORDS: [&str; 13] = [
    "SELECT", "INSERT", "UPDATE", "DELETE", "DROP", "CREATE", "ALTER", "PRAGMA", "REPLACE",
    "ATTACH", "DETACH", "VACUUM", "WITH",
];
const CLAUSE_KEYWORDS: [&str; 9] = [
    "WHERE", "FROM", "ORDER", "GROUP", "LIMIT", "VALUES", "SET", "INTO", "JOIN",
];
const STRUCTURE_KEYWORDS: [&str; 15] = [
    "FROM", "INTO", "WHERE", "TABLE", "INDEX", "VIEW", "TRIGGER", "VALUES", "SET", "JOIN", "IF",
    "EXISTS", "PRIMARY", "KEY", "LIMIT",
];
const IGNORED_DIRECTORIES: [&str; 6] =
    ["target", "node_modules", "vendor", ".git", "dist", "plans"];
#[test]
fn repository_production_code_builds_sql_only_from_constants() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut offences = Vec::new();
    for directory in ["backend", "frontend", "host", "shared", "tools"] {
        scan(root, &root.join(directory), &mut offences);
    }
    assert!(
        offences.is_empty(),
        "SQL text must come from constant statements and bound parameters:\n{}",
        offences.join("\n")
    );
}
#[test]
fn interpolated_statement_macros_are_rejected() {
    let cases = [
        r#"fn clear() { let sql = format!("DROP TABLE {name}"); }"#,
        r#"fn read() { let sql = format_args!("SELECT * FROM {} WHERE id = ?1", table); }"#,
        r#"fn write(sql: &mut String) { use std::fmt::Write; let _ = write!(sql, "INSERT INTO {table} VALUES (?1)"); }"#,
        r#"fn append(sql: &mut String) { sql.push_str("UPDATE versions SET label = ?1"); }"#,
        r#"fn read(name: &str) -> String { "SELECT * FROM ".to_owned() + name }"#,
        r#"fn clause(sql: &str) -> String { sql.to_owned() + " WHERE id = ?1" }"#,
    ];
    for source in cases {
        assert_eq!(offences(source).len(), 1, "{source}");
    }
}
#[test]
fn constant_statements_and_non_sql_text_pass() {
    let cases = [
        r#"fn read(c: &Connection) { let _ = c.execute("SELECT count(*) FROM file", []); }"#,
        r#"const QUERY: &str = "DELETE FROM file WHERE seen_at <= ?1";"#,
        r#"fn message(count: usize) -> String { format!("{count} rows removed") }"#,
        r#"fn label(name: &str) -> String { format!("SELECT handler {name}") }"#,
        r#"fn banner() -> String { "SELECT A SERVER".to_owned() + "!" }"#,
        r#"fn append(text: &mut String) { text.push_str("no statement here"); }"#,
    ];
    for source in cases {
        assert!(
            offences(source).is_empty(),
            "{source}: {:?}",
            offences(source)
        );
    }
}
fn offences(source: &str) -> Vec<String> {
    let file = syn::parse_file(source).expect("parse fixture");
    let mut scanner = Scanner {
        offences: Vec::new(),
    };
    scanner.visit_file(&file);
    scanner.offences
}
fn scan(root: &Path, directory: &Path, offences: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        if IGNORED_DIRECTORIES
            .iter()
            .any(|name| entry.file_name() == *name)
        {
            continue;
        }
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            scan(root, &path, offences);
            continue;
        }
        if !path.extension().is_some_and(|extension| extension == "rs") {
            continue;
        }
        let Ok(source) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(file) = syn::parse_file(&source) else {
            offences.push(format!("{}: unreadable Rust source", path.display()));
            continue;
        };
        let relative = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let mut scanner = Scanner {
            offences: Vec::new(),
        };
        scanner.visit_file(&file);
        offences.extend(
            scanner
                .offences
                .into_iter()
                .map(|offence| format!("{relative}:{offence}")),
        );
    }
}
struct Scanner {
    offences: Vec<String>,
}
impl Scanner {
    fn reject(&mut self, span: proc_macro2::Span, what: &str) {
        let line = span.start().line;
        self.offences.push(format!("{line}: {what}"));
    }
}
fn sql_keyword(literal: &Lit, clauses_only: bool) -> Option<String> {
    let Lit::Str(text) = literal else {
        return None;
    };
    let value = text.value();
    let trimmed = value.trim_start();
    let token = trimmed
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .next()?;
    let upper = token.to_ascii_uppercase();
    if clauses_only {
        return CLAUSE_KEYWORDS.contains(&upper.as_str()).then_some(upper);
    }
    if !STATEMENT_KEYWORDS.contains(&upper.as_str()) {
        return None;
    }
    if matches!(
        upper.as_str(),
        "DROP" | "ALTER" | "PRAGMA" | "VACUUM" | "ATTACH" | "DETACH"
    ) {
        return Some(upper);
    }
    let words = trimmed
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .map(str::to_ascii_uppercase);
    let shaped = words
        .clone()
        .any(|word| STRUCTURE_KEYWORDS.contains(&word.as_str()))
        || trimmed.contains('*')
        || trimmed.contains('=');
    shaped.then_some(upper)
}
fn literal_keyword(expression: &Expr) -> Option<String> {
    match expression {
        Expr::Lit(ExprLit { lit, .. }) => {
            sql_keyword(lit, true).or_else(|| sql_keyword(lit, false))
        }
        Expr::MethodCall(call) if call.method == "to_owned" || call.method == "to_string" => {
            literal_keyword(&call.receiver)
        }
        Expr::Paren(paren) => literal_keyword(&paren.expr),
        _ => None,
    }
}
impl Visit<'_> for Scanner {
    fn visit_expr_macro(&mut self, expression: &ExprMacro) {
        inspect_macro(self, &expression.mac);
        visit::visit_expr_macro(self, expression);
    }
    fn visit_expr_method_call(&mut self, call: &ExprMethodCall) {
        if call.method == "push_str"
            && let Some(Expr::Lit(ExprLit { lit, .. })) = call.args.first()
            && let Some(keyword) = sql_keyword(lit, false)
        {
            self.reject(call.span(), &format!("push_str appends {keyword} text"));
        }
        visit::visit_expr_method_call(self, call);
    }
    fn visit_expr_binary(&mut self, binary: &ExprBinary) {
        let keyword = literal_keyword(&binary.left).or_else(|| literal_keyword(&binary.right));
        if matches!(binary.op, BinOp::Add(_))
            && let Some(keyword) = keyword
        {
            let what = format!("string concatenation builds {keyword} text");
            self.reject(binary.span(), &what);
        }
        visit::visit_expr_binary(self, binary);
    }
}
fn inspect_macro(scanner: &mut Scanner, mac: &Macro) {
    let Some(name) = mac.path.get_ident().map(ToString::to_string) else {
        return;
    };
    let index = match name.as_str() {
        "format" | "format_args" => 0,
        "write" | "writeln" => 1,
        _ => return,
    };
    let Ok(arguments) = Punctuated::<Expr, Token![,]>::parse_terminated.parse2(mac.tokens.clone())
    else {
        return;
    };
    let Some(Expr::Lit(ExprLit { lit, .. })) = arguments.iter().nth(index) else {
        return;
    };
    if let Some(keyword) = sql_keyword(lit, false) {
        scanner.reject(mac.span(), &format!("{name}! interpolates {keyword} text"));
    }
}

// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use syn::visit::{self, Visit};

use super::{for_each_rust_file, repository_root};

#[derive(Default)]
struct ApiUse {
    paths: HashSet<String>,
    methods: HashSet<String>,
}

impl Visit<'_> for ApiUse {
    fn visit_signature(&mut self, signature: &syn::Signature) {
        self.paths.insert(signature.ident.to_string());
        visit::visit_signature(self, signature);
    }

    fn visit_path_segment(&mut self, segment: &syn::PathSegment) {
        self.paths.insert(segment.ident.to_string());
        visit::visit_path_segment(self, segment);
    }

    fn visit_use_rename(&mut self, alias: &syn::UseRename) {
        self.paths.insert(alias.ident.to_string());
    }

    fn visit_use_name(&mut self, name: &syn::UseName) {
        self.paths.insert(name.ident.to_string());
    }

    fn visit_expr_method_call(&mut self, call: &syn::ExprMethodCall) {
        self.methods.insert(call.method.to_string());
        visit::visit_expr_method_call(self, call);
    }
}

impl ApiUse {
    fn parse(source: &str) -> Self {
        let mut usage = Self::default();
        usage.visit_file(&syn::parse_file(source).unwrap());
        usage
    }

    fn reject(&self, path: &Path, forbidden: &[&str]) {
        for &name in forbidden {
            assert!(
                !self.paths.contains(name) && !self.methods.contains(name),
                "{path:?} bypasses the settings pipeline via {name}"
            );
        }
    }
}

#[test]
fn only_the_settings_finalizer_writes_and_publishes() {
    let desktop = repository_root().join("backend/core/src/desktop");
    let settings = desktop.join("settings");
    let finalizer = settings.join("finalize.rs");
    for_each_rust_file(&settings, &mut |path, source| {
        if path == finalizer {
            return;
        }
        let usage = ApiUse::parse(source);
        usage.reject(
            path,
            &[
                "publish_reserved",
                "update_settings",
                "try_update_settings",
                "update_locations",
                "Reservation",
            ],
        );
        if path == settings.join("command.rs") {
            usage.reject(path, &["DesktopEvents"]);
        }
    });
}

#[test]
fn instance_settings_do_not_write_global_preferences() {
    let instance = repository_root().join("backend/core/src/desktop/instance_settings.rs");
    ApiUse::parse(&fs::read_to_string(&instance).unwrap())
        .reject(&instance, &["set_global_heap", "try_update_settings"]);
}

#[test]
fn settings_controls_submit_through_the_panel_without_blocking() {
    let panel = repository_root().join("frontend/app/src/panel");
    for (file, submit) in [
        ("environment.rs", Some("autosave")),
        ("environment/language.rs", Some("autosave")),
        ("environment/navigation.rs", Some("autosave")),
        ("environment/minecraft_roots.rs", Some("submit_settings")),
        ("environment/workspace.rs", Some("submit_settings")),
        ("service_sources.rs", Some("submit_settings")),
        ("java/memory.rs", Some("submit_global_heap")),
        ("environment/settings_commands.rs", Some("submit_settings")),
        ("environment/settings_commands/state.rs", None),
    ] {
        let path = panel.join(file);
        let usage = ApiUse::parse(&fs::read_to_string(&path).unwrap());
        usage.reject(
            &path,
            &[
                "update_settings",
                "try_update_settings",
                "load_settings",
                "block_on",
                "Mutex",
                "DesktopSettings",
            ],
        );
        if let Some(method) = submit {
            assert!(usage.methods.contains(method), "{file} must use {method}");
        }
    }
}

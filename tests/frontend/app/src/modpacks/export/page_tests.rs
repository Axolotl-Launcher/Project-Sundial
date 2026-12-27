// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The rendered page steps, read back through the accessibility tree.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use axlauncher_core::desktop::bootstrap::{content_client, modpack_client};
use axlauncher_core::desktop::content::{RefreshOutcome, RemoteCoverage};
use axlauncher_core::desktop::events::DesktopLifecycle;
use axlauncher_core::desktop::instance_discovery::discover_root;
use axlauncher_core::desktop::instance_model::InstanceRoot;
use axlauncher_core::desktop::modpacks::{
    ExportCandidate, ExportCategory, ExportGroup, ExportSources, ModpackExportSnapshot,
};
use axlauncher_core::desktop::settings::LauncherLanguage;
use axlauncher_state::profile::{self, Game};
use axlauncher_storage::{DataDir, DataPath};
use axlauncher_ui::{
    AnyWindowHandle, Modifiers, Palette, WindowOptions, accessibility_snapshots, kit,
};
use gpui::{TestAppContext, VisualTestContext};

use super::*;

type Snapshot = axlauncher_ui::kit::base::test_support::ElementSnapshot;

struct Fixture {
    app: TestAppContext,
    window: AnyWindowHandle,
    page: Entity<ExportPage>,
    submitted: Rc<RefCell<Option<ExportRequest>>>,
    _lifecycle: DesktopLifecycle,
    _scratch: tempfile::TempDir,
}

fn candidate(path: &str, size: u64, group: usize, sources: ExportSources) -> ExportCandidate {
    ExportCandidate {
        path: path.into(),
        size,
        group,
        follows_group: true,
        sources,
    }
}

fn snapshot() -> ModpackExportSnapshot {
    let group = |category, entry: Option<&str>| ExportGroup {
        category,
        entry: entry.map(str::to_owned),
    };
    let modrinth = ExportSources {
        modrinth: true,
        curseforge: false,
    };
    let none = ExportSources::default();
    ModpackExportSnapshot {
        groups: vec![
            group(ExportCategory::GameSettings, None),
            group(ExportCategory::Mods, None),
            group(ExportCategory::ModConfig, None),
            group(ExportCategory::Worlds, Some("saves/Alpha")),
            group(ExportCategory::Worlds, Some("saves/Beta")),
        ],
        files: vec![
            candidate("config/a.toml", 10, 2, none),
            candidate("mods/a.jar", 2048, 1, modrinth),
            candidate("mods/b.jar", 1024, 1, none),
            candidate("options.txt", 5, 0, none),
            candidate("saves/Alpha/level.dat", 300, 3, none),
            candidate("saves/Beta/level.dat", 400, 4, none),
        ],
        protected: 3,
        skipped: 0,
        warnings: Vec::new(),
    }
}

/// Opens an English, dark test window that owns a ready page.
fn open(
    app: &TestAppContext,
    instance: Instance,
    services: ExportServices,
) -> (AnyWindowHandle, Entity<ExportPage>) {
    axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        crate::i18n::set_language(LauncherLanguage::English, cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            ready_page(instance, services, window, cx)
        })
    })
    .unwrap()
}

/// A page on its first step whose snapshot has already arrived.
fn ready_page(
    instance: Instance,
    services: ExportServices,
    window: &mut Window,
    cx: &mut App,
) -> Entity<ExportPage> {
    cx.new(|cx| {
        let requirements = "Minecraft 1.21.1 · Fabric 0.17.0".to_owned();
        let mut page = ExportPage::idle(instance, requirements, services, window, cx);
        page.snapshot_read(Ok(snapshot()), cx);
        page
    })
}

impl Fixture {
    fn new() -> Self {
        let lifecycle = DesktopLifecycle::start().unwrap();
        let events = lifecycle.events();
        let scratch = tempfile::tempdir().unwrap();
        let data = DataDir::isolated(scratch.path()).unwrap();
        let game = Game::new("1.21.1").with_loader("fabric", Some("0.17.0".into()));
        profile::create(data.path(DataPath::Profiles), "Example", game).unwrap();
        let instance = discover_root(&data, &InstanceRoot::Workspace)
            .instances
            .into_iter()
            .next()
            .unwrap();
        let services = ExportServices {
            content: content_client(&events).bind(data.clone()),
            modpacks: modpack_client(&events),
            events,
            data: data.into(),
        };
        let submitted = Rc::new(RefCell::new(None));
        let app = TestAppContext::single();
        let (window, page) = open(&app, instance, services);
        let fixture = Self {
            app,
            window,
            page,
            submitted,
            _lifecycle: lifecycle,
            _scratch: scratch,
        };
        fixture.listen();
        fixture
    }

    fn listen(&self) {
        let submitted = self.submitted.clone();
        let capture = move |_: Entity<ExportPage>, request: &ExportRequest, _: &mut App| {
            submitted.replace(Some(request.clone()));
        };
        self.app
            .update(|cx| cx.subscribe(&self.page, capture).detach());
        let window = VisualTestContext::from_window(self.window, &self.app);
        window.simulate_resize(gpui::size(gpui::px(920.), gpui::px(900.)));
    }

    fn update<R>(&self, change: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        let mut window = VisualTestContext::from_window(self.window, &self.app);
        window.update(change)
    }

    fn change(&self, change: impl FnOnce(&mut ExportPage, &mut Context<'_, ExportPage>)) {
        let page = self.page.clone();
        self.update(|_, cx| page.update(cx, change));
    }

    fn snapshots(&self) -> Vec<Snapshot> {
        let mut window = VisualTestContext::from_window(self.window, &self.app);
        window.update(|window, cx| window.draw(cx).clear(cx));
        window.update(|window, _| accessibility_snapshots(window))
    }

    fn click(&self, control: &Snapshot) {
        let mut window = VisualTestContext::from_window(self.window, &self.app);
        window.simulate_click(control.bounds().center(), Modifiers::default());
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.app.quit();
    }
}

fn node<'a>(snapshots: &'a [Snapshot], role: gpui::Role, label: &str) -> &'a Snapshot {
    snapshots
        .iter()
        .find(|entry| entry.role() == Some(role) && entry.label() == Some(label))
        .unwrap_or_else(|| panic!("{role:?} {label:?} in {snapshots:#?}"))
}

fn checkbox<'a>(snapshots: &'a [Snapshot], label: &str) -> &'a Snapshot {
    node(snapshots, gpui::Role::CheckBox, label)
}

fn button<'a>(snapshots: &'a [Snapshot], label: &str) -> &'a Snapshot {
    node(snapshots, gpui::Role::Button, label)
}

fn enabled(entry: &Snapshot) -> bool {
    entry.disabled() != Some(true)
}

fn assert_inside_page(snapshots: &[Snapshot]) {
    assert!(
        !snapshots
            .iter()
            .any(|node| node.role() == Some(gpui::Role::Dialog))
    );
    let (left, right) = (0., 920.);
    for entry in snapshots
        .iter()
        .filter(|entry| entry.role() != Some(gpui::Role::Dialog) && entry.label().is_some())
    {
        let bounds = entry.bounds();
        let start = f32::from(bounds.origin.x);
        let end = start + f32::from(bounds.size.width);
        assert!(entry.visible(), "{entry:?}");
        assert!(
            start >= left && end <= right,
            "{entry:?} outside {left}..{right}"
        );
    }
}

#[test]
fn the_categories_step_starts_from_the_default_categories() {
    let fixture = Fixture::new();
    let snapshots = fixture.snapshots();
    assert_inside_page(&snapshots);
    for (label, checked) in [
        ("Game settings", true),
        ("Mods and plugins", true),
        ("Mod configuration", true),
        ("World saves", false),
        ("Alpha", false),
        ("Beta", false),
    ] {
        assert_eq!(
            checkbox(&snapshots, label).checked(),
            Some(checked),
            "{label}"
        );
    }
    let worlds = checkbox(&snapshots, "World saves").bounds().origin.x;
    assert!(checkbox(&snapshots, "Alpha").bounds().origin.x > worlds);
    assert!(enabled(button(&snapshots, "Next")));
    assert!(enabled(button(&snapshots, "Cancel")));

    fixture.click(checkbox(&snapshots, "Alpha"));
    let snapshots = fixture.snapshots();
    assert_eq!(
        checkbox(&snapshots, "World saves").indeterminate(),
        Some(true)
    );
    assert_eq!(checkbox(&snapshots, "Alpha").checked(), Some(true));
}

#[test]
fn export_steps_slide_in_opposite_directions_and_slow_near_rest() {
    let fixture = Fixture::new();
    let clock = fixture.app.executor();
    fixture.update(|_, cx| cx.set_reduce_motion(false));
    let first = fixture.snapshots();
    let original = checkbox(&first, "Game settings").bounds().left();
    fixture.click(button(&first, "Next"));
    let files = || checkbox(&fixture.snapshots(), "mods").bounds().left();
    let start = files();
    clock.advance_clock(Duration::from_millis(125));
    let middle = files();
    clock.advance_clock(Duration::from_millis(125));
    let rest = files();
    assert!(start > middle && middle > rest);
    assert!(start - middle > middle - rest);

    fixture.click(button(&fixture.snapshots(), "Back"));
    let returning = || {
        checkbox(&fixture.snapshots(), "Game settings")
            .bounds()
            .left()
    };
    assert!(returning() < original);
    clock.advance_clock(Duration::from_millis(250));
    assert_eq!(returning(), original);
}

#[test]
fn the_files_step_browses_folders_and_keeps_manual_changes() {
    let fixture = Fixture::new();
    fixture.change(|page, cx| page.go_forward(cx));
    let snapshots = fixture.snapshots();
    assert_inside_page(&snapshots);
    assert_eq!(checkbox(&snapshots, "mods").checked(), Some(true));
    assert_eq!(checkbox(&snapshots, "saves").checked(), Some(false));
    assert_eq!(checkbox(&snapshots, "options.txt").checked(), Some(true));
    assert_eq!(button(&snapshots, "Open mods").checked(), None);
    assert!(!enabled(button(&snapshots, "Restore category selection")));
    node(&snapshots, gpui::Role::TextInput, "Search file paths");

    fixture.change(|page, cx| page.open_folder("mods".into(), cx));
    let snapshots = fixture.snapshots();
    assert_eq!(checkbox(&snapshots, "a.jar").checked(), Some(true));
    assert!(button(&snapshots, "mods").checked() == Some(true));

    fixture.click(checkbox(&snapshots, "b.jar"));
    fixture.change(|page, cx| page.open_folder(String::new(), cx));
    let snapshots = fixture.snapshots();
    assert_eq!(checkbox(&snapshots, "mods").indeterminate(), Some(true));
    assert!(enabled(button(&snapshots, "Restore category selection")));
}

#[test]
fn the_package_step_needs_a_name_and_submits_the_selection() {
    let fixture = Fixture::new();
    fixture.change(|page, cx| {
        page.go_forward(cx);
        page.go_forward(cx);
    });
    let snapshots = fixture.snapshots();
    assert_inside_page(&snapshots);
    for field in [
        "Pack name",
        "Pack version",
        "Author (optional)",
        "Description (optional)",
    ] {
        node(&snapshots, gpui::Role::TextInput, field);
    }
    button(&snapshots, "Modrinth (.mrpack)");
    assert!(enabled(button(&snapshots, "Export…")));

    let name = fixture.update(|_, cx| fixture.page.read(cx).package.name.clone());
    fixture.update(|window, cx| name.update(cx, |input, cx| input.set_value("", window, cx)));
    assert!(!enabled(button(&fixture.snapshots(), "Export…")));
    fixture.update(|window, cx| name.update(cx, |input, cx| input.set_value("Pack", window, cx)));

    fixture.click(button(&fixture.snapshots(), "Export…"));
    assert!(fixture.app.did_prompt_for_new_path());
    fixture.app.simulate_new_path_selection(|_| None);
    fixture.app.run_until_parked();
    assert!(fixture.submitted.borrow().is_none());
    fixture.click(button(&fixture.snapshots(), "Export…"));
    let destination = fixture._scratch.path().join("Pack.mrpack");
    fixture
        .app
        .simulate_new_path_selection(|_| Some(destination.clone()));
    fixture.app.run_until_parked();
    let request = fixture.submitted.take().unwrap();
    assert_eq!(request.destination, destination);
    assert_eq!(request.metadata.name, "Pack");
    assert_eq!(request.format, ModpackExportFormat::Modrinth);
    assert_eq!(
        request.files,
        ["config/a.toml", "mods/a.jar", "mods/b.jar", "options.txt"]
    );
}

#[test]
fn a_failed_load_offers_a_retry_and_blocks_the_next_step() {
    let fixture = Fixture::new();
    fixture.change(|page, _| page.load = Load::Failed("offline".into()));
    let snapshots = fixture.snapshots();
    assert!(enabled(button(&snapshots, "Retry")));
    assert!(!enabled(button(&snapshots, "Next")));
}

#[test]
fn incomplete_catalog_coverage_warns_for_the_affected_export_format() {
    let fixture = Fixture::new();
    fixture.update(|_, cx| {
        let notice = |coverage, format| {
            RefreshNotice::from_outcome(Some(RefreshOutcome::Completed(coverage)))
                .and_then(|notice| notice.text(format, cx))
        };
        let warning = "Catalog sources may be incomplete. Export uses the sources confirmed in the content cache.";
        let modrinth = ModpackExportFormat::Modrinth;
        let curseforge = ModpackExportFormat::CurseForge;
        assert_eq!(notice(RemoteCoverage::Offline, modrinth).as_deref(), Some(warning));
        assert_eq!(notice(RemoteCoverage::CurseForgeSkipped, modrinth), None);
        assert_eq!(notice(RemoteCoverage::CurseForgeSkipped, curseforge).as_deref(), Some(warning));
        assert_eq!(notice(RemoteCoverage::Complete, curseforge), None);
    });
}

// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::panel::RootView;
use axlauncher_core::desktop::content::ContentList;

#[path = "content_index/auto_refresh.rs"]
mod auto_refresh;
#[path = "content_index/terminal.rs"]
mod terminal;

#[test]
fn project_references_open_their_provider_with_the_id() {
    let modern = discover_project(&ProjectRef::new(Platform::Modrinth, "example"));
    let forge = discover_project(&ProjectRef::new(Platform::CurseForge, 42));
    assert!(modern == Some((Provider::Modrinth, "example".into())));
    assert!(forge == Some((Provider::CurseForge, "42".into())));
}

#[test]
#[cfg(debug_assertions)]
fn the_content_project_event_navigates_to_discover() {
    use axlauncher_core::desktop::events::DesktopLifecycle;
    use axlauncher_state::profile::{self, Game};
    use axlauncher_storage::{DataDir, DataPath};
    use axlauncher_ui::{Palette, WindowOptions, kit};
    use gpui::TestAppContext;

    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let profiles = data.path(DataPath::Profiles);
    profile::create(profiles, "Instance", Game::new("1.21.11")).unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (mut loaded, _) = axlauncher_core::desktop::bootstrap::load_startup_with_events(
        data.clone(),
        &lifecycle.events(),
    );
    loaded.paths = None;
    let startup = crate::Startup {
        palette: Palette::Dark,
        instances: crate::scan_instances(Some(&data), None),
        loaded,
        events: lifecycle.events(),
        settings: None,
        modpacks: axlauncher_core::desktop::bootstrap::modpack_client(&lifecycle.events()),
        content: axlauncher_core::desktop::bootstrap::content_client(&lifecycle.events()),
    };
    let app = TestAppContext::single();
    let (_, view) = app.update(|cx| {
        kit::init(cx);
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| content_with_rows(startup, window, cx))
        })
        .unwrap()
    });
    let panel = app.update(|cx| view.read(cx).content_index.clone());
    app.update(|cx| {
        panel.update(cx, |_, cx| {
            cx.emit(OpenContentProject(ProjectRef::new(
                Platform::Modrinth,
                "example",
            )))
        })
    });
    app.update(|cx| assert!(view.read(cx).page == crate::panel::shell::Page::Discover));
    app.quit();
}

#[test]
fn a_burst_queues_one_list_at_the_newest_revision() {
    let mut revision = Revision::default();
    let first = revision.request(0, false).unwrap();
    for sample in [3, 5, 4, 7, 6, 7] {
        assert_eq!(revision.request(sample, true), None);
    }
    let mut list = ContentList {
        entries: Vec::new(),
        refresh: None,
        revision: 6,
        needs_refresh: false,
    };
    assert!(!revision.accepts(first, &list));
    assert_eq!(revision.next(), Some(7));
    let next = revision.request(7, false).unwrap();
    assert_eq!(revision.next(), None);
    list.revision = 7;
    assert!(!revision.accepts(first, &list));
    assert!(revision.accepts(next, &list));
}

#[test]
fn a_terminal_already_covered_by_the_list_needs_no_reload() {
    let mut revision = Revision::default();
    let reading = revision.request(3, false).unwrap();
    assert!(revision.needs(5));
    assert_eq!(revision.request(5, true), None);
    let list = ContentList {
        entries: Vec::new(),
        refresh: None,
        revision: 5,
        needs_refresh: false,
    };
    assert!(revision.apply(reading, &list));
    assert_eq!(revision.next(), None);
    assert!(!revision.needs(5));
    assert!(revision.needs(6));
}

#[test]
fn resetting_the_selection_invalidates_in_flight_and_pending_reads() {
    let mut revision = Revision::default();
    let previous = revision.request(5, false).unwrap();
    assert_eq!(revision.request(6, true), None);
    revision.reset();
    assert_eq!(revision.next(), None);
    let current = revision.request(1, false).unwrap();
    let list = ContentList {
        entries: Vec::new(),
        refresh: None,
        revision: 1,
        needs_refresh: false,
    };
    assert!(!revision.accepts(previous, &list));
    assert!(revision.accepts(current, &list));
}

#[test]
#[cfg(debug_assertions)]
fn binding_prunes_selection_and_busy_states_disable_mutations() {
    use axlauncher_core::desktop::events::DesktopLifecycle;
    use axlauncher_ui::{WindowOptions, kit};
    use gpui::TestAppContext;

    let lifecycle = DesktopLifecycle::start().unwrap();
    let app = TestAppContext::single();
    let (_, panel) = app.update(|cx| {
        kit::init(cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| populated(lifecycle.events(), window, cx))
        })
        .unwrap()
    });
    app.update(|cx| panel.update(cx, verify_selection));
    app.quit();
}

#[cfg(debug_assertions)]
fn verify_selection(panel: &mut ContentIndexDebug, cx: &mut Context<'_, ContentIndexDebug>) {
    use axlauncher_core::desktop::content::{ResourceKind, UpdateState};

    assert!(!panel.mutation_disabled());
    panel.select_all(true, cx);
    assert_eq!(panel.selected.len(), 49);
    let pack = ContentEntry::local(
        "resourcepacks/textures.zip",
        ResourceKind::ResourcePack,
        3,
        None,
        true,
        UpdateState::NotApplicable,
    );
    let list = ContentList {
        entries: vec![fixture_row(1), pack],
        refresh: None,
        revision: 1,
        needs_refresh: false,
    };
    let generation = panel.revision.request(1, false).unwrap();
    panel.apply_list(
        generation,
        Err(axlauncher_core::desktop::content::ContentError::Runtime),
        cx,
    );
    let stale = ContentList {
        revision: 0,
        ..list.clone()
    };
    panel.apply_list(generation, Ok(stale), cx);
    assert!(matches!(panel.error, Some(PanelError::List)));
    panel.apply_list(generation, Ok(list), cx);
    assert!(panel.error.is_none());
    assert_late_progress_does_not_replace_loaded_content(panel, cx);
    assert_eq!(panel.selected.len(), 1);
    assert!(panel.selected.contains("mods/example-1.jar"));
    panel.files_busy = true;
    assert!(panel.mutation_disabled());
    panel.files_busy = false;
    panel.working = true;
    assert!(panel.mutation_disabled());
    panel.working = false;
    panel.select_all(false, cx);
    assert!(panel.selected.is_empty());
    panel.select_all(true, cx);
    assert_eq!(panel.selected.len(), 1);
    assert!(!panel.selected.contains("resourcepacks/textures.zip"));
}

#[cfg(debug_assertions)]
fn assert_late_progress_does_not_replace_loaded_content(
    panel: &mut ContentIndexDebug,
    cx: &mut Context<'_, ContentIndexDebug>,
) {
    use axlauncher_core::desktop::content::{ContentStage, RefreshKind, RefreshOutcome};
    use axlauncher_core::desktop::events::EventView;
    use axlauncher_event::{EventEnvelope, EventOrigin};

    let scope = EventScope::System;
    let canceled = ContentRefreshTerminal {
        subject: scope,
        kind: RefreshKind::Instance,
        outcome: RefreshOutcome::Canceled,
        revision: 1,
    };
    let canceled = EventEnvelope::new(scope, EventOrigin::System, canceled);
    let terminal = canceled.metadata().id;
    let sample = ContentRefreshEvent {
        terminal,
        stage: ContentStage::Hashing,
        files: 2,
        hashed: 1,
        resolved: 0,
        revision: 0,
    };
    let progress = EventView::from(EventEnvelope::new(scope, EventOrigin::System, sample));
    panel.scope = Some(scope);
    panel.active = Some(RefreshTicket { terminal });
    panel.sample(&progress, cx);
    assert_eq!(progress.metadata().state_version, None);
    assert_eq!(panel.revision.requested(), 1);
    assert!(panel.progress.is_none());
}

#[test]
#[cfg(debug_assertions)]
fn populated_table_leaves_room_for_the_toolbar_and_spans_the_header() {
    use axlauncher_core::desktop::events::DesktopLifecycle;
    use axlauncher_ui::{WindowOptions, kit, px, size};
    use gpui::{TestAppContext, VisualTestContext};

    let lifecycle = DesktopLifecycle::start().unwrap();
    let app = TestAppContext::single();
    let (handle, _) = app.update(|cx| {
        kit::init(cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| populated(lifecycle.events(), window, cx))
        })
        .unwrap()
    });
    let mut window = VisualTestContext::from_window(handle, &app);
    for viewport in [size(px(1150.), px(850.)), size(px(680.), px(620.))] {
        window.simulate_resize(viewport);
        let _ = window.update(|window, cx| window.draw(cx));
        let toolbar = window.debug_bounds("content-index-toolbar").unwrap();
        let header = window.debug_bounds("content-index-header").unwrap();
        let row = window
            .debug_bounds("content-index-row:mods/example-0.jar")
            .unwrap();
        let path = window
            .debug_bounds("content-index-cell:mods/example-0.jar")
            .unwrap();
        assert!(toolbar.bottom() < header.origin.y);
        assert_eq!(header.origin.x, row.origin.x);
        assert_eq!(header.size.width, row.size.width);
        assert!(path.size.width >= px(70.));
    }
    app.quit();
}

#[cfg(debug_assertions)]
#[path = "content_index/scrolling.rs"]
mod scrolling;

#[cfg(debug_assertions)]
fn content_with_rows(
    startup: crate::Startup,
    window: &mut Window,
    cx: &mut Context<'_, RootView>,
) -> RootView {
    let mut root = RootView::new(startup, window, cx);
    let id = root.instances.entries().next().unwrap().id();
    root.page = crate::panel::shell::Page::InstanceContent(id);
    root.sync_content_index(window, cx);
    root.content_index.update(cx, |panel, _| {
        panel.list_task = None;
        panel.entries = (0..49).map(fixture_row).collect::<Vec<_>>().into();
    });
    root
}

#[cfg(debug_assertions)]
fn populated(
    events: DesktopEvents,
    window: &mut Window,
    cx: &mut Context<'_, ContentIndexDebug>,
) -> ContentIndexDebug {
    use axlauncher_state::profile::{self, Game};
    use axlauncher_storage::{DataDir, DataPath};

    let client = axlauncher_core::desktop::bootstrap::content_client(&events);
    let mut view = ContentIndexDebug::new(events, client, window, cx);
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let profiles = data.path(DataPath::Profiles);
    profile::create(profiles, "Fabulously Optimized", Game::new("1.21.11")).unwrap();
    let choices = axlauncher_core::desktop::instance_discovery::discover_root(
        &data,
        &axlauncher_core::desktop::instance_model::InstanceRoot::Workspace,
    )
    .instances
    .iter()
    .filter_map(|entry| Choice::from_entry(entry, false))
    .collect();
    view.set_inventory(Some(data.into()), choices, window, cx);
    assert!(view.scope.is_some());
    assert_eq!(view.subscriptions.len(), 2);
    // The layout fixture owns its rows for the lifetime of the test window.
    view.list_task = None;
    view.entries = (0..49).map(fixture_row).collect::<Vec<_>>().into();
    view
}

#[cfg(debug_assertions)]
fn fixture_row(index: usize) -> ContentEntry {
    use axlauncher_core::desktop::content::{ContentState, Platform, ResourceKind, UpdateState};

    let mut entry = ContentEntry::local(
        &format!("mods/example-{index}.jar"),
        ResourceKind::Mod,
        3,
        None,
        true,
        UpdateState::Unchecked,
    );
    entry.state = ContentState::Identified(Platform::Modrinth);
    entry
}

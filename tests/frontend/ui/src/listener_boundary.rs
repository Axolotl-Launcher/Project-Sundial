// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::Cell;
use std::rc::Rc;

use crate::prelude::*;
use crate::{
    App, AppContext, Context, IntoElement, Palette, QuietDialog, Render, WeakEntity, Window,
    WindowExt, div, kit, open_quiet_dialog,
};
use kit::{TestAppContext, VisualTestContext};

#[derive(Default)]
struct LeaseProbe {
    in_listener: Rc<Cell<bool>>,
    free_updates: usize,
    deferred_updates: usize,
    dialog_updates: usize,
    reentrant_updates: usize,
}

impl LeaseProbe {
    fn free_button(cx: &mut Context<'_, Self>) -> impl IntoElement {
        let free_owner = cx.weak_entity();
        crate::library::button("free-handler", crate::library::Tone::Normal, cx)
            .debug_selector(|| "free-handler".into())
            .label("Free")
            .on_click(move |_, _, cx| {
                free_owner.update(cx, Self::bump_free).ok();
            })
    }

    fn deferred_button(lease: Rc<Cell<bool>>, cx: &mut Context<'_, Self>) -> impl IntoElement {
        crate::library::button("deferred-handler", crate::library::Tone::Normal, cx)
            .debug_selector(|| "deferred-handler".into())
            .label("Deferred")
            .on_click(cx.listener(move |probe, _, window, cx| {
                probe.open_deferred(lease.clone(), window, cx);
            }))
    }

    fn dialog_button(lease: Rc<Cell<bool>>, cx: &mut Context<'_, Self>) -> impl IntoElement {
        crate::library::button("dialog-handler", crate::library::Tone::Normal, cx)
            .debug_selector(|| "dialog-handler".into())
            .label("Dialog")
            .on_click(cx.listener(move |probe, _, window, cx| {
                probe.open_dialog(lease.clone(), window, cx);
            }))
    }

    fn open_deferred(
        &mut self,
        lease: Rc<Cell<bool>>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        lease.set(true);
        let active = lease.clone();
        cx.defer_in(window, move |probe, _, cx| {
            probe.finish_deferred(&active, cx);
        });
        lease.set(false);
    }

    fn open_dialog(
        &mut self,
        lease: Rc<Cell<bool>>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let owner = cx.weak_entity();
        lease.set(true);
        let active = lease.clone();
        open_quiet_dialog(window, cx, move |dialog, _, cx| {
            Self::build_dialog(dialog, &owner, &active, cx)
        });
        lease.set(false);
    }

    fn reentrant_button(cx: &mut Context<'_, Self>) -> impl IntoElement {
        let reentrant_owner = cx.weak_entity();
        crate::library::button("reentrant-handler", crate::library::Tone::Normal, cx)
            .debug_selector(|| "reentrant-handler".into())
            .label("Reentrant")
            .on_click(cx.listener(move |_, _, _, cx| {
                reentrant_owner.update(cx, Self::bump_reentrant).ok();
            }))
    }

    fn bump_free(&mut self, cx: &mut Context<'_, Self>) {
        self.free_updates += 1;
        cx.notify();
    }

    fn finish_deferred(&mut self, lease: &Rc<Cell<bool>>, cx: &mut Context<'_, Self>) {
        assert!(
            !lease.get(),
            "deferred update ran during the listener lease"
        );
        self.deferred_updates += 1;
        cx.notify();
    }

    fn build_dialog(
        dialog: QuietDialog,
        owner: &WeakEntity<Self>,
        lease: &Rc<Cell<bool>>,
        cx: &mut App,
    ) -> QuietDialog {
        assert!(!lease.get(), "dialog builder ran during the listener lease");
        owner.update(cx, |probe, _| probe.dialog_updates += 1).ok();
        dialog.title("Boundary")
    }

    fn bump_reentrant(&mut self, _: &mut Context<'_, Self>) {
        self.reentrant_updates += 1;
    }
}

impl Render for LeaseProbe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let lease = self.in_listener.clone();
        div()
            .size_full()
            .p_4()
            .flex()
            .flex_col()
            .gap_2()
            .child(Self::free_button(cx))
            .child(Self::deferred_button(lease.clone(), cx))
            .child(Self::dialog_button(lease, cx))
            .child(Self::reentrant_button(cx))
    }
}

fn open_probe(app: &TestAppContext) -> kit::Result<(VisualTestContext, crate::Entity<LeaseProbe>)> {
    let (handle, probe) = crate::test_window!(app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(crate::WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| LeaseProbe::default())
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, app);
    window.simulate_resize(crate::size(crate::px(720.), crate::px(480.)));
    window.update(|window, cx| window.draw(cx).clear(cx));
    Ok((window, probe))
}

fn click(window: &mut VisualTestContext, selector: &'static str) {
    window.update(|window, cx| window.draw(cx).clear(cx));
    let bounds = window
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"));
    window.simulate_click(bounds.center(), crate::Modifiers::default());
}

#[test]
fn free_click_handler_updates_its_owner_without_a_listener_lease() -> kit::Result<()> {
    let app = TestAppContext::single();
    let (mut window, probe) = open_probe(&app)?;
    click(&mut window, "free-handler");
    assert_eq!(app.read(|cx| probe.read(cx).free_updates), 1);
    app.quit();
    Ok(())
}

#[test]
fn deferred_update_from_a_listener_applies_after_the_callback_returns() -> kit::Result<()> {
    let app = TestAppContext::single();
    let (mut window, probe) = open_probe(&app)?;
    click(&mut window, "deferred-handler");
    app.run_until_parked();
    assert!(!app.read(|cx| probe.read(cx).in_listener.get()));
    assert_eq!(app.read(|cx| probe.read(cx).deferred_updates), 1);
    app.quit();
    Ok(())
}

#[test]
fn listener_opened_dialog_builds_after_the_listener_lease_is_released() -> kit::Result<()> {
    let app = TestAppContext::single();
    let (mut window, probe) = open_probe(&app)?;
    click(&mut window, "dialog-handler");
    app.run_until_parked();
    window.update(|window, cx| {
        assert!(window.has_active_dialog(cx));
        window.draw(cx).clear(cx);
    });
    assert!(!app.read(|cx| probe.read(cx).in_listener.get()));
    assert!(app.read(|cx| probe.read(cx).dialog_updates) > 0);
    app.quit();
    Ok(())
}

#[test]
#[should_panic(expected = "cannot update")]
fn listener_update_of_its_own_entity_still_triggers_the_double_lease_panic() {
    let app = TestAppContext::single();
    let (mut window, _) = open_probe(&app).unwrap();
    click(&mut window, "reentrant-handler");
}

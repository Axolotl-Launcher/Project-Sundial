// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::{loader_kind, loader_label};
use super::{RootView, Sort, filters, group_name};
use crate::i18n::{interpolate, tr};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, Context, DesignIcon, Div, PageLayout, Window, div, h_flex,
    library::{self, Tone, button, choice},
    px,
};
use std::collections::BTreeSet;

#[derive(Clone, Copy)]
enum Field {
    Loader,
    Version,
    Group,
}

impl RootView {
    fn set_library_mode(
        &mut self,
        apply: impl FnOnce(&mut super::Filters),
        cx: &mut Context<'_, Self>,
    ) {
        apply(&mut self.library.filters);
        self.library_changed(cx);
    }

    fn set_library_filter(
        &mut self,
        field: Field,
        value: &Option<String>,
        cx: &mut Context<'_, Self>,
    ) {
        let f = &mut self.library.filters;
        match field {
            Field::Loader => f.loader.clone_from(value),
            Field::Version => f.version.clone_from(value),
            Field::Group => f.group.clone_from(value),
        }
        self.library_changed(cx);
    }

    pub(super) fn library_header(
        &self,
        count: usize,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let width = f32::from(window.viewport_size().width);
        PageLayout::new(window, cx).catalog_header(
            tr(cx, "navigation.instances"),
            self.library_tools(cx),
            self.library_filters(width, cx),
            self.library_sort(count, width, cx),
            cx,
        )
    }

    fn library_tools(&self, cx: &mut Context<'_, Self>) -> Div {
        let mode = &self.library.filters;
        let accent = cx.theme().sidebar_accent_foreground;
        let mut head = h_flex().gap_2();
        for (fav, icon, key) in [
            (false, DesignIcon::Boxes, "library.all"),
            (true, DesignIcon::Star, "library.favorites"),
        ] {
            let active = mode.favorites == fav;
            head = head.child(
                button(key, active_tone(active), cx)
                    .when(active, |b| b.text_color(accent))
                    .icon(icon)
                    .label(tr(cx, key))
                    .toggled(active)
                    .on_click(Self::change(cx, move |f| f.favorites = fav)),
            );
        }
        let mut layout = library::track(cx).rounded_full();
        for (list, icon, key) in [
            (true, DesignIcon::List, "instances.view-list"),
            (false, DesignIcon::LayoutGrid, "instances.view-grid"),
        ] {
            layout = layout.child(
                choice(key, list == mode.list, cx)
                    .rounded_full()
                    .debug_selector(move || key.into())
                    .px_0()
                    .w(px(30.))
                    .icon(icon)
                    .tooltip(tr(cx, key))
                    .accessibility_label(tr(cx, key))
                    .on_click(Self::change(cx, move |f| f.list = list)),
            );
        }
        head.child(div().flex_1())
            .child(
                button("library-create", Tone::Primary, cx)
                    .icon(DesignIcon::Plus)
                    .label(tr(cx, "library.new"))
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.show_new_instance(window, cx);
                    })),
            )
            .child(layout)
    }

    fn library_filters(&self, width: f32, cx: &mut Context<'_, Self>) -> Div {
        let loader = self.library_filter(Field::Loader, cx);
        let version = self.library_filter(Field::Version, cx);
        let group = self.library_filter(Field::Group, cx);
        let search = filters::search(&self.library.input, "library.search", cx);
        let row = library::tools(cx)
            .debug_selector(|| "library-filters".into())
            .child(loader)
            .child(search);
        if width < 820. {
            return axlauncher_ui::v_flex()
                .gap_1()
                .flex_shrink_0()
                .child(row)
                .child(h_flex().gap_2().child(version).child(group));
        }
        row.child(version).child(group)
    }

    fn library_filter(&self, field: Field, cx: &Context<'_, Self>) -> AnyElement {
        let f = &self.library.filters;
        let (key, icon, selected) = match field {
            Field::Loader => ("library.loaders", DesignIcon::Layers, &f.loader),
            Field::Version => ("library.versions", DesignIcon::Tag, &f.version),
            Field::Group => ("library.groups", DesignIcon::Folder, &f.group),
        };
        let values: BTreeSet<_> = self
            .instances
            .entries()
            .filter_map(|entry| match field {
                Field::Loader => Some(loader_kind(entry).to_owned()),
                Field::Version => entry.game()?.base().map(str::to_owned),
                Field::Group => Some(group_name(entry, cx)),
            })
            .collect();
        let mut options = vec![(None, tr(cx, key).to_owned())];
        options.extend(values.into_iter().map(|value| {
            let label = match field {
                Field::Loader => loader_label(&value),
                _ => value.clone(),
            };
            (Some(value), label)
        }));
        filters::menu(
            key,
            icon,
            selected.clone(),
            options,
            cx.listener(move |view, value, _, cx| view.set_library_filter(field, value, cx)),
            cx,
        )
    }

    fn library_sort(&self, count: usize, width: f32, cx: &Context<'_, Self>) -> Div {
        let f = &self.library.filters;
        let mut modes = library::track(cx).rounded_full();
        for (group, key) in [(false, "library.flat"), (true, "library.grouped")] {
            modes = modes.child(
                choice(key, f.grouped == group, cx)
                    .rounded_full()
                    .label(tr(cx, key))
                    .on_click(Self::change(cx, move |f| f.grouped = group)),
            );
        }
        let sorts = [
            (Sort::Recent, "library.recent"),
            (Sort::Name, "library.name"),
            (Sort::Played, "library.playtime"),
        ]
        .map(|(sort, key)| (sort, tr(cx, key).to_owned()))
        .to_vec();
        let menu = filters::menu(
            "library-sort",
            DesignIcon::ArrowUpDown,
            f.sort,
            sorts,
            cx.listener(|view, sort, _, cx| view.set_library_mode(|f| f.sort = *sort, cx)),
            cx,
        );
        let label = interpolate(tr(cx, "library.count"), &[("count", &count.to_string())]);
        h_flex()
            .w_full()
            .flex_shrink_0()
            .gap_3()
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .when(width > 880., |v| v.mr_5())
                    .child(label),
            )
            .child(modes)
            .child(div().flex_1())
            .child(menu)
            .child(self.import_modpack_button(cx))
    }
}
fn active_tone(active: bool) -> Tone {
    if active { Tone::Subtle } else { Tone::Plain }
}

impl RootView {
    fn change<F: Fn(&mut super::Filters) + 'static>(
        cx: &Context<'_, RootView>,
        apply: F,
    ) -> impl Fn(&axlauncher_ui::ClickEvent, &mut axlauncher_ui::Window, &mut axlauncher_ui::App) + use<F>
    {
        let view = cx.weak_entity();
        move |_, _, cx| {
            RootView::update_root(&view, cx, |view, cx| view.set_library_mode(&apply, cx))
        }
    }
}

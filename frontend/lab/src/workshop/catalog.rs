// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{
    ActiveTheme, DesignIcon, Disableable, Div, IconName, div, h_flex, img, library, prelude::*, px,
    search_input, secondary_button, square_icon_button, v_flex,
};
impl Workshop {
    pub(super) fn files(&self, cx: &Context<'_, Self>) -> Div {
        let mut col = v_flex().gap_2().child(
            search_input(&self.search, false, false, cx)
                .id("workshop-file-search")
                .w_full(),
        );
        let query = self.search.read(cx).value().to_lowercase();
        if self.instance.is_none() {
            return self.instance_list(col, &query, cx);
        }
        col = col.child(
            secondary_button("all-instances", false, cx)
                .icon(IconName::ArrowLeft)
                .label(self.instance.clone().unwrap_or_default())
                .on_click(cx.listener(|this, _, window, cx| this.tab(Panel::Files, window, cx))),
        );
        let rows = self
            .instances
            .iter()
            .filter(|(_, (name, path))| {
                Some(name) == self.instance.as_ref() && path.to_lowercase().contains(&query)
            })
            .collect::<Vec<_>>();
        if rows.is_empty() {
            return col.child(tr(cx, "workshop.empty"));
        }
        col = col.child(self.paging(rows.len(), cx));
        for (i, (path, (_, label))) in rows.into_iter().skip(self.page * 12).take(12).enumerate() {
            let file = path.clone();
            col = col.child(
                secondary_button(("file", i), false, cx)
                    .icon(DesignIcon::FileBox)
                    .label(label.clone())
                    .tooltip(path.display().to_string())
                    .on_click(cx.listener(move |this, _, _, cx| this.load(file.clone(), cx))),
            );
        }
        col
    }
    fn instance_list(&self, mut col: Div, query: &str, cx: &Context<'_, Self>) -> Div {
        let names = self
            .instances
            .values()
            .map(|(name, _)| name)
            .filter(|name| name.to_lowercase().contains(query))
            .collect::<std::collections::BTreeSet<_>>();
        if names.is_empty() {
            return col.child(tr(cx, "workshop.empty"));
        }
        col = col.child(self.paging(names.len(), cx));
        for (i, name) in names.into_iter().skip(self.page * 12).take(12).enumerate() {
            col = col.child(Self::instance_row(i, name.clone(), cx));
        }
        col
    }
    fn paging(&self, count: usize, cx: &Context<'_, Self>) -> Div {
        let pages = count.div_ceil(12);
        let row = h_flex()
            .justify_between()
            .text_xs()
            .text_color(cx.theme().muted_foreground);
        if pages <= 1 {
            return row;
        }
        row.child(
            square_icon_button(
                "previous",
                DesignIcon::ChevronLeft,
                tr(cx, "workshop.previous"),
                false,
                cx,
            )
            .disabled(self.page == 0)
            .on_click(cx.listener(|this, _, _, cx| {
                this.page = this.page.saturating_sub(1);
                cx.notify();
            })),
        )
        .child(format!("{} / {pages}", self.page + 1))
        .child(
            square_icon_button(
                "next",
                DesignIcon::ChevronRight,
                tr(cx, "workshop.next"),
                false,
                cx,
            )
            .disabled(self.page + 1 >= pages)
            .on_click(cx.listener(|this, _, _, cx| {
                this.page += 1;
                cx.notify();
            })),
        )
    }
    pub(super) fn catalog(&self, doc: &Doc, cx: &Context<'_, Self>) -> Div {
        if self.panel == Panel::Replace
            && let Some(state) = &self.replacement
        {
            return self.confirm_replacement(state, cx);
        }
        let mut col = v_flex().gap_2().child(
            search_input(&self.search, false, false, cx)
                .id("workshop-block-search")
                .w_full(),
        );
        let Some(assets) = self.assets.as_deref() else {
            return col;
        };
        let zh = crate::i18n::language(cx) == "zh-CN";
        let query = self.search.read(cx).value().to_lowercase();
        let mut rows = catalog_rows(doc, assets, self.panel == Panel::Replace);
        rows.retain(|(s, _)| {
            s.key().to_lowercase().contains(&query)
                || assets.name(&s.name, zh).to_lowercase().contains(&query)
        });
        col = col.child(self.paging(rows.len(), cx));
        if rows.is_empty() {
            return col.child(tr(cx, "workshop.no-match"));
        }
        for (i, (state, count)) in rows.into_iter().skip(self.page * 12).take(12).enumerate() {
            col = col.child(Self::material_row(
                i,
                state,
                count,
                assets.name(&state.name, zh),
                !self.editor.selection.is_empty(),
                self.swatch(state),
                cx,
            ));
        }
        col
    }
}
fn catalog_rows<'a>(
    doc: &'a Doc,
    assets: &'a Assets,
    replace: bool,
) -> Vec<(&'a State, Option<u64>)> {
    if replace {
        return assets
            .replacements(doc.palette())
            .map(|s| (s, None))
            .collect();
    }
    let states = doc
        .palette()
        .iter()
        .map(|s| (&s.name, s))
        .collect::<BTreeMap<_, _>>();
    doc.materials()
        .iter()
        .filter_map(|mat| Some((*states.get(&mat.name)?, Some(mat.count))))
        .collect()
}
impl Workshop {
    fn material_row(
        i: usize,
        state: &State,
        count: Option<u64>,
        label: &str,
        selected: bool,
        image: Option<Arc<RenderImage>>,
        cx: &Context<'_, Self>,
    ) -> Div {
        let id = state.name.clone();
        let mut row = h_flex()
            .gap_2()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .children(image.map(|image| img(image).size(px(32.)).flex_shrink_0()))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(label.to_owned()))
                    .child(
                        div()
                            .truncate()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(state.key()),
                    ),
            );
        if let Some(n) = count {
            row = row.child(div().text_xs().child(format!("×{n}"))).child(
                square_icon_button(
                    ("material", i),
                    DesignIcon::ScanSearch,
                    tr(cx, "workshop.select"),
                    false,
                    cx,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.expand("material", &id, cx))),
            );
        }
        if selected {
            let replacement = state.clone();
            let preview = cx
                .listener(move |this, _, _, cx| this.preview_replacement(replacement.clone(), cx));
            row = row.child(
                square_icon_button(
                    ("replace", i),
                    DesignIcon::ArrowRight,
                    tr(cx, "workshop.replace"),
                    false,
                    cx,
                )
                .on_click(preview),
            );
        }
        row
    }
    pub(super) fn swatch(&self, state: &State) -> Option<Arc<RenderImage>> {
        let key = state.key();
        let mut cache = self.swatches.borrow_mut();
        if let Some(image) = cache.get(&key) {
            return Some(image.clone());
        }
        let image = swatch(self.assets.as_deref()?, state)?;
        cache.insert(key, image.clone());
        Some(image)
    }
}
fn swatch(assets: &Assets, state: &State) -> Option<Arc<RenderImage>> {
    let faces = assets.geometry(state);
    let camera = Camera {
        center: [0.5; 3],
        distance: 1.88,
        ortho: true,
        yaw: -0.75,
        pitch: -0.52,
        ..Camera::default()
    };
    let pixels = assets.raster([40, 40], camera.view([40, 40]), faces.iter());
    let image = image::RgbaImage::from_raw(40, 40, pixels)?;
    let image = Arc::new(RenderImage::new(vec![image::Frame::new(image)]));
    Some(image)
}

impl Workshop {
    fn confirm_replacement(&self, state: &State, cx: &Context<'_, Self>) -> Div {
        let replacement = state.clone();
        v_flex()
            .gap_2()
            .children(self.swatch(state).map(|image| img(image).size(px(40.))))
            .child(state.name.clone())
            .child(format!(
                "{} × {}",
                tr(cx, "workshop.selected"),
                self.editor.selection.len()
            ))
            .child(self.properties(state, cx))
            .child(
                primary_button("confirm-replacement", self.editor.selection.is_empty(), cx)
                    .label(tr(cx, "workshop.confirm"))
                    .on_click(cx.listener(move |this, _, _, cx| this.replace(&replacement, cx))),
            )
            .child(
                action("workshop.cancel", false, cx).on_click(cx.listener(|this, _, _, cx| {
                    this.replacement = None;
                    cx.notify();
                })),
            )
    }
    pub(super) fn update_property(&mut self, patch: &State, cx: &mut Context<'_, Self>) {
        if self.panel == Panel::Replace
            && let Some(state) = &mut self.replacement
        {
            state.properties.extend(patch.properties.clone());
            self.overrides.extend(patch.properties.clone());
            cx.notify();
        } else {
            self.patch(patch, cx);
        }
    }
}

impl Workshop {
    fn select_instance(&mut self, name: String, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.tab(Panel::Files, window, cx);
        self.instance = Some(name);
    }
    pub(super) fn preview_replacement(&mut self, state: State, cx: &mut Context<'_, Self>) {
        self.panel = Panel::Replace;
        self.overrides.clear();
        self.replacement = Some(state);
        cx.notify();
    }
}

impl Workshop {
    fn instance_row(i: usize, name: String, cx: &Context<'_, Self>) -> Button {
        secondary_button(("instance", i), false, cx)
            .icon(DesignIcon::Boxes)
            .label(name.clone())
            .on_click(cx.listener(move |this, _, window, cx| {
                this.select_instance(name.clone(), window, cx)
            }))
    }
}

impl Workshop {
    pub(super) fn properties(&self, state: &State, cx: &Context<'_, Self>) -> Div {
        let mut col = v_flex().gap_2();
        let Some(assets) = self.assets.as_deref() else {
            return col;
        };
        for (i, (key, value)) in state.properties.iter().enumerate() {
            col = col.child(Self::options(assets, state, i, key, value, cx));
        }
        col
    }
}
impl Workshop {
    fn options(
        assets: &Assets,
        state: &State,
        i: usize,
        key: &str,
        value: &str,
        cx: &Context<'_, Self>,
    ) -> Div {
        let mut row = library::track(cx).flex_wrap();
        for (j, option) in assets.values(state, key).into_iter().enumerate() {
            let patch = State {
                name: state.name.clone(),
                properties: BTreeMap::from([(key.to_owned(), option.clone())]),
            };
            row = row.child(
                library::choice(("property", i * 1024 + j), option == value, cx)
                    .label(option)
                    .on_click(cx.listener(move |this, _, _, cx| this.update_property(&patch, cx))),
            );
        }
        v_flex()
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(key.to_owned()),
            )
            .child(row)
    }
}

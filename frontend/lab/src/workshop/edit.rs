// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
const LIMIT: usize = 250_000;
impl Workshop {
    pub(super) fn pick(&mut self, block: Option<Block>, double: bool, cx: &mut Context<'_, Self>) {
        let editor = &mut self.editor;
        let Some(doc) = &editor.doc else { return };
        if editor.tool == Tool::Spacing {
            return;
        }
        if double && let Some((_, pos)) = block {
            editor.camera.center = camera::add(editor.filter.offset(doc, pos), [0.5; 3]);
            editor.camera.distance = 5.;
        }
        if editor.tool == Tool::Box
            && let (Some(a), Some(b)) = (editor.anchor, block)
            && a.0 == b.0
        {
            let doc = doc.clone();
            self.select_many(move || cuboid(&doc, a, b), cx);
            return;
        }
        select(editor, block);
        self.rebuild(cx);
    }
    pub(super) fn expand(&mut self, mode: &'static str, name: &str, cx: &mut Context<'_, Self>) {
        let Some(doc) = self.editor.doc.clone() else {
            return;
        };
        let first = self.editor.selection.iter().min().copied();
        let name = name.to_owned();
        self.select_many(move || expanded(&doc, first, mode, &name), cx);
    }
    fn select_many(
        &mut self,
        collect: impl FnOnce() -> Selection + Send + 'static,
        cx: &mut Context<'_, Self>,
    ) {
        self.editor.selection = Arc::default();
        self.editor.anchor = None;
        self.rebuild(cx);
        let message = tr(cx, "workshop.selection-limit");
        self.job(
            cx,
            move |_| {
                let selection = collect();
                (selection.len() <= LIMIT)
                    .then_some(selection)
                    .ok_or_else(|| message.to_owned())
            },
            |this, selection, cx| {
                this.editor.selection = Arc::new(selection);
                this.panel = Panel::Edit;
                this.rebuild(cx);
            },
        );
    }
    pub(super) fn change(&mut self, state: Option<State>, patch: bool, cx: &mut Context<'_, Self>) {
        let Some(doc) = self.editor.doc.clone() else {
            return;
        };
        let selected = if patch {
            Arc::new(
                self.editor
                    .selection
                    .iter()
                    .min()
                    .copied()
                    .into_iter()
                    .collect(),
            )
        } else {
            self.editor.selection.clone()
        };
        if selected.is_empty() {
            return;
        }
        let delete = state.is_none();
        let mode = if patch {
            EditMode::Patch
        } else {
            EditMode::Replace {
                overrides: self.overrides.clone(),
            }
        };
        self.job(
            cx,
            move |_| {
                let edits = selected
                    .iter()
                    .map(|&(r, position)| PreviewBlockEdit {
                        region_id: doc.regions()[r].id.clone(),
                        position,
                        palette_index: 0,
                    })
                    .collect();
                doc.edit(edits, state, mode)
            },
            move |this, doc, cx| {
                this.after_edit(delete);
                this.panel = Panel::Edit;
                this.commit(doc, false, cx);
            },
        );
    }
    pub(super) fn transform(&mut self, op: Transform, cx: &mut Context<'_, Self>) {
        let Some(doc) = self.editor.doc.clone() else {
            return;
        };
        self.job(
            cx,
            move |_| doc.transform(op),
            |this, doc, cx| this.commit(doc, true, cx),
        );
    }
    fn commit(&mut self, doc: Doc, reset: bool, cx: &mut Context<'_, Self>) {
        if let Some(old) = self.editor.doc.replace(Arc::new(doc)) {
            self.editor.undo.push_back(old);
        }
        if self.editor.undo.len() > 50 {
            self.editor.undo.pop_front();
        }
        self.editor.redo.clear();
        self.editor.anchor = None;
        if reset {
            self.reset_scene();
            self.slides(cx);
        }
        self.rebuild(cx);
    }
    fn reset_scene(&mut self) {
        let editor = &mut self.editor;
        let Some(doc) = &editor.doc else { return };
        editor.selection = Arc::default();
        editor.anchor = None;
        editor.measure.clear();
        editor.filter = Filters::initial(doc);
        editor.camera = Camera::fit(doc, 0.);
    }
    pub(super) fn undo(&mut self, redo: bool, cx: &mut Context<'_, Self>) {
        let editor = &mut self.editor;
        let next = if redo {
            editor.redo.pop()
        } else {
            editor.undo.pop_back()
        };
        let Some(doc) = next else { return };
        let Some(old) = editor.doc.replace(doc) else {
            return;
        };
        if redo {
            editor.undo.push_back(old);
        } else {
            editor.redo.push(old);
        }
        self.reset_scene();
        self.slides(cx);
        self.rebuild(cx);
    }
}
fn cuboid(doc: &Doc, (region, a): Block, (_, b): Block) -> Selection {
    let range = |i: usize| a[i].min(b[i])..=a[i].max(b[i]);
    doc.chunks(region)
        .filter(|(at, _)| {
            (0..3).all(|i| {
                (range(i).start().div_euclid(16)..=range(i).end().div_euclid(16)).contains(&at[i])
            })
        })
        .flat_map(|(at, chunk)| mesh::chunk_blocks(region, at, chunk))
        .map(|(block, _)| block)
        .filter(|(_, p)| (0..3).all(|i| range(i).contains(&p[i])))
        .take(LIMIT + 1)
        .collect()
}
fn connected(doc: &Doc, (region, start): Block) -> Selection {
    let mut selected = Selection::new();
    let mut queue = VecDeque::from([start]);
    while let Some(pos) = queue.pop_front() {
        if doc.block(region, pos) == 0 || !selected.insert((region, pos)) {
            continue;
        }
        if selected.len() > LIMIT {
            break;
        }
        for (i, step) in (0..3).flat_map(|i| [-1, 1].map(move |step| (i, step))) {
            let mut next = pos;
            next[i] = pos[i].saturating_add(step);
            queue.push_back(next);
        }
    }
    selected
}

impl Workshop {
    fn after_edit(&mut self, delete: bool) {
        if delete {
            self.editor.selection = Arc::default();
        }
    }
}
fn select(editor: &mut Editor, block: Option<Block>) {
    if editor.tool == Tool::Measure {
        let Some(b) = block else { return };
        if editor.measure.len() == 2 {
            editor.measure.clear();
        }
        editor.measure.push(b);
        return;
    }
    let Some(b) = block else {
        editor.anchor = None;
        editor.selection = Arc::default();
        return;
    };
    editor.anchor = (editor.tool == Tool::Box).then_some(b);
    editor.selection = Arc::new(Selection::from([b]));
}
impl Workshop {
    pub(super) fn replace(&mut self, state: &State, cx: &mut Context<'_, Self>) {
        self.change(Some(state.clone()), false, cx);
    }
    pub(super) fn patch(&mut self, state: &State, cx: &mut Context<'_, Self>) {
        self.change(Some(state.clone()), true, cx);
    }
}

fn expanded(doc: &Doc, first: Option<Block>, mode: &str, name: &str) -> Selection {
    if mode == "connected" {
        first.map(|b| connected(doc, b)).unwrap_or_default()
    } else {
        mesh::blocks(doc)
            .filter(|((_, p), index)| match mode {
                "material" => doc.palette()[*index].name == name,
                "layer" => first.is_some_and(|(_, a)| p[1] == a[1]),
                _ => first.is_some_and(|(r, a)| *index == doc.block(r, a) as usize),
            })
            .map(|(b, _)| b)
            .take(LIMIT + 1)
            .collect()
    }
}

// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

mod assets;
mod camera;
mod catalog;
mod containers;
mod edit;
mod fluid;
mod inspector;
mod io;
mod mesh;
mod selection;
mod software;
mod stage;
mod start;
#[cfg(test)]
#[path = "../../../tests/frontend/lab/src/workshop.rs"]
mod tests;
#[cfg(test)]
pub(crate) use tests::schematic_file;
mod toolbar;
mod view;

use crate::cover::Cover;
use crate::i18n::tr;
use assets::Assets;
use axlauncher_core::desktop::{
    data::DataRoot,
    schematic::{
        EditMode, PreviewBlockEdit, PreviewBlockState as State, PreviewSession as Doc,
        PreviewTransform as Transform, files,
    },
};
use axlauncher_ui::{
    AppContext, Context, Entity, FocusHandle, InputEvent, InputState, RenderImage, Window,
};
use axlauncher_ui::{Button, SliderEvent, SliderState, primary_button, secondary_button};
use camera::Camera;
use camera::V;
use mesh::Scene;
use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Tool {
    #[default]
    Select,
    Box,
    Measure,
    Spacing,
}
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Panel {
    #[default]
    Edit,
    Materials,
    Replace,
    Info,
    Files,
    Export,
}
#[derive(Clone)]
enum DocumentAction {
    Open(PathBuf),
    Close,
}
#[derive(Default)]
struct Editor {
    doc: Option<Arc<Doc>>,
    saved: std::sync::Weak<Doc>,
    pending: Option<DocumentAction>,
    path: PathBuf,
    undo: VecDeque<Arc<Doc>>,
    redo: Vec<Arc<Doc>>,
    anchor: Option<Block>,
    selection: Arc<Selection>,
    measure: Vec<Block>,
    filter: Filters,
    tool: Tool,
    camera: Camera,
}
#[derive(Default)]
struct Stage {
    generation: Arc<()>,
    scene: Option<Scene>,
    image: Option<Arc<RenderImage>>,
    pixels: Option<Arc<image::RgbaImage>>,
    viewport: [f32; 4],
    dirty: bool,
    rebuild: bool,
    drag: Option<stage::Drag>,
    keys: HashSet<String>,
    tick: Option<Instant>,
}
pub(crate) struct Workshop {
    assets: Option<Arc<Assets>>,
    asset_task: Option<axlauncher_ui::Task<()>>,
    cottage: Option<Entity<Cover>>,
    swatches: std::cell::RefCell<BTreeMap<String, Arc<RenderImage>>>,
    sliders: Option<[Entity<axlauncher_ui::SliderState>; 2]>,
    root: Option<DataRoot>,
    recent: Vec<PathBuf>,
    instances: BTreeMap<PathBuf, (String, String)>,
    instance: Option<String>,
    replacement: Option<State>,
    overrides: BTreeMap<String, String>,
    history_queue: VecDeque<(DataRoot, Option<files::Change>, u64)>,
    history_running: bool,
    editor: Editor,
    stage: Stage,
    panel: Panel,
    collapsed: bool,
    focus: FocusHandle,
    search: Entity<InputState>,
    busy: Option<Arc<AtomicBool>>,
    error: Option<String>,
    page: usize,
    history_epoch: u64,
}
impl Workshop {
    pub fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr(cx, "workshop.search")));
        cx.subscribe(&search, Self::search_event).detach();
        Self {
            assets: None,
            asset_task: None,
            cottage: None,
            swatches: std::cell::RefCell::default(),
            sliders: None,
            root: None,
            recent: Vec::new(),
            instances: BTreeMap::new(),
            instance: None,
            replacement: None,
            overrides: BTreeMap::new(),
            history_queue: VecDeque::new(),
            history_running: false,
            editor: Editor::default(),
            stage: Stage {
                scene: Some(Scene::default()),
                ..Stage::default()
            },
            panel: Panel::Edit,
            collapsed: false,
            focus: cx.focus_handle(),
            search,
            busy: None,
            error: None,
            page: 0,
            history_epoch: 0,
        }
    }
    pub fn open(&mut self, root: Option<DataRoot>, cx: &mut Context<'_, Self>) {
        if self.root.as_ref().map(DataRoot::identity) != root.as_ref().map(DataRoot::identity) {
            self.unload(cx);
            self.recent.clear();
            self.instances.clear();
            self.history_epoch += 1;
        }
        self.root = root;
        self.resume_assets(cx);
        self.start_cover(cx);
        self.history(None, cx);
    }
    fn start_cover(&mut self, cx: &mut Context<'_, Self>) {
        if self.editor.doc.is_none() && self.cottage.is_none() {
            self.cottage = Some(Cover::load(
                include_bytes!("workshop/assets/cottage.webp"),
                cx,
            ));
            cx.notify();
        }
    }

    pub fn close(&mut self, cx: &mut Context<'_, Self>) {
        self.cottage = None;
        self.retire_assets(cx);
        self.drop_frame(cx);
        self.stage = Stage {
            scene: Some(Scene::default()),
            dirty: self.editor.doc.is_some(),
            rebuild: self.editor.doc.is_some(),
            ..Stage::default()
        };
        self.cancel(cx);
    }
    fn cancel(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(flag) = self.busy.take() {
            flag.store(true, Ordering::Relaxed);
        }
        cx.notify();
    }
    pub(super) fn drop_frame(&mut self, cx: &mut Context<'_, Self>) {
        for (_, image) in std::mem::take(self.swatches.get_mut()) {
            cx.drop_image(image, None);
        }

        if let Some(old) = self.stage.image.take() {
            cx.drop_image(old, None);
        }
    }
    fn redraw(&mut self, cx: &mut Context<'_, Self>) {
        self.stage.dirty = true;
        cx.notify();
    }
    fn rebuild(&mut self, cx: &mut Context<'_, Self>) {
        self.stage.rebuild = true;
        self.redraw(cx);
    }
    fn tab(&mut self, panel: Panel, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.collapsed = false;
        self.panel = panel;
        self.instance = None;
        self.replacement = None;
        self.page = 0;
        self.search
            .update(cx, |search, cx| search.set_value("", window, cx));
        window.focus(&self.focus, cx);
        cx.notify();
    }
    fn job<T: Send + 'static>(
        &mut self,
        cx: &mut Context<'_, Self>,
        work: impl FnOnce(&AtomicBool) -> Result<T, String> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<'_, Self>) + 'static,
    ) {
        self.cancel(cx);
        self.error = None;
        let flag = Arc::new(AtomicBool::new(false));
        self.busy = Some(flag.clone());
        let task = cx.background_spawn(async move {
            let result = work(&flag);
            (flag, result)
        });
        cx.spawn(async move |view, cx| {
            let (flag, result) = task.await;
            view.update(cx, |this, cx| this.finish_job(flag, result, done, cx))
                .unwrap_or_else(|e| tracing::debug!(%e,"Workshop closed"));
        })
        .detach();
    }
}

impl Workshop {
    fn search_event(
        &mut self,
        _: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(event, InputEvent::Change) {
            self.page = 0;
            cx.notify();
        }
    }
    fn finish_job<T>(
        &mut self,
        flag: Arc<AtomicBool>,
        result: Result<T, String>,
        done: impl FnOnce(&mut Self, T, &mut Context<'_, Self>),
        cx: &mut Context<'_, Self>,
    ) {
        if flag.load(Ordering::Relaxed) {
            return;
        }
        self.busy = None;
        match result {
            Ok(v) => done(self, v, cx),
            Err(e) => self.error = Some(e),
        }
        cx.notify();
    }
}

type Block = (usize, [i32; 3]);
type Selection = HashSet<Block>;
#[derive(Clone, Default)]
struct Filters {
    pub hidden: Arc<Selection>,
    pub only: Option<Arc<Selection>>,
    pub regions: HashSet<usize>,
    pub ceiling: i32,
    pub spacing: u8,
    pub translucent: bool,
    pub seamless: bool,
    pub grid: bool,
    pub bounds: bool,
}
impl Filters {
    pub fn initial(doc: &Doc) -> Self {
        Self {
            ceiling: doc.max()[1],
            grid: true,
            bounds: true,
            translucent: true,
            seamless: true,
            ..Self::default()
        }
    }
    pub fn visible(&self, block: Block) -> bool {
        block.1[1] <= self.ceiling
            && !self.regions.contains(&block.0)
            && !self.hidden.contains(&block)
            && self.only.as_ref().is_none_or(|s| s.contains(&block))
    }
    pub fn offset(&self, doc: &Doc, p: [i32; 3]) -> V {
        let mut delta = std::array::from_fn(|i| (i64::from(p[i]) - i64::from(doc.min()[i])) as f32);
        delta[1] *= 1. + self.spacing as f32 / 100.;
        delta
    }
}

fn action(key: &'static str, active: bool, cx: &axlauncher_ui::App) -> Button {
    action_with_id(key, key, active, cx)
}

fn action_with_id(
    id: &'static str,
    key: &'static str,
    active: bool,
    cx: &axlauncher_ui::App,
) -> Button {
    let button = if active {
        primary_button(id, false, cx)
    } else {
        secondary_button(id, false, cx)
    };
    button.compact().label(tr(cx, key))
}
impl Workshop {
    fn slides(&mut self, cx: &mut Context<'_, Self>) {
        let Some(doc) = &self.editor.doc else { return };
        let min = doc.min()[1];
        let max = doc.max()[1];
        let layer = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max(max.saturating_sub(min).max(1) as f32)
                .step(1.)
                .default_value(self.editor.filter.ceiling.saturating_sub(min) as f32)
        });
        let spacing = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max(100.)
                .step(10.)
                .default_value(self.editor.filter.spacing as f32)
        });
        cx.subscribe(&layer, move |this, _, e: &SliderEvent, cx| {
            let (SliderEvent::Change(v) | SliderEvent::Release(v)) = e;
            this.editor.filter.ceiling = min.saturating_add(v.start().round() as i32).min(max);
            this.rebuild(cx);
        })
        .detach();
        cx.subscribe(&spacing, |this, _, e: &SliderEvent, cx| {
            let (SliderEvent::Change(v) | SliderEvent::Release(v)) = e;
            this.editor.filter.spacing = v.start().round() as u8;
            this.reveal_layers();
            this.rebuild(cx);
        })
        .detach();
        self.sliders = Some([layer, spacing]);
    }
    fn tab_button(&self, panel: Panel, key: &'static str, cx: &Context<'_, Self>) -> Button {
        action(key, self.panel == panel, cx)
            .on_click(cx.listener(move |this, _, window, cx| this.tab(panel, window, cx)))
    }
    fn reveal_layers(&mut self) {
        if let Some(doc) = &self.editor.doc {
            self.editor.filter.ceiling = doc.max()[1];
        }
    }
}

// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::choose_file;
use std::io::Cursor;

/// Delay before retiring an unused workshop asset.
const RETIRE_DELAY: std::time::Duration = std::time::Duration::from_secs(30);

impl Workshop {
    pub(super) fn history(&mut self, change: Option<files::Change>, cx: &mut Context<'_, Self>) {
        let Some(root) = self.root.clone() else {
            return;
        };
        self.history_epoch += 1;
        self.history_queue
            .push_back((root, change, self.history_epoch));
        self.next_history(cx);
    }
    fn next_history(&mut self, cx: &mut Context<'_, Self>) {
        if self.history_running {
            return;
        }
        let Some((root, change, epoch)) = self.history_queue.pop_front() else {
            return;
        };
        self.history_running = true;
        let task = cx.background_spawn(async move { files::recent(&root, change) });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            view.update(cx, |this, cx| this.history_result(epoch, result, cx))
                .unwrap_or_else(|e| tracing::debug!(%e,"Workshop closed"));
        })
        .detach();
    }
    pub(super) fn choose(&mut self, cx: &mut Context<'_, Self>) {
        let selection = choose_file(tr(cx, "workshop.open"), cx);
        cx.spawn(async move |view, cx| {
            let result = selection.await;
            view.update(cx, |this, cx| this.chosen(result, cx))
                .unwrap_or_else(|e| tracing::debug!(%e,"Workshop closed"));
        })
        .detach();
    }
    pub(super) fn list(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(root) = self.root.clone() else {
            return;
        };
        self.tab(Panel::Files, window, cx);
        self.instances.clear();
        self.job(
            cx,
            move |_| files::instances(&root),
            |this, list, _| this.instances = list,
        );
    }
    pub(crate) fn load(&mut self, path: PathBuf, cx: &mut Context<'_, Self>) {
        if !crate::is_schematic(&path) {
            self.error = Some(tr(cx, "workshop.invalid").into());
            cx.notify();
            return;
        }
        self.request_document(DocumentAction::Open(path), cx);
    }
    pub(super) fn request_document(&mut self, action: DocumentAction, cx: &mut Context<'_, Self>) {
        if let Some(doc) = &self.editor.doc
            && !self.editor.saved.ptr_eq(&Arc::downgrade(doc))
        {
            self.editor.pending = Some(action);
            cx.notify();
        } else {
            self.switch_document(action, cx);
        }
    }
    pub(super) fn confirm_discard(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(action) = self.editor.pending.take() else {
            return;
        };
        let Some(doc) = self.editor.doc.clone() else {
            return;
        };
        let view = cx.entity();
        window.defer(cx, move |window, cx| {
            axlauncher_ui::open_quiet_confirmation(
                window,
                cx,
                axlauncher_ui::ConfirmationKind::Destructive,
                tr(cx, "workshop.discard-title"),
                tr(cx, "workshop.discard-body"),
                (tr(cx, "workshop.cancel"), tr(cx, "workshop.discard")),
                move |_, cx| view.update(cx, |this, cx| this.discard(&doc, action.clone(), cx)),
            );
        });
    }
    fn discard(&mut self, doc: &Arc<Doc>, action: DocumentAction, cx: &mut Context<'_, Self>) {
        if self
            .editor
            .doc
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, doc))
        {
            self.switch_document(action, cx);
        }
    }
    fn switch_document(&mut self, action: DocumentAction, cx: &mut Context<'_, Self>) {
        let DocumentAction::Open(path) = action else {
            self.unload(cx);
            return self.start_cover(cx);
        };
        self.job(
            cx,
            move |flag| {
                let doc = axlauncher_core::desktop::schematic::open(&path, flag)?;
                Ok((path, doc, Assets::get()?))
            },
            |this, (path, doc, assets), cx| {
                this.asset_task = None;
                this.assets = Some(assets);
                this.cottage = None;
                let doc = Arc::new(doc);
                this.editor = Editor {
                    saved: Arc::downgrade(&doc),
                    camera: Camera::fit(&doc, 0.),
                    filter: Filters::initial(&doc),
                    path: path.clone(),
                    doc: Some(doc),
                    ..Editor::default()
                };
                this.slides(cx);
                this.panel = Panel::Edit;
                this.collapsed = false;
                this.stage.pixels = None;
                this.drop_frame(cx);
                this.history(Some(files::Change::Visit(path)), cx);
                this.rebuild(cx);
            },
        );
    }
    pub(super) fn export(&mut self, ext: &'static str, cx: &mut Context<'_, Self>) {
        let Some(doc) = self.editor.doc.clone() else {
            return;
        };
        let path = &self.editor.path;
        let Some(parent) = path.parent() else { return };
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let suffix = if matches!(ext, "json" | "csv") {
            "materials"
        } else {
            "export"
        };
        let prompt = cx.prompt_for_new_path(parent, Some(&format!("{stem}-{suffix}.{ext}")));
        cx.spawn(async move |view, cx| {
            let result = prompt.await;
            let chosen = result
                .map_err(|e| e.to_string())
                .and_then(|r| r.map_err(|e| e.to_string()));
            view.update(cx, |this, cx| this.save_as(chosen, doc, ext, cx))
                .unwrap_or_else(|e| tracing::debug!(%e,"Workshop closed"));
        })
        .detach();
    }
}
fn encode(doc: &Doc, ext: &str, frame: Option<Arc<image::RgbaImage>>) -> Result<Vec<u8>, String> {
    let materials = doc.materials();
    match ext {
        "json" => serde_json::to_vec_pretty(
            &materials
                .iter()
                .map(|m| serde_json::json!({"name":m.name,"count":m.count}))
                .collect::<Vec<_>>(),
        )
        .map_err(|e| e.to_string()),
        "csv" => {
            let mut text = String::from("block,count");
            for m in materials {
                let name = csv_name(&m.name);
                text.push_str(&format!("\r\n{name},{}", m.count));
            }
            Ok(text.into_bytes())
        }
        "png" => {
            let mut pixels = frame.ok_or("No frame available")?.as_ref().clone();
            for p in pixels.pixels_mut() {
                p.0.swap(0, 2);
            }
            let mut bytes = Cursor::new(Vec::new());
            pixels
                .write_to(&mut bytes, image::ImageFormat::Png)
                .map_err(|e| e.to_string())?;
            Ok(bytes.into_inner())
        }
        _ => axlauncher_core::desktop::schematic::export(doc, ext == "litematic"),
    }
}

impl Workshop {
    fn history_result(
        &mut self,
        epoch: u64,
        result: Result<Vec<PathBuf>, String>,
        cx: &mut Context<'_, Self>,
    ) {
        self.history_running = false;
        self.next_history(cx);
        if self.history_epoch != epoch {
            return;
        }
        match result {
            Ok(paths) => self.recent = paths,
            Err(e) => self.error = Some(e),
        }
        cx.notify();
    }
    fn chosen(&mut self, result: Result<Option<PathBuf>, String>, cx: &mut Context<'_, Self>) {
        match result {
            Ok(Some(path)) => self.load(path, cx),
            Err(e) => {
                self.error = Some(e);
                cx.notify();
            }
            Ok(None) => {}
        }
    }
    pub(super) fn unload(&mut self, cx: &mut Context<'_, Self>) {
        self.editor = Editor::default();
        self.close(cx);
        self.sliders = None;
        self.replacement = None;
        self.panel = Panel::Edit;
        self.collapsed = false;
        self.error = None;
    }
    fn save_as(
        &mut self,
        result: Result<Option<PathBuf>, String>,
        doc: Arc<Doc>,
        ext: &'static str,
        cx: &mut Context<'_, Self>,
    ) {
        if !self
            .editor
            .doc
            .as_ref()
            .is_some_and(|d| Arc::ptr_eq(d, &doc))
        {
            return;
        }
        let path = match result {
            Ok(Some(p)) => p,
            Ok(None) => return,
            Err(e) => {
                self.error = Some(e);
                cx.notify();
                return;
            }
        };
        let saved = matches!(ext, "litematic" | "schem").then(|| Arc::downgrade(&doc));
        let snapshot = if ext == "png" { self.snapshot() } else { None };
        self.job(
            cx,
            move |flag| {
                let frame = snapshot
                    .map(|snapshot| snapshot.capture(&doc))
                    .transpose()?;
                write_export(&doc, ext, frame, &path, flag)
            },
            move |this, (), _| {
                this.editor.saved = saved.unwrap_or_else(|| this.editor.saved.clone());
                this.panel = Panel::Edit;
            },
        );
    }
}
fn write_export(
    doc: &Doc,
    ext: &str,
    frame: Option<Arc<image::RgbaImage>>,
    path: &std::path::Path,
    flag: &AtomicBool,
) -> Result<(), String> {
    let bytes = encode(doc, ext, frame)?;
    if flag.load(Ordering::Relaxed) {
        return Ok(());
    }
    files::save(path, &bytes)
}
pub(super) fn csv_name(name: &str) -> String {
    let escaped;
    let name = if name
        .trim_start()
        .starts_with(['=', '+', '-', '@', '＝', '＋', '－', '＠'])
        || name.starts_with(['\t', '\n', '\r'])
    {
        escaped = format!("'{name}");
        &escaped
    } else {
        name
    };
    if name.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", name.replace('"', "\"\""))
    } else {
        name.to_owned()
    }
}

impl Workshop {
    pub(super) fn resume_assets(&mut self, cx: &mut Context<'_, Self>) {
        if self.editor.doc.is_none() {
            return;
        }
        self.asset_task = None;
        if self.assets.is_some() {
            return;
        }
        let load = cx.background_spawn(async { Assets::get() });
        self.asset_task = Some(cx.spawn(async move |view, cx| {
            let result = load.await;
            view.update(cx, |this, cx| this.assets_loaded(result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Workshop closed"));
        }));
    }

    fn assets_loaded(&mut self, result: Result<Arc<Assets>, String>, cx: &mut Context<'_, Self>) {
        self.asset_task = None;
        match result {
            Ok(assets) => self.assets = Some(assets),
            Err(error) => self.error = Some(error),
        }
        cx.notify();
    }

    fn release_assets(&mut self, cx: &mut Context<'_, Self>) {
        self.asset_task = None;
        let assets = self.assets.take();
        cx.background_spawn(async move { drop(assets) }).detach();
    }

    pub(super) fn retire_assets(&mut self, cx: &mut Context<'_, Self>) {
        if self.assets.is_none() {
            self.asset_task = None;
            return;
        }
        if self.asset_task.is_some() {
            return;
        }
        let delay = cx.background_executor().timer(RETIRE_DELAY);
        self.asset_task = Some(cx.spawn(async move |view, cx| {
            delay.await;
            view.update(cx, Self::release_assets)
                .unwrap_or_else(|error| tracing::debug!(%error, "Workshop closed"));
        }));
    }
}

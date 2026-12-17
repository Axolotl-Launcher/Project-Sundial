// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::choose_file;
use std::io::Cursor;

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
        self.job(
            cx,
            move |flag| {
                let doc = axlauncher_core::desktop::schematic::open(&path, flag)?;
                Assets::get()?;
                Ok((path, doc))
            },
            |this, (path, doc), cx| {
                this.editor = Editor {
                    camera: Camera::fit(&doc, 0.),
                    filter: Filters::initial(&doc),
                    path: path.clone(),
                    doc: Some(Arc::new(doc)),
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
        let frame = self.stage.pixels.clone();
        cx.spawn(async move |view, cx| {
            let result = prompt.await;
            let chosen = result
                .map_err(|e| e.to_string())
                .and_then(|r| r.map_err(|e| e.to_string()));
            view.update(cx, |this, cx| this.save_as(chosen, doc, frame, ext, cx))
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
        self.close(cx);
        self.drop_frame(cx);
        self.editor = Editor::default();
        self.sliders = None;
        self.replacement = None;
        self.stage = Stage {
            scene: Some(Scene::default()),
            ..Stage::default()
        };
        self.panel = Panel::Edit;
        self.collapsed = false;
        self.error = None;
    }
    pub(super) fn drop_frame(&mut self, cx: &mut Context<'_, Self>) {
        for (_, image) in std::mem::take(self.swatches.get_mut()) {
            cx.drop_image(image, None);
        }

        if let Some(old) = self.stage.image.take() {
            cx.drop_image(old, None);
        }
    }
    fn save_as(
        &mut self,
        result: Result<Option<PathBuf>, String>,
        doc: Arc<Doc>,
        frame: Option<Arc<image::RgbaImage>>,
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
        self.job(
            cx,
            move |flag| write_export(&doc, ext, frame, &path, flag),
            |this, (), _| this.panel = Panel::Edit,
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
fn csv_name(name: &str) -> String {
    if name.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", name.replace('"', "\"\""))
    } else {
        name.to_owned()
    }
}

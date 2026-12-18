// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn csv_names_cannot_start_formulas() {
    for name in ["=1+1:x", "+x", "-x", "@x", "  =x"] {
        assert_eq!(io::csv_name(name), format!("'{name}"));
    }
    assert_eq!(io::csv_name("minecraft:stone"), "minecraft:stone");
    assert_eq!(io::csv_name("=sum(1,2)"), r#""'=sum(1,2)""#);
}

pub(super) fn check_pending_frame(editor: &mut Workshop) {
    let doc = editor.editor.doc.as_ref().unwrap();
    let old = Arc::new(image::RgbaImage::new(1, 1));
    editor.stage.pixels = Some(old.clone());
    editor.stage.dirty = true;
    let frame = editor.snapshot().capture(doc).unwrap();
    assert!(frame.width() > 1 && frame.height() > 1);
    assert!(!Arc::ptr_eq(&old, &frame));
}

pub(super) fn check_discard(editor: &mut Workshop, cx: &mut Context<'_, Workshop>) {
    editor.load(PathBuf::from("another.schem"), cx);
    assert!(matches!(
        editor.editor.pending.take(),
        Some(DocumentAction::Open(_))
    ));
    editor.request_document(DocumentAction::Close, cx);
    assert!(matches!(
        editor.editor.pending.take(),
        Some(DocumentAction::Close)
    ));
    assert!(editor.busy.is_none());
    assert!(editor.editor.doc.is_some());
}

pub(super) fn select_box(window: &mut VisualTestContext, view: &Entity<Workshop>) {
    let doc = fixture();
    Assets::get().unwrap();
    window.update(|_, cx| {
        view.update(cx, |editor, cx| {
            editor.editor.filter = Filters::initial(&doc);
            editor.editor.camera = Camera::fit(&doc, 0.);
            let doc = Arc::new(doc);
            editor.editor.saved = Arc::downgrade(&doc);
            editor.editor.doc = Some(doc);
            editor.slides(cx);
            editor.editor.tool = Tool::Box;
            editor.pick(Some((0, [0, 0, 0])), false, cx);
            editor.pick(Some((0, [1, 0, 0])), false, cx);
        });
    });
    window.run_until_parked();
}

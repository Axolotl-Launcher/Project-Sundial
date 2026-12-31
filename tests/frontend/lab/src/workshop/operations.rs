// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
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
    let frame = editor.snapshot().unwrap().capture(doc).unwrap();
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
    let assets = Assets::get().unwrap();
    window.update(|_, cx| {
        view.update(cx, |editor, cx| {
            editor.assets = Some(assets);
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

pub(super) fn check_asset_lifetime(app: &TestAppContext, view: &Entity<Workshop>) {
    let (assets, doc) = app.read(|cx| {
        let editor = view.read(cx);
        (
            Arc::downgrade(editor.assets.as_ref().unwrap()),
            editor.editor.doc.clone().unwrap(),
        )
    });
    let idle = std::time::Duration::from_secs(31);
    app.update(|cx| view.update(cx, |editor, cx| editor.open(None, cx)));
    app.executor().advance_clock(idle);
    app.update(|cx| {
        view.update(cx, |editor, cx| {
            assert!(assets.ptr_eq(&Arc::downgrade(editor.assets.as_ref().unwrap())));
            editor.close(cx);
        })
    });
    app.executor().advance_clock(idle);
    app.run_until_parked();
    app.update(|cx| {
        view.update(cx, |editor, cx| {
            assert!(editor.assets.is_none());
            assert!(assets.upgrade().is_none());
            editor.open(None, cx);
        })
    });
    app.run_until_parked();
    app.read(|cx| {
        let editor = view.read(cx);
        assert!(editor.assets.is_some());
        assert!(Arc::ptr_eq(editor.editor.doc.as_ref().unwrap(), &doc));
        assert!(!editor.editor.redo.is_empty());
    });
}

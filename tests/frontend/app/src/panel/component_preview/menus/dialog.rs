// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn dialog_picker_handles_escape_and_clicks_over_the_dialog() -> gpui::Result<()> {
    use axlauncher_ui::{WindowExt, open_quiet_dialog};

    let app = TestAppContext::single();
    let picked = Rc::new(RefCell::new(Vec::new()));
    let (handle, _) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| gpui::Empty)
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.update(|w, cx| {
        let picker = cx.new(|_| InstancePickerFixture {
            picked: picked.clone(),
        });
        open_quiet_dialog(w, cx, move |dialog, _, _| {
            dialog
                .title("Download")
                .child(div().h(px(300.)).child(picker.clone()))
        });
    });
    click_id(&mut window, "picker-fixture-trigger");
    assert!(has_visible_role(&mut window, Role::Menu));
    press_key(&mut window, "escape");
    assert!(!has_visible_role(&mut window, Role::Menu));
    click_id(&mut window, "picker-fixture-trigger");
    click_id(&mut window, "picker-item-1");
    assert_eq!(picked.borrow().as_slice(), ["create"]);
    assert!(!has_visible_role(&mut window, Role::Menu));
    window.update(|w, cx| assert!(w.has_active_dialog(cx)));
    app.quit();
    Ok(())
}

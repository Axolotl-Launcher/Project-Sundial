use super::*;
use crate::motion::SWAP_DURATION;
use crate::{Bounds, Context, Hsla, Render, kit, point};

struct Marks;

impl Render for Marks {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        let mark = |name, color| card_info_item(div().size(META_ICON).bg(rgb(color)), name);
        h_flex().w(px(300.)).justify_end().child(
            card_info()
                .child(mark("CurseForge", 0xff0000))
                .child(card_info_separator())
                .child(mark("NeoForge", 0x0000ff)),
        )
    }
}

fn sample(window: &mut kit::VisualTestContext) -> [Bounds<Pixels>; 3] {
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let scale = window.scale_factor();
        let quads = window.painted_quads();
        let bounds = |color: Hsla| {
            quads
                .iter()
                .find(|quad| quad.background.as_solid() == Some(color))
                .expect("painted marker")
                .bounds
                .map(|value| px(value.as_f32() / scale))
        };
        let glass: Hsla = rgb(Palette::Dark.colors().project_cover).into();
        [
            bounds(glass.opacity(0.58)),
            bounds(rgb(0xff0000).into()),
            bounds(rgb(0x0000ff).into()),
        ]
    })
}

#[test]
fn only_the_hovered_mark_unfolds_left_and_eases_to_rest() {
    let mut app = kit::TestAppContext::single();
    app.update(|cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(false);
    });
    let clock = app.executor();
    let (_, window) = app.add_window_view(|_, _| Marks);
    let rest = sample(window);
    let hover = |window: &mut kit::VisualTestContext, position| {
        window.update(|window, cx| window.simulate_mouse_move(position, cx));
        sample(window);
    };
    hover(window, point(px(120.), px(12.)));
    clock.advance_clock(SWAP_DURATION);
    assert_eq!(sample(window), rest);
    hover(window, rest[1].center());
    clock.advance_clock(HOVER_DELAY / 2);
    hover(window, point(px(120.), px(12.)));
    clock.advance_clock(HOVER_DELAY + SWAP_DURATION);
    assert_eq!(sample(window), rest);
    let edge = rest[1].center() + point(px(10.), px(0.));
    hover(window, edge);
    clock.advance_clock(HOVER_DELAY);
    assert_eq!(sample(window), rest);
    clock.advance_clock(SWAP_DURATION / 2);
    let halfway = sample(window);
    clock.advance_clock(SWAP_DURATION / 2);
    let opened = sample(window);
    let travel = rest[0].left() - opened[0].left();
    assert!(travel > px(40.));
    assert!(halfway[0].left() < rest[0].left() - travel / 2.);
    assert!(halfway[0].left() > opened[0].left());
    assert_eq!(opened[0].right(), rest[0].right());
    assert_eq!(opened[1..], rest[1..]);
    hover(window, rest[2].center());
    clock.advance_clock(HOVER_DELAY);
    sample(window);
    clock.advance_clock(SWAP_DURATION);
    let switched = sample(window);
    assert_eq!(switched[2], rest[2]);
    assert_eq!(
        switched[1].left() - switched[0].left(),
        rest[1].left() - rest[0].left()
    );
    assert!(switched[1].left() < rest[1].left());
    hover(window, point(px(120.), px(12.)));
    clock.advance_clock(SWAP_DURATION);
    assert_eq!(sample(window), rest);
    app.quit();
}

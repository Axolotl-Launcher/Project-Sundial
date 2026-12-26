use std::rc::Rc;

use axlauncher_core::desktop::content_catalog::{ProjectKind, Provider, SearchScope};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, Button, ButtonVariants, Context, DesignIcon, Disableable,
    DismissEvent, Div, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, Render, Window,
    div, drawer_icon_button, h_flex, px, quiet_view_popover, title_popup,
};

use super::{CAPTION_TEXT, CONTROL_HEIGHT, CONTROL_TEXT, Discover, segment, tr};

struct MoreMenu {
    compact: bool,
    busy: bool,
    focus: FocusHandle,
    run: Rc<RunAction>,
}

type RunAction = dyn Fn(&MoreAction, &mut Window, &mut App);

enum MoreAction {
    Density(bool),
    Refresh,
    OpenBrowser,
}

impl Discover {
    pub(super) fn render_more(&self, cx: &Context<'_, Self>) -> AnyElement {
        let discover = cx.entity();
        let run: Rc<RunAction> = Rc::new(cx.listener(Self::more_action));
        quiet_view_popover(
            "discover-more",
            Anchor::TopLeft,
            |open, cx| {
                drawer_icon_button(
                    "catalog-more",
                    DesignIcon::Ellipsis,
                    tr(cx, "discover.more"),
                    cx,
                )
                .size(CONTROL_HEIGHT)
                .rounded_full()
                .toggled(open)
                .into_any_element()
            },
            move |_, cx| Self::open_more(&discover, run.clone(), cx),
        )
    }

    fn open_more(discover: &Entity<Self>, run: Rc<RunAction>, cx: &mut App) -> Entity<MoreMenu> {
        cx.new(|cx| {
            cx.observe(discover, Self::sync_more).detach();
            let view = discover.read(cx);
            MoreMenu {
                compact: view.presentation.compact(),
                busy: view.refresh_blocked(),
                focus: cx.focus_handle(),
                run,
            }
        })
    }

    fn sync_more(menu: &mut MoreMenu, discover: Entity<Self>, cx: &mut Context<'_, MoreMenu>) {
        let view = discover.read(cx);
        menu.busy = view.refresh_blocked();
        menu.compact = view.presentation.compact();
        cx.notify();
    }

    fn refresh_blocked(&self) -> bool {
        self.request.is_some() || (self.instance_search().is_some() && self.target().is_none())
    }

    fn more_action(
        &mut self,
        action: &MoreAction,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match action {
            MoreAction::Density(compact) if self.presentation.compact() != *compact => {
                self.presentation.toggle_density();
                cx.notify();
            }
            MoreAction::Density(_) => {}
            MoreAction::Refresh => self.submit(window, cx),
            MoreAction::OpenBrowser => {
                let url = catalog_url(self.scope, self.toolbar_kind(cx), self.result_term());
                cx.open_url(&url);
            }
        }
    }
}

impl Focusable for MoreMenu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl EventEmitter<DismissEvent> for MoreMenu {}

impl MoreMenu {
    fn density(&self, cx: &Context<'_, Self>) -> Div {
        let options = [
            (false, "discover.density.comfortable"),
            (true, "discover.density.compact"),
        ];
        h_flex()
            .h(CONTROL_HEIGHT)
            .p(px(3.))
            .rounded_full()
            .bg(axlauncher_ui::DiscoverColors::current(cx).track)
            .children(options.map(|(dense, key)| self.density_button(dense, key, cx)))
    }

    fn density_button(&self, dense: bool, key: &'static str, cx: &Context<'_, Self>) -> Button {
        segment(key, dense == self.compact, cx)
            .flex_1()
            .label(tr(cx, key))
            .on_click(cx.listener(move |menu, _, window, cx| {
                (menu.run)(&MoreAction::Density(dense), window, cx);
            }))
    }

    fn action(key: &'static str, cx: &App) -> Button {
        let label = tr(cx, key);
        Button::new(key)
            .ghost()
            .h(CONTROL_HEIGHT)
            .w_full()
            .px_2()
            .rounded(px(8.))
            .accessibility_label(label)
            .child(div().w_full().text_size(CONTROL_TEXT).child(label))
    }
}

impl Render for MoreMenu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let refresh = Self::action("discover.refresh", cx)
            .disabled(self.busy)
            .on_click(cx.listener(|menu, _, window, cx| {
                (menu.run)(&MoreAction::Refresh, window, cx);
                cx.emit(DismissEvent);
            }));
        let browser = Self::action("discover.open-browser", cx).on_click(cx.listener(
            |menu, _, window, cx| {
                (menu.run)(&MoreAction::OpenBrowser, window, cx);
                cx.emit(DismissEvent);
            },
        ));
        title_popup(px(224.), cx)
            .track_focus(&self.focus)
            .p(px(6.))
            .rounded(px(14.))
            .gap_0()
            .child(
                div()
                    .px_2()
                    .py_1()
                    .text_size(CAPTION_TEXT)
                    .text_color(cx.theme().muted_foreground)
                    .child(tr(cx, "discover.density")),
            )
            .child(self.density(cx))
            .child(div().h_px().my_1().bg(cx.theme().border))
            .child(refresh)
            .child(browser)
    }
}

pub(super) fn catalog_url(scope: SearchScope, kind: ProjectKind, term: &str) -> String {
    let provider = match scope {
        SearchScope::Only(provider) => provider,
        SearchScope::Primary | SearchScope::All => kind.providers()[0],
    };
    let mut params = url::form_urlencoded::Serializer::new(String::new());
    let (base, key) = match provider {
        Provider::CurseForge => {
            params.append_pair("class", curseforge_class(kind));
            ("https://www.curseforge.com/minecraft/search", "search")
        }
        Provider::BbsMc => ("https://bbsmc.net/modpacks", "q"),
        Provider::Modrinth => (modrinth_catalog(kind), "q"),
    };
    if !term.is_empty() {
        params.append_pair(key, term);
    }
    let query = params.finish();
    if query.is_empty() {
        base.to_owned()
    } else {
        format!("{base}?{query}")
    }
}

fn modrinth_catalog(kind: ProjectKind) -> &'static str {
    match kind {
        ProjectKind::Modpack => "https://modrinth.com/modpacks",
        ProjectKind::ResourcePack => "https://modrinth.com/resourcepacks",
        ProjectKind::Shader => "https://modrinth.com/shaders",
        ProjectKind::DataPack => "https://modrinth.com/datapacks",
        ProjectKind::Plugin => "https://modrinth.com/plugins",
        ProjectKind::Mod | ProjectKind::World | ProjectKind::Customization | ProjectKind::AddOn => {
            "https://modrinth.com/mods"
        }
    }
}

fn curseforge_class(kind: ProjectKind) -> &'static str {
    match kind {
        ProjectKind::Mod => "mc-mods",
        ProjectKind::Modpack => "modpacks",
        ProjectKind::ResourcePack => "texture-packs",
        ProjectKind::Shader => "shaders",
        ProjectKind::DataPack => "data-packs",
        ProjectKind::Plugin => "bukkit-plugins",
        ProjectKind::World => "worlds",
        ProjectKind::Customization => "customization",
        ProjectKind::AddOn => "mc-addons",
    }
}

use crate::discover::provider_label;
use crate::i18n::{interpolate, tr};
use axlauncher_core::desktop::content_catalog::{ProjectKind, ProjectSummary, Provider};
use axlauncher_ui::kit::component::menu::{PopupMenu, PopupMenuItem};
use axlauncher_ui::{App, ClipboardItem, IconName};
use url::Url;

pub(super) fn link_items(menu: PopupMenu, project: &ProjectSummary, cx: &App) -> PopupMenu {
    let source = project.source;
    let slug = project.slug.as_deref();
    let Some(link) = project_url(source, &project.kinds, slug, &project.id) else {
        return menu;
    };
    let source = provider_label(source);
    let label = interpolate(tr(cx, "discover.open-on"), &[("source", source)]);
    let url = link.clone();
    let open = PopupMenuItem::new(label)
        .icon(IconName::ExternalLink)
        .on_click(move |_, _, cx| cx.open_url(url.as_str()));
    let copy = PopupMenuItem::new(tr(cx, "discover.copy-link"))
        .icon(IconName::Copy)
        .on_click(move |_, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(link.to_string()))
        });
    menu.separator().item(open).item(copy)
}

pub(super) fn project_url(
    provider: Provider,
    kinds: &[ProjectKind],
    slug: Option<&str>,
    id: &str,
) -> Option<Url> {
    let slug = slug.filter(|slug| !slug.is_empty()).unwrap_or(id);
    if matches!(slug, "" | "." | "..") {
        return None;
    }
    let (base, section) = match provider {
        Provider::BbsMc => ("https://bbsmc.net/", "modpack"),
        Provider::Modrinth => (
            "https://modrinth.com/",
            match kinds.first()? {
                ProjectKind::Mod => "mod",
                ProjectKind::Modpack => "modpack",
                ProjectKind::ResourcePack => "resourcepack",
                ProjectKind::Shader => "shader",
                ProjectKind::DataPack => "datapack",
                ProjectKind::Plugin => "plugin",
                _ => return None,
            },
        ),
        Provider::CurseForge => (
            "https://www.curseforge.com/minecraft/",
            match kinds.first()? {
                ProjectKind::Mod => "mc-mods",
                ProjectKind::Modpack => "modpacks",
                ProjectKind::ResourcePack => "texture-packs",
                ProjectKind::Shader => "shaders",
                ProjectKind::DataPack => "data-packs",
                ProjectKind::Plugin => "bukkit-plugins",
                ProjectKind::World => "worlds",
                ProjectKind::Customization => "customization",
                ProjectKind::AddOn => "mc-addons",
            },
        ),
    };
    let mut url = Url::parse(base).ok()?;
    url.path_segments_mut()
        .ok()?
        .pop_if_empty()
        .extend([section, slug]);
    Some(url)
}

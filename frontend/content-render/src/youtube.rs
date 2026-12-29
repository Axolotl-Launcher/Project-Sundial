// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Convert embedded media to ordinary web links. Never forward player parameters.

use axlauncher_ui::kit::base::Link;
use axlauncher_ui::kit::component::text::{MarkdownParseContext, MarkdownPlugin};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{ActiveTheme, App, IntoElement, MarkdownNode, SharedString, Window};
use markdown::mdast::Node;
use url::Url;

/// Base URL of a YouTube watch link.
const WATCH_URL: &str = "https://www.youtube.com/watch?v=";

const INLINE_VIDEO: &str = "youtube-thumbnail";

pub(super) struct InlineVideo {
    pub label: &'static str,
}

impl MarkdownPlugin for InlineVideo {
    fn name(&self) -> &str {
        INLINE_VIDEO
    }

    fn parse(&self, node: &Node, _: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let Node::Link(link) = node else {
            return None;
        };
        if !matches!(link.children.as_slice(), [Node::Image(_)]) {
            return None;
        }
        let url = SharedString::from(watch_url(&link.url)?);
        Some(MarkdownNode::new(self.name(), url).text(self.label))
    }

    fn render(&self, node: &MarkdownNode, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let start = node.source_range().map_or(0, |range| range.start);
        let ring = cx.theme().ring;
        Link::new((INLINE_VIDEO, start))
            .debug_selector(|| INLINE_VIDEO.into())
            .when_some(node.data::<SharedString>(), |link, url| {
                link.href(url.clone())
            })
            .accessibility_label(self.label)
            .open_with(|url, _, _, cx| cx.open_url(url))
            .text_color(cx.theme().link)
            .cursor_pointer()
            .hover(|style| style.underline())
            .focus_visible(move |style| style.border_1().border_color(ring))
            .child(format!("▶ {} ↗", self.label))
    }
}

pub(super) fn watch_url(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let url = if raw.starts_with("//") {
        Url::parse(&format!("https:{raw}")).ok()?
    } else {
        Url::parse(raw).ok()?
    };
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return None;
    }
    let path = url.path().trim_end_matches('/');
    let id = match url.host_str()? {
        "youtu.be" => path.strip_prefix('/')?.to_owned(),
        "youtube-nocookie.com" | "www.youtube-nocookie.com" => {
            path.strip_prefix("/embed/")?.to_owned()
        }
        "youtube.com" | "www.youtube.com" | "m.youtube.com" => video_id(&url, path)?,
        _ => return None,
    };
    (id.len() == 11
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')))
    .then(|| format!("{WATCH_URL}{id}"))
}

fn video_id(url: &Url, path: &str) -> Option<String> {
    if path == "/watch" {
        return url
            .query_pairs()
            .find(|(key, _)| key == "v")
            .map(|(_, value)| value.into_owned());
    }
    ["/embed/", "/live/", "/shorts/"]
        .iter()
        .find_map(|prefix| path.strip_prefix(prefix).map(str::to_owned))
}

#[cfg(test)]
#[path = "../../../tests/frontend/content-render/src/youtube.rs"]
mod tests;

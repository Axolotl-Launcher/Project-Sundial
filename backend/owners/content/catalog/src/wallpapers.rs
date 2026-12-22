// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Minecraft's Game Collection carousel on the public collectibles page.

use std::collections::HashSet;

use axlauncher_network::metadata::{MetadataError, MetadataHttp, MetadataMethod, MetadataResponse};
use html5ever::{ParseOpts, parse_document, tendril::TendrilSink};
use markup5ever_rcdom::{Handle, NodeData, RcDom};
use url::Url;

pub const COLLECTION: &str = "https://www.minecraft.net/en-us/collectibles";
const ASSETS: &str = "/content/dam/minecraftnet/games/minecraft/";
const USER_AGENT: &str = "AxolotlLauncher/1.0 DesktopWallpapers/1.0";

#[derive(Clone, Debug)]
pub struct Wallpaper {
    title: String,
    preview: Url,
    archive: Url,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Unavailable,
    InvalidResponse,
}

pub async fn list() -> Result<Vec<Wallpaper>, Error> {
    let url = Url::parse(COLLECTION).map_err(|_| Error::Unavailable)?;
    let html = fetch(url, MetadataMethod::Get, "text/html").await?;
    parse(str::from_utf8(&html).map_err(|_| Error::InvalidResponse)?)
}

impl Wallpaper {
    /// Both assets must belong to Minecraft's own collection.
    pub fn from_slide(title: String, preview: &str, archive: &str) -> Option<Self> {
        let base = Url::parse(COLLECTION).ok()?;
        let archive = asset(&base, archive)?;
        if !archive.path().to_ascii_lowercase().ends_with(".zip")
            || title.trim().is_empty()
            || title.len() > 256
        {
            return None;
        }
        let preview = asset(&base, preview)?;
        Some(Self {
            title,
            preview,
            archive,
        })
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn preview(&self) -> &str {
        self.preview.as_str()
    }

    pub async fn download(&self) -> Result<Vec<u8>, Error> {
        fetch(
            self.archive.clone(),
            MetadataMethod::GetArchive,
            "application/zip",
        )
        .await
    }

    pub fn archive_name(&self) -> &str {
        self.archive.path().rsplit('/').next().unwrap_or_default()
    }
}

async fn fetch(url: Url, method: MetadataMethod, accept: &'static str) -> Result<Vec<u8>, Error> {
    let unavailable = |error: MetadataError| {
        tracing::warn!(?error, accept, "Minecraft wallpaper request failed");
        Error::Unavailable
    };
    let http = MetadataHttp::desktop(USER_AGENT).map_err(unavailable)?;
    let (_, response) = http.send(method, url, accept).await.map_err(unavailable)?;
    match response.map_err(unavailable)? {
        MetadataResponse::Body(bytes) => Ok(bytes),
        MetadataResponse::Redirect { status, .. } => {
            tracing::warn!(status, accept, "Unexpected Minecraft wallpaper redirect");
            Err(Error::Unavailable)
        }
    }
}

fn parse(html: &str) -> Result<Vec<Wallpaper>, Error> {
    let dom = parse_document(RcDom::default(), ParseOpts::default()).one(html);
    let main = descendants(&dom.document, false)
        .find(|node| attribute(node, "id").as_deref() == Some("main-content"))
        .ok_or(Error::InvalidResponse)?;
    let collection = descendants(&main, false)
        .filter(|node| tag(node, "section"))
        .find(|section| {
            descendants(section, true)
                .any(|node| tag(&node, "h2") && text(&node) == "Game Collection")
        })
        .ok_or(Error::InvalidResponse)?;
    let mut seen = HashSet::new();
    let items: Vec<_> = descendants(&collection, true)
        .filter(|node| tag(node, "a"))
        .filter_map(|link| wallpaper(&link))
        .filter(|item| seen.insert(item.archive.clone()))
        .take(128)
        .collect();
    if items.is_empty() {
        return Err(Error::InvalidResponse);
    }
    Ok(items)
}

fn wallpaper(link: &Handle) -> Option<Wallpaper> {
    let title = text(&descendants(link, true).find(|node| tag(node, "h4"))?);
    let image = descendants(link, true).find(|node| tag(node, "img"))?;
    Wallpaper::from_slide(title, &attribute(&image, "src")?, &attribute(link, "href")?)
}

fn asset(base: &Url, path: &str) -> Option<Url> {
    let mut url = base.join(path).ok()?;
    url.set_fragment(None);
    (super::minecraft_site(&url) && url.path().starts_with(ASSETS)).then_some(url)
}

// The tab container is itself a section enclosing multiple independent collections.
fn descendants(root: &Handle, within_section: bool) -> impl Iterator<Item = Handle> {
    let mut stack: Vec<_> = root.children.borrow().iter().rev().cloned().collect();
    std::iter::from_fn(move || {
        let node = stack.pop()?;
        if !within_section || !tag(&node, "section") {
            stack.extend(node.children.borrow().iter().rev().cloned());
        }
        Some(node)
    })
}

fn tag(node: &Handle, tag: &str) -> bool {
    matches!(&node.data, NodeData::Element { name, .. } if *name.local == *tag)
}

fn attribute(node: &Handle, key: &str) -> Option<String> {
    let NodeData::Element { attrs, .. } = &node.data else {
        return None;
    };
    attrs
        .borrow()
        .iter()
        .find(|a| *a.name.local == *key)
        .map(|a| a.value.to_string())
}

fn text(node: &Handle) -> String {
    let mut value = String::new();
    for child in descendants(node, true) {
        if let NodeData::Text { contents } = &child.data {
            value.push_str(&contents.borrow());
        }
    }
    let mut normalized = String::new();
    for word in value.split_whitespace() {
        if !normalized.is_empty() {
            normalized.push(' ');
        }
        normalized.push_str(word);
    }
    normalized
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/content/catalog/src/wallpapers.rs"]
mod tests;

// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The public English Minecraft news search, with one-based pagination.
use axlauncher_network::metadata::{MetadataError, MetadataHttp, MetadataMethod, MetadataResponse};
use serde::Deserialize;
use url::Url;

mod body;

const ENDPOINT: &str = "https://net-secondary.web.minecraft-services.net/api/v1.0/en-us/search?pageSize=24&sortType=Recent&category=News&newsOnly=true&geography=USA";

#[derive(Debug)]
pub struct Page {
    pub articles: Vec<Article>,
    pub more: bool,
}

#[derive(Debug)]
pub struct Body {
    pub html: String,
    pub base_url: Url,
}

#[derive(Clone, Debug)]
pub struct Article {
    pub title: String,
    pub description: String,
    pub author: String,
    pub url: String,
    pub image: Option<String>,
    pub time: Option<u64>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Offline,
    InvalidResponse,
    Unavailable,
}

impl From<MetadataError> for Error {
    fn from(value: MetadataError) -> Self {
        match value {
            MetadataError::Transport => Self::Offline,
            _ => Self::Unavailable,
        }
    }
}

#[derive(Deserialize)]
struct Response {
    result: Search,
}
#[derive(Deserialize)]
struct Search {
    results: Vec<Entry>,
    page: u32,
    #[serde(rename = "numFound")]
    total: u64,
}
#[derive(Deserialize)]
struct Entry {
    title: Option<String>,
    description: Option<String>,
    author: Option<String>,
    url: Option<String>,
    image: Option<String>,
    time: Option<u64>,
}

pub async fn page(number: u32) -> Result<Page, Error> {
    let mut url = Url::parse(ENDPOINT).map_err(|_| Error::Unavailable)?;
    url.query_pairs_mut()
        .append_pair("page", &number.to_string());
    parse(&fetch(url, "application/json").await?, number)
}

pub async fn read(raw: &str) -> Result<Body, Error> {
    let base_url = article_url(raw).ok_or(Error::InvalidResponse)?;
    let bytes = fetch(base_url.clone(), "text/html").await?;
    let source = str::from_utf8(&bytes).map_err(|_| Error::InvalidResponse)?;
    let html = body::extract(source, &base_url)?;
    Ok(Body { html, base_url })
}

async fn fetch(url: Url, accept: &'static str) -> Result<Vec<u8>, Error> {
    let http = MetadataHttp::desktop("DesktopNews/1.0")?;
    let (_, response) = http.send(MetadataMethod::Get, url, accept).await?;
    let MetadataResponse::Body(bytes) = response? else {
        return Err(Error::Unavailable);
    };
    Ok(bytes)
}

fn parse(bytes: &[u8], number: u32) -> Result<Page, Error> {
    let search = serde_json::from_slice::<Response>(bytes)
        .map_err(|_| Error::InvalidResponse)?
        .result;
    if search.page != number || number == 0 || search.results.len() > 24 {
        return Err(Error::InvalidResponse);
    }
    let more = u64::from(number) * 24 < search.total && !search.results.is_empty();
    let mut articles: Vec<_> = search.results.into_iter().filter_map(article).collect();
    articles.sort_by_key(|item| std::cmp::Reverse(item.time));
    Ok(Page { articles, more })
}

fn official(raw: &str) -> Option<Url> {
    let url = Url::parse(raw.trim()).ok()?;
    super::minecraft_site(&url).then_some(url)
}

fn article_url(raw: &str) -> Option<Url> {
    let mut url = official(raw)?;
    if !url.path().starts_with("/en-us/article/")
        || url.path().trim_end_matches('/').ends_with("/article")
    {
        return None;
    }
    url.set_fragment(None);
    url.set_query(None);
    Some(url)
}

fn article(entry: Entry) -> Option<Article> {
    let url = article_url(entry.url.as_deref()?)?;
    let title = entry.title?;
    if title.trim().is_empty() {
        return None;
    }
    Some(Article {
        title: decode(&title),
        description: decode(entry.description.as_deref().unwrap_or_default()),
        author: decode(entry.author.as_deref().unwrap_or_default()),
        url: url.into(),
        image: entry.image.as_deref().and_then(official).map(String::from),
        time: entry.time,
    })
}

fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((plain, tail)) = rest.split_once('&') {
        out.push_str(plain);
        let entity = tail
            .get(..tail.len().min(14))
            .unwrap_or(tail)
            .split_once(';')
            .and_then(|(code, _)| symbol(code).map(|ch| (code.len() + 1, ch)));
        if let Some((skip, ch)) = entity {
            out.push(ch);
            rest = &tail[skip..];
        } else {
            out.push('&');
            rest = tail;
        }
    }
    out.push_str(rest);
    out
}

fn symbol(code: &str) -> Option<char> {
    match code {
        "amp" => Some('&'),
        "apos" => Some('\''),
        "quot" => Some('"'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "nbsp" => Some(' '),
        "rsquo" => Some('’'),
        "lsquo" => Some('‘'),
        "mdash" => Some('—'),
        "ndash" => Some('–'),
        "hellip" => Some('…'),
        _ => {
            let number = code.strip_prefix('#')?;
            let value = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(value).filter(|ch| !ch.is_control())
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/content/catalog/src/news.rs"]
mod tests;

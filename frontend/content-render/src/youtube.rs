// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Convert embedded media to ordinary web links. Never forward player parameters.

use url::Url;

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
    .then(|| format!("https://www.youtube.com/watch?v={id}"))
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

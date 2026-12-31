// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn news_preserves_metadata_and_rejects_untrusted_links() {
    let json=br#"{"result":{"page":1,"numFound":31,"results":[{"title":"One","url":"https://www.minecraft.net/en-us/article/one","author":"Java Team","description":"It&#39;s A &amp; B &#x21;","time":5},{"title":"Two","url":"https://www.minecraft.net/en-us/article/two","time":10},{"title":"Other","url":"https://unrelated.invalid/en-us/article/three"}]}}"#;
    let page = parse(json, 1).unwrap();
    assert!(page.more);
    assert_eq!(page.articles.len(), 2);
    assert_eq!(page.articles[0].title, "Two");
    assert_eq!(page.articles[0].description, "");
    assert_eq!(page.articles[1].description, "It's A & B !");
    assert_eq!(page.articles[1].author, "Java Team");
    assert_eq!(parse(json, 2).unwrap_err(), Error::InvalidResponse);
}

#[test]
fn only_official_article_pages_can_be_fetched() {
    for url in [
        "http://www.minecraft.net/en-us/article/test",
        "https://www.minecraft.net.example.org/en-us/article/test",
        "https://www.minecraft.net/en-us/article/",
        "https://www.minecraft.net/en-us/article/../store",
        "https://guest@www.minecraft.net/en-us/article/test",
    ] {
        assert!(article_url(url).is_none(), "{url}");
    }
    let clean =
        article_url("https://www.minecraft.net/en-us/article/story?ref=feed#chapter").unwrap();
    assert_eq!(
        clean.as_str(),
        "https://www.minecraft.net/en-us/article/story"
    );
}

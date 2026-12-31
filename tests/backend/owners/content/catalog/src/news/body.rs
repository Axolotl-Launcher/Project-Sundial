// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[path = "../../../../../../support/news.rs"]
mod news;

fn base() -> Url {
    Url::parse("https://www.minecraft.net/en-us/article/patch").unwrap()
}

#[test]
fn reads_text_media_captions_and_lists_in_source_order() {
    let document = r#"<header class="article-text">Banner</header>
        <div class="article-section layout">
          <div class="article-text"><div class="MC_Link_Style_RichText">
            <h2>Features &amp; fixes</h2><p><a href="related">See also</a></p></div></div>
          <div class="article-media"><figure><picture>
            <img src="/content/dam/example.jpg" alt="Landscape">
          </picture><figcaption>Caption</figcaption></figure></div>
          <div class="article-text"><ul><li>Update</li></ul></div>
        </div><footer>Site links</footer>"#;
    let html = extract(document, &base()).unwrap();
    assert!(html.contains("<h2>Features &amp; fixes</h2>"));
    assert!(html.contains(r#"href="https://www.minecraft.net/en-us/article/related""#));
    assert!(html.contains(r#"src="https://www.minecraft.net/content/dam/example.jpg""#));
    assert!(html.contains("<figcaption>Caption</figcaption>"));
    assert!(html.find("Features").unwrap() < html.find("Caption").unwrap());
    assert!(html.find("Caption").unwrap() < html.find("<li>Update</li>").unwrap());
    assert!(!html.contains("Banner") && !html.contains("Site links"));
}

#[test]
fn removes_active_content_and_untrusted_images_but_keeps_video_sources_for_the_renderer() {
    let source = r#"<div class="article-section"><div class="article-media">
        <script>alert(1)</script><style>body {}</style><button>Download</button>
        <a onclick="bad" href="javascript:bad">Label</a>
        <img src="//other.invalid/image.png"><img src="data:image/png;base64,AAAA">
        <iframe src="https://www.youtube.com/embed/Xy_09-abcDE" onload="bad"></iframe>
        </div></div>"#;
    let html = extract(source, &base()).unwrap();
    assert!(html.contains("Label") && html.contains("youtube.com/embed/Xy_09-abcDE"));
    for reject in ["script", "style", "Download", "bad", "<img", "onload"] {
        assert!(!html.contains(reject), "{reject}");
    }
}

#[test]
fn keeps_the_video_destination_without_the_external_thumbnail() {
    let poster = r#"<img src="https://i.ytimg.com/vi/Xy_09-abcDE/hqdefault.jpg" onerror="bad">"#;
    for media in [poster.to_owned(), format!("<picture>{poster}</picture>")] {
        let source = format!(
            r#"<div class="article-section"><div class="article-media">
            <a href="https://youtu.be/Xy_09-abcDE?t=42"> {media} </a>
        </div></div>"#
        );
        assert_eq!(
            extract(&source, &base()).unwrap().trim(),
            news::FILTERED_VIDEO
        );
    }
}

#[test]
fn only_restores_links_that_lost_their_entire_label() {
    let source = r#"<div class="article-section"><div class="article-media">
        <a href="/help"><img src="//other.invalid/badge.png"></a>
        <a href="https://youtu.be/Xy_09-abcDE?t=42"><img src="//other.invalid/poster.jpg">Watch later</a>
        <a href="/gallery"><img src="/landscape.png"></a>
    </div></div>"#;
    let html = extract(source, &base()).unwrap();
    assert_eq!(html.matches("data-axolotl-thumbnail").count(), 1);
    assert!(html.contains(">https://www.minecraft.net/help</a>"));
    assert!(html.contains(r#"href="https://youtu.be/Xy_09-abcDE?t=42">Watch later</a>"#));
    assert!(html.contains(r#"<img src="https://www.minecraft.net/landscape.png">"#));
    assert!(!html.contains("other.invalid"));
}

#[test]
fn missing_or_empty_sections_are_not_successful_reads() {
    for html in [
        "<main>Navigation only</main>",
        r#"<div class="article-text">Outside section</div>"#,
        r#"<div class="article-section"><div class="article-text"> <script>bad</script></div></div>"#,
        r#"<div class="article-section"><div class="article-media"><a href="javascript:bad"><img src="//other.invalid/poster.jpg"></a></div></div>"#,
    ] {
        assert_eq!(extract(html, &base()), Err(Error::InvalidResponse));
    }
}

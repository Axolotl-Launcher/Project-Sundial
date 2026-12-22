// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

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
fn missing_or_empty_sections_are_not_successful_reads() {
    for html in [
        "<main>Navigation only</main>",
        r#"<div class="article-text">Outside section</div>"#,
        r#"<div class="article-section"><div class="article-text"> <script>bad</script></div></div>"#,
    ] {
        assert_eq!(extract(html, &base()), Err(Error::InvalidResponse));
    }
}

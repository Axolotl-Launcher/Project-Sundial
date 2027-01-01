// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::ImageLinks;

#[test]
fn makes_standalone_and_inline_html_images_previewable() {
    let source = r#"<p><img src="https://media.forgecdn.net/attachments/546/809/6.gif" width="420" alt="Jade &amp; HUD"></p>
<p>See <strong><img src="https://example.com/preview.png" title="Details"></strong> here.</p>"#;
    let (html, links) = ImageLinks::prepare(source, "YouTube video").expect("preview links");
    let (url, name) = links.image("axolotl-image-preview:0").expect("first image");
    assert_eq!(
        url.as_ref(),
        "https://media.forgecdn.net/attachments/546/809/6.gif"
    );
    assert_eq!(name.as_ref(), "Jade & HUD");
    let (_, name) = links
        .image("axolotl-image-preview:1")
        .expect("second image");
    assert_eq!(name.as_ref(), "Details");
    assert!(html.contains("<p><a href=\"axolotl-image-preview:0\"><img"));
    assert!(html.contains("width=\"420\""));
    assert!(html.contains("See <strong><a href=\"axolotl-image-preview:1\"><img"));
    assert!(html.contains("</a></strong> here."));
}

#[test]
fn preserves_image_links_and_ignores_author_supplied_preview_actions() {
    let source = r#"<a href="https://example.com/details"><img src="badge.png"></a>
<a href="axolotl-image-preview:&#48;">external text</a><img src="screenshot.png">
<img alt="no source"><img src=" ">"#;
    let (html, links) = ImageLinks::prepare(source, "YouTube video").expect("preview links");
    assert!(html.contains(r#"<a href="https://example.com/details"><img src="badge.png"></a>"#));
    assert!(html.contains("<a>external text</a>"));
    assert!(links.image("axolotl-image-preview:1").is_none());
    let (url, _) = links.image("axolotl-image-preview:0").expect("screenshot");
    assert_eq!(url.as_ref(), "screenshot.png");
}

#[test]
fn keeps_noscript_images_out_of_preview_actions() {
    let fallback = r#"<noscript><img src="fallback.png" alt="A &amp; B"></noscript>"#;
    assert!(ImageLinks::prepare(fallback, "YouTube video").is_none());

    let source = format!(r#"{fallback}<img src="screenshot.png">"#);
    let (html, links) = ImageLinks::prepare(&source, "YouTube video").expect("preview links");
    assert_eq!(
        html,
        format!(r#"{fallback}<a href="axolotl-image-preview:0"><img src="screenshot.png"></a>"#)
    );
    let (url, _) = links.image("axolotl-image-preview:0").expect("screenshot");
    assert_eq!(url.as_ref(), "screenshot.png");
    assert!(links.image("axolotl-image-preview:1").is_none());
}

#[test]
fn keeps_documents_without_preview_actions_on_the_native_html_path() {
    assert!(
        ImageLinks::prepare(r#"<p>&lt;img src="example.png"&gt;</p>"#, "YouTube video").is_none()
    );
    assert!(
        ImageLinks::prepare(
            r#"<a href="https://example.com"><img src="badge.png"></a>"#,
            "YouTube video"
        )
        .is_none()
    );
    for link in [
        r#"<a href="https://youtu.be/Xy_09-abcDE">https://youtu.be/Xy_09-abcDE</a>"#,
        r#"<a href="https://youtu.be/Xy_09-abcDE" data-axolotl-thumbnail>Watch later</a>"#,
        r#"<a href="https://example.org/help" data-axolotl-thumbnail>https://example.org/help</a>"#,
    ] {
        assert!(ImageLinks::prepare(link, "YouTube video").is_none());
    }
}

#[test]
fn converts_player_and_linked_picture_without_losing_neighbors() {
    let html = r#"<div>Before<iframe src="https://youtube.com/embed/Xy_09-abcDE"></iframe>
<a href="https://youtu.be/Xy_09-abcDE"><picture><img src="poster.png"></picture></a>
<iframe src="https://example.org/embed/Xy_09-abcDE">untrusted</iframe>
<a href="https://youtu.be/Xy_09-abcDE">Author link</a>After</div>"#;
    let (text, _) = ImageLinks::prepare(html, "YouTube 视频").unwrap();
    assert_eq!(text.matches("▶ YouTube 视频 ↗").count(), 2);
    assert_eq!(
        text.matches("https://www.youtube.com/watch?v=Xy_09-abcDE")
            .count(),
        2
    );
    assert!(text.contains("Before") && text.contains("After") && text.contains("Author link"));
    assert!(
        !text.contains("iframe") && !text.contains("untrusted") && !text.contains("poster.png")
    );
}

#[test]
fn prepares_all_sibling_article_sections_in_source_order() {
    let source = r#"<img src="lead.jpg"><p>First</p>
<iframe src="https://youtu.be/Xy_09-abcDE"></iframe>
<p>Last <img src="end.jpg"></p>"#;
    let (html, links) = ImageLinks::prepare(source, "YouTube video").unwrap();
    assert_eq!(
        html,
        r#"<a href="axolotl-image-preview:0"><img src="lead.jpg"></a><p>First</p>
<a href="https://www.youtube.com/watch?v=Xy_09-abcDE">▶ YouTube video ↗</a>
<p>Last <a href="axolotl-image-preview:1"><img src="end.jpg"></a></p>"#
    );
    assert_eq!(
        links.image("axolotl-image-preview:1").unwrap().0.as_ref(),
        "end.jpg"
    );
}

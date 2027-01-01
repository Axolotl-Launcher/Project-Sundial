// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const ROOT: &str = "/content/dam/minecraftnet/games/minecraft";

fn collection(links: &str) -> Result<Vec<Wallpaper>, Error> {
    let html = format!(
        r#"<main id="main-content"><section>
      <section><h2>Game&#8232;Collection</h2>{links}</section>
      <section><h2>Marketplace</h2>
        <a href="{ROOT}/software/shop.zip"><img src="{ROOT}/shop.jpg"><h4>Shop</h4></a>
      </section>
    </section></main>"#
    );
    parse(&html)
}

#[test]
fn keeps_official_titles_in_carousel_order_and_resolves_preview_urls() {
    let a = format!(
        r#"<a href="{ROOT}/software/a.zip"><img src="{ROOT}/key-art/a.png?v=12">
        <p>Wallpaper</p><h4> Trails &amp; <span>Tales</span> </h4></a>"#
    );
    let b = format!(
        r#"<a href="https://www.minecraft.net{ROOT}/software/b.zip">
        <img src="{ROOT}/key-art/b.jpg"><h4>Boat Trip</h4></a>"#
    );
    let list = collection(&format!("{a}{b}{a}")).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].title(), "Trails & Tales");
    assert_eq!(
        list[0].preview(),
        format!("https://www.minecraft.net{ROOT}/key-art/a.png?v=12")
    );
    assert_eq!(list[1].title(), "Boat Trip");
    assert_eq!(list[1].archive_name(), "b.zip");
}

#[test]
fn rejects_foreign_assets_and_missing_collections() {
    for origin in [
        "//elsewhere.invalid",
        "http://www.minecraft.net",
        "https://www.minecraft.net:8080",
        "https://guest@www.minecraft.net",
        "/other",
    ] {
        let links = format!(
            r#"
            <a href="{origin}{ROOT}/bad.zip"><img src="{ROOT}/a.jpg"><h4>One</h4></a>
            <a href="{ROOT}/a.zip"><img src="{origin}{ROOT}/bad.jpg"><h4>Two</h4></a>"#
        );
        assert_eq!(collection(&links).unwrap_err(), Error::InvalidResponse);
    }
    assert_eq!(parse("<main/>").unwrap_err(), Error::InvalidResponse);
}

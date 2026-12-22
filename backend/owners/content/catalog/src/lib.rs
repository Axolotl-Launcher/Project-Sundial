//! Remote content catalog queries and provider-specific request handling.

#![forbid(unsafe_code)]

pub mod bbsmc;
pub mod curseforge;
pub mod modrinth;
pub mod news;
pub mod wallpapers;

fn minecraft_site(url: &url::Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some("www.minecraft.net")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
}

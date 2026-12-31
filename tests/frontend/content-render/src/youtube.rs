// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::watch_url;

#[test]
fn recognizes_video_ids_and_discards_player_arguments() {
    for url in [
        "//www.youtube-nocookie.com/embed/Xy_09-abcDE?autoplay=1",
        "https://youtu.be/Xy_09-abcDE?t=27",
        "https://m.youtube.com/watch?list=playlist&v=Xy_09-abcDE",
        "https://www.youtube.com/live/Xy_09-abcDE",
        "https://youtube.com/shorts/Xy_09-abcDE",
    ] {
        assert_eq!(
            watch_url(url).as_deref(),
            Some("https://www.youtube.com/watch?v=Xy_09-abcDE")
        );
    }
}

#[test]
fn rejects_lookalikes_credentials_and_malformed_ids() {
    for url in [
        "https://youtube.com.example.com/embed/Xy_09-abcDE",
        "https://example.com@youtube.com/embed/Xy_09-abcDE",
        "https://youtube.com:8080/embed/Xy_09-abcDE",
        "https://youtu.be/short",
        "https://youtube.com/embed/Xy_09-abcDE/extra",
        "https://youtube.com/watch?v=malformed%26x",
        "javascript:alert(1)",
    ] {
        assert!(watch_url(url).is_none(), "{url}");
    }
}

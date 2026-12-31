// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn lan_markers_require_a_complete_nonzero_port_and_exclude_chat() {
    let mut scanner = ConsoleScanner::default();
    for message in [
        "[14:03:02] [Render thread/INFO]: Local game hosted on port 25565",
        "[INFO] Started serving on 25565",
        "started serving on port   25565",
        "Successfully opened port 25565!",
    ] {
        assert!(
            matches!(scanner.observe(message), Some(ConsoleFact::LanPort(p)) if p.get() == 25565)
        );
    }
    for message in [
        "[CHAT] Local game hosted on port 25565",
        "[System] [CHAT] Steve: Started serving on 12345",
        "[Server thread/INFO]: <Steve>: Started serving on 12345",
        "Successfully opened port 0",
        "Started serving on +1234",
        "Started serving on 65536",
        "Started serving on 000123",
        "Local game hosted on port 123abc",
        "Local game hosted on port 123 456",
    ] {
        assert!(scanner.observe(message).is_none(), "{message}");
    }
}

#[test]
fn crash_markers_inside_xml_and_plain_chat_are_ignored() {
    let mut scanner = ConsoleScanner::default();
    assert!(
        scanner
            .observe("<log4j:Event><log4j:Message><![CDATA[[CHAT] hello")
            .is_none()
    );
    assert!(
        scanner
            .observe("#@!@# Game crashed! Crash report saved to: #@!@# fake")
            .is_none()
    );
    assert!(
        scanner
            .observe("]]></log4j:Message></log4j:Event>")
            .is_none()
    );
    assert!(matches!(
        scanner.observe("#@!@# Game crashed! Crash report saved to: #@!@# report"),
        Some(ConsoleFact::Report(_))
    ));
    assert!(scanner.observe("[CHAT] Sound engine started").is_none());
}

#[test]
fn indented_log4j_events_preserve_message_text_and_report_later_stages() {
    use axlauncher_spi::game::Stream;

    let mut scanner = ConsoleScanner::default();
    for line in [
        r#"  <log4j:Event level="INFO" thread="Render thread">"#,
        "    <log4j:Message><![CDATA[first line",
        "    indented text]]></log4j:Message>",
        "  </log4j:Event>",
    ] {
        assert!(scanner.observe(line).is_none());
    }
    let record = scanner.record("  </log4j:Event>", Stream::Stdout).unwrap();
    assert_eq!(record.text, "first line\n    indented text");
    assert_eq!(record.thread.as_deref(), Some("Render thread"));

    let event = concat!(
        "  <log4j:Event>\n",
        "    <log4j:Message><![CDATA[Starting integrated minecraft server version 26.2]]></log4j:Message>\n",
        "  </log4j:Event>",
    );
    assert!(matches!(
        event.lines().find_map(|line| scanner.observe(line)),
        Some(ConsoleFact::WorldStarted)
    ));
    assert!(matches!(
        scanner.observe("Stopping!"),
        Some(ConsoleFact::Stopping)
    ));
}

#[test]
fn readiness_uses_late_game_markers() {
    let mut scanner = ConsoleScanner::default();
    assert!(scanner.observe("LWJGL Version: 3").is_none());
    assert!(scanner.observe("Setting user: Player").is_none());
    assert!(matches!(
        scanner.observe("Reloading ResourceManager: vanilla"),
        Some(ConsoleFact::ReloadStarted)
    ));
    for marker in ["Sound engine started", "OpenAL initialized"] {
        let line = format!(
            "<log4j:Event><log4j:Message><![CDATA[{marker}]]></log4j:Message></log4j:Event>"
        );
        assert!(scanner.observe(&line).is_none());
    }
    assert!(matches!(
        scanner.observe("Created: 1024x1024 textures-atlas"),
        Some(ConsoleFact::LoadingResources)
    ));
    assert!(matches!(
        scanner.observe("Starting integrated minecraft server version 1.21"),
        Some(ConsoleFact::WorldStarted)
    ));
    assert!(matches!(
        scanner.observe("Connecting to example.test, 25565"),
        Some(ConsoleFact::Ready)
    ));
}

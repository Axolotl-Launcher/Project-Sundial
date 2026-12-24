// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn live_console_reports_new_lan_ports_after_the_game_is_ready() {
    use axlauncher_spi::game::{GameSignal, Stream};
    let (send, receive) = std::sync::mpsc::channel();
    let tee = Tee::new(
        Arc::new(Mutex::new(ExitFacts::default())),
        Arc::new(move |signal| send.send(signal).unwrap()),
        Stream::Stdout,
    );
    let input = concat!(
        "Starting integrated minecraft server version 1.21\n",
        "<log4j:Event>\n<log4j:Message><![CDATA[Started serving on 41023]]></log4j:Message>\n</log4j:Event>\n",
        "<log4j:Event><log4j:Message><![CDATA[[CHAT] Started serving on 127]]></log4j:Message></log4j:Event>\n",
        "[Server thread/INFO]: Successfully opened port 41024\r\n",
    );
    copy(input.as_bytes(), &Mutex::new(Vec::new()), None, Some(tee)).unwrap();
    assert_eq!(
        receive.into_iter().collect::<Vec<_>>(),
        [
            GameSignal::Ready,
            GameSignal::LanPort(41023.try_into().unwrap()),
            GameSignal::LanPort(41024.try_into().unwrap()),
        ]
    );
}

#[test]
fn redaction_covers_tokens_split_across_reads_and_non_utf8_output() {
    let token = "access-token";
    let prefix = CHUNK_SIZE - 9;
    let mut input = vec![0xff; prefix];
    input.extend_from_slice(b"token:access-token:uuid\naccess-token");
    let sink = Mutex::new(Vec::new());
    copy(input.as_slice(), &sink, Some(token), None).unwrap();
    let captured = sink.into_inner().unwrap();
    assert_eq!(&captured[..prefix], &input[..prefix]);
    assert_eq!(&captured[prefix..], b"token:[redacted]:uuid\n[redacted]");
}

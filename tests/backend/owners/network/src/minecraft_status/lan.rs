// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[test]
fn accepts_a_single_sanitized_announcement_only() {
    let a = parse(b"[MOTD]world\nname[/MOTD][AD]12345[/AD]").unwrap();
    assert_eq!(a.label, "worldname");
    for s in [
        "[MOTD]world[/MOTD][AD]0[/AD]",
        "[MOTD]world[/MOTD][AD]65536[/AD]",
        "[MOTD]world[/MOTD][AD]1[/AD][AD]2[/AD]",
        "[MOTD]陶瓦联机大厅[/MOTD][AD]1234[/AD]",
    ] {
        assert!(parse(s.as_bytes()).is_none())
    }
}
#[test]
fn duplicate_interfaces_and_remote_hints_do_not_add_worlds() {
    let mut scanner = Discovery {
        v4: None,
        v6: None,
        local: HashSet::from(["127.0.0.1".parse().unwrap()]),
        seen: BTreeMap::new(),
    };
    let bytes = b"[MOTD]test[/MOTD][AD]1234[/AD]";
    for ip in ["192.0.2.1:3000", "127.0.0.1:1111", "127.0.0.1:2222"] {
        scanner.record((bytes.len(), ip.parse().unwrap()), bytes);
        assert_eq!(scanner.seen.len(), usize::from(ip.starts_with("127")));
    }
}

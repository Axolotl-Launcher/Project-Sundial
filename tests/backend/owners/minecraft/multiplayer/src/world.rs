// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_storage::DataDir;
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::TcpListener,
    process::{Child, Command, Stdio},
};

const FIXTURE: &str = "AXLAUNCHER_LAN_GAME_FIXTURE";
const SCENARIO: &str = "world::tests::multiple_games_require_a_verified_manual_choice";

fn marker() -> GameMarker {
    let data = DataDir::isolated(std::env::temp_dir()).unwrap();
    GameMarker::new(&data, Uuid::new_v4())
}

#[tokio::test]
async fn without_a_verified_spawn_even_an_explicit_port_is_not_a_world() {
    let worlds = Worlds::default();
    let pending = worlds.track(marker());
    let port = NonZeroU16::new(25565).unwrap();
    pending.spawned(std::process::id());
    pending.reported(port);
    for hint in [None, Some(port)] {
        assert!(matches!(
            worlds.discover(hint, None).await,
            Err(Failure::NoWorld)
        ));
    }
}

struct Fixture {
    child: Child,
    port: NonZeroU16,
}

impl Fixture {
    fn start(worlds: &Worlds) -> (Self, Launch) {
        let identity = marker();
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", SCENARIO, "--nocapture", "--"])
            .arg(identity.jvm_argument())
            .env(FIXTURE, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let port = BufReader::new(child.stdout.as_mut().unwrap())
            .lines()
            .find_map(|line| line.unwrap().strip_prefix("PORT=")?.parse().ok())
            .unwrap();
        let launch = worlds.track(identity);
        launch.spawned(child.id());
        (Self { child, port }, launch)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        self.child.wait().unwrap();
    }
}

// Keep the listener in a separate marked process so the real OS ownership checks run.
fn serve() -> io::Result<()> {
    let server = TcpListener::bind("127.0.0.1:0")?;
    println!("\nPORT={}", server.local_addr()?.port());
    io::stdout().flush()?;
    std::thread::spawn(move || {
        for stream in server.incoming() {
            let mut socket = stream.unwrap();
            let mut length = [0];
            socket.read_exact(&mut length).unwrap();
            let mut packet = vec![0; usize::from(length[0]) + 2];
            socket.read_exact(&mut packet).unwrap();
            assert!(packet.ends_with(&[1, 1, 0]));
            let reply = br#"{"version":{"name":"Java","protocol":767},"description":"world"}"#;
            let mut wire = vec![reply.len() as u8 + 2, 0, reply.len() as u8];
            wire.extend(reply);
            socket.write_all(&wire).unwrap();
        }
    });
    io::stdin().read_to_end(&mut Vec::new())?;
    Ok(())
}

#[tokio::test]
async fn multiple_games_require_a_verified_manual_choice() {
    if std::env::var_os(FIXTURE).is_some() {
        serve().unwrap();
        return;
    }
    let worlds = Worlds::default();
    let (first, one) = Fixture::start(&worlds);
    let (second, two) = Fixture::start(&worlds);
    one.reported(first.port);
    two.reported(second.port);
    assert!(matches!(
        worlds.discover(None, None).await,
        Err(Failure::Conflict)
    ));
    let selected = worlds.discover(Some(first.port), None).await.unwrap();
    assert!(matches!(
        worlds.discover(None, Some(&selected)).await,
        Err(Failure::Conflict)
    ));
    assert_eq!(selected.status.protocol, 767);
    assert_eq!(selected.port(), first.port);
    assert!(worlds.target(&selected).await.is_ok());
    let mut stale = selected.clone();
    stale.status.protocol += 1;
    assert!(matches!(
        worlds.target(&stale).await,
        Err(Failure::Ownership)
    ));

    one.reported(first.port);
    worlds.verify(&selected).unwrap();
    one.reported(second.port);
    assert!(matches!(
        worlds.target(&selected).await,
        Err(Failure::Ownership)
    ));
    one.reported(first.port);
    assert!(worlds.verify(&selected).is_err());
    let previous = worlds.discover(Some(first.port), None).await.unwrap();
    one.world_started();
    assert!(worlds.verify(&previous).is_err());
    one.reported(first.port);
    assert!(worlds.target(&previous).await.is_err());
    let next = worlds.discover(Some(first.port), None).await.unwrap();
    drop(one);
    assert!(worlds.verify(&next).is_err());
    assert_eq!(
        worlds.discover(None, Some(&next)).await.unwrap().port(),
        second.port
    );
    assert!(matches!(
        worlds.discover(Some(first.port), None).await,
        Err(Failure::Ownership)
    ));
}

#[tokio::test]
async fn only_announcements_from_the_tracked_process_can_be_considered() {
    let worlds = Worlds::default();
    let (game, launch) = Fixture::start(&worlds);
    let other = TcpListener::bind("127.0.0.1:0").unwrap();
    let foreign = NonZeroU16::new(other.local_addr().unwrap().port()).unwrap();
    let hints = owned(&worlds.games().unwrap(), None, &[foreign, game.port]);
    assert_eq!(hints.len(), 1);
    assert_eq!(hints[0].port, game.port);
    launch.reported(foreign);
    assert!(owned(&worlds.games().unwrap(), None, &[]).is_empty());
    let selected = worlds.discover(Some(game.port), None).await.unwrap();
    assert!(matches!(
        worlds.discover(Some(foreign), Some(&selected)).await,
        Err(Failure::Ownership)
    ));
    launch.reported(game.port);
    worlds.verify(&selected).unwrap();
    drop(game);
    assert!(worlds.verify(&selected).is_err());
    assert!(matches!(
        check_worlds(&worlds, vec![], Some(&selected)).await,
        Err(Failure::Ownership)
    ));
}

#[tokio::test]
async fn missed_announcements_require_the_same_live_world_and_protocol() {
    let worlds = Worlds::default();
    let (game, launch) = Fixture::start(&worlds);
    let advertised = owned(&worlds.games().unwrap(), None, &[game.port]);
    let mut previous = check_worlds(&worlds, advertised, None).await.unwrap();
    previous.status.players = Some((3, 8));
    let refreshed = worlds.discover(None, Some(&previous)).await.unwrap();
    assert!(refreshed.candidate == previous.candidate);
    assert_eq!(refreshed.status.players, None);
    assert_eq!(refreshed.port(), game.port);

    previous.status.protocol += 1;
    assert!(matches!(
        check_worlds(&worlds, vec![], Some(&previous)).await,
        Err(Failure::Ownership)
    ));
    launch.world_started();
    assert!(matches!(
        check_worlds(&worlds, vec![], Some(&refreshed)).await,
        Err(Failure::Ownership)
    ));
    let replacement = worlds.track(launch.marker.clone());
    drop(launch);
    replacement.spawned(game.child.id());
    assert!(worlds.discover(Some(game.port), None).await.is_ok());
    assert!(matches!(
        check_worlds(&worlds, vec![], Some(&refreshed)).await,
        Err(Failure::NoWorld)
    ));
}

#[tokio::test]
async fn a_second_world_blocks_terracotta_before_during_and_at_the_end_of_scanning() {
    let worlds = Worlds::default();
    let (first, _one) = Fixture::start(&worlds);
    let (second, two) = Fixture::start(&worlds);
    let selected = worlds.discover(Some(first.port), None).await.unwrap();
    // Real broadcasts from a local Minecraft session would invalidate this timing test.
    let quiet = async |_| {
        tokio::task::yield_now().await;
        vec![]
    };
    let mut started = false;
    let opening = async {
        started = true;
        two.reported(second.port);
        tokio::time::sleep(Duration::from_secs(3)).await;
        Err::<(), _>(Failure::Timeout)
    };
    assert_eq!(
        worlds.guard_scans(&selected, opening, quiet).await,
        Err(Failure::Binding)
    );
    assert!(started);

    started = false;
    let opening = async {
        started = true;
        Ok(())
    };
    assert_eq!(
        worlds.guard_scans(&selected, opening, quiet).await,
        Err(Failure::Binding)
    );
    assert!(!started);

    two.world_started();
    let opening = async {
        started = true;
        two.reported(second.port);
        Ok(())
    };
    assert_eq!(
        worlds.guard_scans(&selected, opening, quiet).await,
        Err(Failure::Binding)
    );
    assert!(started);

    two.world_started();
    let conflict = async |_| {
        vec![Announcement {
            label: "other".into(),
            port: second.port,
        }]
    };
    assert_eq!(
        worlds
            .guard_scans(&selected, async { Ok(()) }, conflict)
            .await,
        Err(Failure::Binding)
    );
}

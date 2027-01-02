// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

struct Outage {
    attempts: Cell<usize>,
    recover_at: usize,
}

impl FileDownloader for Outage {
    async fn download(
        &self,
        job: DownloadJob<'_>,
        _: Option<ExtraDigest>,
    ) -> Result<(), DownloadFailure> {
        let attempt = self.attempts.get() + 1;
        self.attempts.set(attempt);
        if attempt == self.recover_at {
            fs::create_dir_all(job.destination.parent().unwrap()).unwrap();
            fs::write(job.destination, b"abc").unwrap();
            return Ok(());
        }
        Err(DownloadFailure::Unavailable(format!("timeout {attempt}")))
    }
}

fn restricted_pack(fixture: &Fixture) -> StagedPack {
    let owner = begin_task(&fixture.events.download_center(), "Fixture").unwrap();
    let plan = restricted_plan(fixture, true);
    assert!(plan.downloads()[0].manual_url().is_some());
    StagedPack::new(plan, &fixture.data, None, owner.stages()).unwrap()
}

async fn automatic_download(
    fixture: &Fixture,
    downloader: &impl FileDownloader,
) -> Result<(), String> {
    let mut pack = restricted_pack(fixture);
    let result = pack
        .download_remaining(downloader, 1, &Cancellation::default(), &|_| {})
        .await;
    assert!(pack.manual_files().is_empty());
    result?;
    let jar = pack.staging_directory().join("mods/example.jar");
    assert_eq!(fs::read(jar).unwrap(), b"abc");
    Ok(())
}

async fn curseforge_after_outage(recover_at: usize) -> std::time::Duration {
    let fixture = Fixture::new(game_ready);
    let server = Outage {
        attempts: Cell::new(0),
        recover_at,
    };
    let start = tokio::time::Instant::now();
    automatic_download(&fixture, &server).await.unwrap();
    assert_eq!(server.attempts.get(), recover_at);
    start.elapsed()
}

#[tokio::test(start_paused = true)]
async fn curseforge_recovery_needs_no_manual_file() {
    assert_eq!(curseforge_after_outage(2).await.as_secs(), 2);
}

#[tokio::test(start_paused = true)]
async fn curseforge_retries_automatically_through_an_extended_outage() {
    assert_eq!(
        curseforge_after_outage(8).await.as_secs(),
        2 + 4 + 8 + 16 + 32 + 60 + 60
    );
}

struct Missing;

impl Network for Missing {
    async fn fetch(&self, _: &str) -> Result<Vec<u8>, FetchError> {
        Err(FetchError::Rejected {
            status: 404,
            body: Vec::new(),
        })
    }
}

#[tokio::test]
async fn permanent_curseforge_failures_offer_the_manual_page() {
    let fixture = Fixture::new(game_ready);
    let mut pack = restricted_pack(&fixture);
    let error = pack
        .download_remaining(
            &axlauncher_download_engine::Direct(&Missing),
            1,
            &Cancellation::default(),
            &|_| {},
        )
        .await
        .unwrap_err();
    assert!(error.contains("example.jar") && error.contains("404"));
    let manual = pack.manual_files();
    assert_eq!(manual.len(), 1);
    assert_eq!(manual[0].path(), "mods/example.jar");
    assert!(manual[0].reason().unwrap().contains("404"));
}

#[tokio::test(start_paused = true)]
async fn exhausted_curseforge_retries_offer_the_manual_page() {
    let fixture = Fixture::new(game_ready);
    let mut pack = restricted_pack(&fixture);
    let server = Outage {
        attempts: Cell::new(0),
        recover_at: usize::MAX,
    };
    let error = pack
        .download_remaining(&server, 1, &Cancellation::default(), &|_| {})
        .await
        .unwrap_err();
    assert!(error.contains("example.jar"));
    assert_eq!(server.attempts.get(), 31);
    assert_eq!(pack.manual_files().len(), 1);
}

struct RateLimited(Cell<Option<tokio::time::Instant>>);

impl Network for RateLimited {
    fn download_candidates(&self, _: &[&str], _: bool, _: Option<u64>) -> Vec<DownloadCandidate> {
        vec![DownloadCandidate::from("https://throttled.invalid/file")]
    }

    async fn fetch(&self, _: &str) -> Result<Vec<u8>, FetchError> {
        let delay = std::time::Duration::from_secs(90);
        if let Some(start) = self.0.get() {
            assert!(start.elapsed() >= delay);
            return Ok(b"abc".to_vec());
        }
        self.0.set(Some(tokio::time::Instant::now()));
        Err(FetchError::HttpRetryable {
            status: 429,
            retry_after: Some(delay),
        })
    }
}

#[tokio::test(start_paused = true)]
async fn curseforge_waits_out_retry_after_across_engine_attempts() {
    let fixture = Fixture::new(game_ready);
    let server = RateLimited(Cell::new(None));
    automatic_download(&fixture, &axlauncher_download_engine::Direct(&server))
        .await
        .unwrap();
}

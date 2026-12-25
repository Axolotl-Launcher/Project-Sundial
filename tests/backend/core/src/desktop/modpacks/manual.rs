use std::cell::Cell;

use crate::desktop::modpacks::{ModpackResume, acquisition::StagedPack, install::begin_task};
use axlauncher_download_spi::{DownloadFailure, DownloadJob, ExtraDigest, FileDownloader};
use axlauncher_modpack::{InstallPlan, PlanOptions};
use axlauncher_network_spi::{DownloadCandidate, FetchError, Network};
use axlauncher_spi::curseforge::{CatalogError, File, FileHash, Links, Mod, ModpackCatalog};
use axlauncher_worker::Cancellation;

use super::{
    BTreeMap, BTreeSet, Fixture, ModpackRequest, ModpackTerminalOutcome, PendingInstall,
    ProfileFolderName, VERSION, block_on, discover, fs, game_ready, options, zip,
};

struct RestrictedFile;

impl ModpackCatalog for RestrictedFile {
    async fn get_files(&self, ids: &[u32]) -> Result<Vec<File>, CatalogError> {
        assert_eq!(ids, [1234005]);
        Ok(vec![File {
            id: 1234005,
            mod_id: 21,
            game_id: 432,
            file_name: "example.jar".into(),
            display_name: "Example".into(),
            file_length: 3,
            is_available: true,
            download_url: None,
            game_versions: vec![VERSION.into()],
            file_date: None,
            file_fingerprint: None,
            release_type: None,
            download_count: None,
            is_server_pack: None,
            server_pack_file_id: None,
            sortable_game_versions: Vec::new(),
            dependencies: Vec::new(),
            hashes: vec![FileHash {
                algo: FileHash::SHA1,
                value: "a9993e364706816aba3e25717850c26c9cd0d89d".into(),
            }],
        }])
    }

    async fn get_mods(&self, ids: &[u32]) -> Result<Vec<Mod>, CatalogError> {
        assert_eq!(ids, [21]);
        Ok(vec![Mod {
            id: 21,
            game_id: 432,
            class_id: Some(6),
            allow_mod_distribution: Some(false),
            name: "Example".into(),
            slug: "example".into(),
            summary: "Test fixture.".into(),
            links: Links {
                website_url: Some("https://www.curseforge.com/minecraft/mc-mods/example/".into()),
                wiki_url: None,
                issues_url: None,
                source_url: None,
            },
            authors: Vec::new(),
            logo: None,
            download_count: None,
            thumbs_up_count: None,
            is_featured: None,
            date_created: None,
            date_modified: None,
            date_released: None,
            primary_category_id: None,
            main_file_id: None,
            latest_files: Vec::new(),
            latest_files_indexes: Vec::new(),
            categories: Vec::new(),
            screenshots: Vec::new(),
        }])
    }
}

fn restricted_plan(fixture: &Fixture, automatic: bool) -> InstallPlan {
    let archive = fixture.root.path().join("manual.zip");
    zip(
        &archive,
        "manifest.json",
        r#"{
        "name": "Manual", "manifestType": "minecraftModpack", "manifestVersion": 1,
        "minecraft": {"version": "1.20.1", "modLoaders": []},
        "files": [{"projectID": 21, "fileID": 1234005, "required": true}]
    }"#,
    );
    let pack = block_on(fixture.client.inspect(archive))
        .unwrap()
        .shared_pack();
    let policy = PlanOptions::default().with_auto_download_restricted(automatic);
    block_on(pack.plan(&BTreeSet::new(), policy, &RestrictedFile)).unwrap()
}

async fn restricted_attempt(fixture: &Fixture) -> ModpackResume {
    let plan = restricted_plan(fixture, false);
    let pending = PendingInstall::new(
        fixture.data.clone(),
        ProfileFolderName::new("Manual").unwrap(),
        plan,
        None,
        (
            begin_task(&fixture.events.download_center(), "Fixture").unwrap(),
            None,
        ),
    )
    .await
    .unwrap();
    fixture.suspended.keep(pending, &fixture.events)
}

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

async fn automatic_download(
    fixture: &Fixture,
    downloader: &impl FileDownloader,
) -> Result<(), String> {
    let owner = begin_task(&fixture.events.download_center(), "Fixture").unwrap();
    let plan = restricted_plan(fixture, true);
    assert!(plan.downloads()[0].manual_url().is_some());
    let mut pack = StagedPack::new(plan, &fixture.data, None, owner.stages()).unwrap();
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
async fn permanent_curseforge_failures_keep_the_file_out_of_the_manual_queue() {
    let fixture = Fixture::new(game_ready);
    let error = automatic_download(&fixture, &axlauncher_download_engine::Direct(&Missing))
        .await
        .unwrap_err();
    assert!(error.contains("example.jar") && error.contains("404"));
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

#[tokio::test]
async fn scheduler_suspends_for_manual_files_until_the_pinned_digest_matches() {
    let fixture = Fixture::new(game_ready);
    let resolved = restricted_attempt(&fixture).await;
    let result = fixture.attempt(ModpackRequest::resume(
        resolved,
        "Manual".into(),
        options(),
        BTreeMap::new(),
    ));
    assert!(matches!(
        result.outcome(),
        ModpackTerminalOutcome::NeedsFiles {
            manual_files: 1,
            error: None
        }
    ));
    let (resume, files) = result.into_resume();
    assert_eq!(files[0].path(), "mods/example.jar");
    assert!(discover(fixture.profiles()).instances.is_empty());

    let local = fixture.root.path().join("supplied.jar");
    let files = BTreeMap::from([("mods/example.jar".into(), local.clone())]);
    fs::write(&local, b"bad").unwrap();
    let result = fixture.attempt(ModpackRequest::resume(
        resume.unwrap(),
        "Manual".into(),
        options(),
        files.clone(),
    ));
    let (resume, prompts) = result.into_resume();
    assert_eq!(prompts[0].reason(), Some("SHA-1 mismatch"));
    assert!(discover(fixture.profiles()).instances.is_empty());

    fs::write(&local, b"abc").unwrap();
    let result = fixture.attempt(ModpackRequest::resume(
        resume.unwrap(),
        "Manual".into(),
        options(),
        files,
    ));
    assert!(matches!(
        result.outcome(),
        ModpackTerminalOutcome::Installed { .. }
    ));
    assert_eq!(
        fs::read(fixture.profiles().join("Manual/mods/example.jar")).unwrap(),
        b"abc"
    );
    let installed = discover(fixture.profiles());
    assert_eq!(
        installed.instances[0]
            .profile
            .game()
            .unwrap()
            .effective_version(),
        Some(VERSION)
    );
}

#[tokio::test]
async fn skipping_manual_files_completes_the_same_download_task() {
    use crate::desktop::downloads::{NeedsAction, TaskState};

    let fixture = Fixture::new(game_ready);
    let resume = restricted_attempt(&fixture).await;
    let task_id = resume.task_id();
    let waiting = fixture.attempt(ModpackRequest::resume(
        resume,
        "Manual".into(),
        options(),
        BTreeMap::new(),
    ));
    let (resume, files) = waiting.into_resume();
    let resume = resume.unwrap();
    assert_eq!(resume.task_id(), task_id);
    assert_eq!(files.len(), 1);
    let center = fixture.events.download_center();
    let (_, tasks) = center.snapshot();
    assert_eq!(tasks.len(), 1);
    assert_eq!(
        tasks[0].state(),
        TaskState::NeedsAction(NeedsAction::ManualFiles { count: 1 })
    );

    let result = fixture.attempt(ModpackRequest::skip_manual(
        resume,
        "Manual".into(),
        options(),
    ));
    assert!(matches!(
        result.outcome(),
        ModpackTerminalOutcome::Installed { .. }
    ));
    let (_, tasks) = center.snapshot();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].id(), task_id);
    assert_eq!(tasks[0].state(), TaskState::Completed);
    assert!(!fixture.profiles().join("Manual/mods/example.jar").exists());
}

#[tokio::test]
async fn a_folder_conflict_keeps_staged_files_for_the_next_attempt() {
    let fixture = Fixture::new(game_ready);
    let pack = fixture.pack().shared_pack();
    let plan = block_on(pack.plan(
        &BTreeSet::new(),
        axlauncher_modpack::PlanOptions::default(),
        &crate::desktop::curseforge::DesktopCurseForge,
    ))
    .unwrap();
    let mut pending = PendingInstall::new(
        fixture.data.clone(),
        ProfileFolderName::new("Recovered").unwrap(),
        plan,
        None,
        (
            begin_task(&fixture.events.download_center(), "Fixture").unwrap(),
            None,
        ),
    )
    .await
    .unwrap();
    fs::write(pending.seed_prepared_game(VERSION).join("kept"), b"staged").unwrap();
    let resume = fixture.suspended.keep(pending, &fixture.events);
    fs::create_dir(fixture.profiles().join("Blocked")).unwrap();
    let result = fixture.attempt(ModpackRequest::resume(
        resume,
        "Blocked".into(),
        options(),
        BTreeMap::new(),
    ));
    assert!(matches!(
        result.outcome(),
        ModpackTerminalOutcome::NeedsFiles {
            manual_files: 0,
            error: Some(_)
        }
    ));
    let resume = result.into_resume().0.unwrap();
    let result = fixture.attempt(ModpackRequest::resume(
        resume,
        "Recovered".into(),
        options(),
        BTreeMap::new(),
    ));
    assert!(matches!(
        result.outcome(),
        ModpackTerminalOutcome::Installed { .. }
    ));
    assert_eq!(
        fs::read(fixture.profiles().join("Recovered/kept")).unwrap(),
        b"staged"
    );
    assert_eq!(discover(fixture.profiles()).instances.len(), 1);
}

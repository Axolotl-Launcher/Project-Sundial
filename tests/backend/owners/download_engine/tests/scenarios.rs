// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Run explicitly with cargo bench --locked -p axlauncher_download_engine --bench download_scenarios -- s1.
use axlauncher_download_engine::{DownloadEngine, DownloadJob, DownloadWorkers};
use axlauncher_download_spi::DownloadPurpose;
use axlauncher_network::{ReqwestNetwork, download_metrics};
use axlauncher_network_spi::{
    DownloadBody, DownloadCandidate, DownloadProtocol, DownloadResponse, FetchError, Network,
    RangeRequest,
};
use futures::{StreamExt, stream};
use std::num::NonZeroU64;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

#[path = "scenarios/assets.rs"]
mod assets;
#[path = "../../../../support/download_http.rs"]
mod download_http;
use download_http::{Fault, Origin};
const MIB: usize = 1024 * 1024;
const MIRROR: &str = "https://mirror.test";
fn routes(scenario: u8, content: bool) -> ReqwestNetwork {
    use axlauncher_network::{DnsResolution, MirrorPreference, MirrorSettings};
    let mut settings = MirrorSettings::default();
    if content {
        settings.hosts.mcim = Some("mirror.test".parse().unwrap());
    } else {
        settings.hosts.bmclapi = Some("mirror.test".parse().unwrap());
    }
    if scenario == 15 {
        settings.files = MirrorPreference::OfficialOnly;
    }
    if scenario == 6 {
        settings.files = MirrorPreference::MirrorPreferred;
    }
    ReqwestNetwork::desktop_with_mirrors(settings, DnsResolution::System).unwrap()
}
struct Lab {
    start: Instant,
    measurements: assets::Measurements,
    engine: DownloadEngine,
    routes: ReqwestNetwork,
    client: ReqwestNetwork,
    paths: std::collections::HashMap<usize, [String; 2]>,
    official: Origin,
    mirror: Origin,
    scenario: u8,
    content: bool,
}

impl Network for Lab {
    async fn fetch(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        self.client.fetch(url).await
    }
    fn download_candidates(
        &self,
        urls: &[&str],
        trusted: bool,
        size: Option<u64>,
    ) -> Vec<DownloadCandidate> {
        let mut items = self.routes.download_candidates(urls, trusted, size);
        if self.scenario == 0 {
            items.retain(|c| c.url.starts_with(MIRROR));
        }
        self.gates(&items);
        items
    }
    const TRY_COLD_RACE: fn() -> Option<Box<dyn Send>> = ReqwestNetwork::TRY_COLD_RACE;
    const DOWNLOAD_EVENT: fn(&Self, axlauncher_network_spi::DownloadEvent) = |lab, event| {
        if event == axlauncher_network_spi::DownloadEvent::HedgeStarted {
            lab.measurements
                .hedges
                .fetch_max(lab.engine.stats().hedges_active, Relaxed);
        }
        (ReqwestNetwork::DOWNLOAD_EVENT)(&lab.routes, event)
    };
    fn download_estimate(&self, url: &str) -> axlauncher_network_spi::Estimate {
        self.routes.download_estimate(url)
    }
    fn observe_download(&self, url: &str, sample: axlauncher_network_spi::DownloadObservation) {
        self.routes.observe_download(url, sample);
    }
    fn download_host(&self, host: &str) -> axlauncher_network_spi::DownloadHost {
        self.routes.download_host(host)
    }
    async fn open_attempt<E: From<FetchError>>(
        &self,
        url: &str,
        protocol: DownloadProtocol,
        range: Option<RangeRequest<'_>>,
        generation: &std::sync::OnceLock<u64>,
        admission: impl Future<Output = Result<(), E>>,
    ) -> Result<DownloadResponse<impl DownloadBody>, E> {
        admission.await?;
        self.routes
            .open_tracked(url, Some(generation), self.dispatch(url, protocol, range))
            .await
            .map_err(E::from)
    }
}
impl Lab {
    async fn dispatch(
        &self,
        url: &str,
        protocol: DownloadProtocol,
        range: Option<RangeRequest<'_>>,
    ) -> Result<DownloadResponse<impl DownloadBody>, FetchError> {
        if !url.starts_with(MIRROR) && matches!(self.scenario, 3 | 9) {
            self.official.stats.requests.fetch_add(1, Relaxed);
            tokio::time::sleep(Duration::from_secs(15)).await;
            let error = FetchError::Transport {
                kind: axlauncher_network_spi::TransportFailure::Timeout(
                    axlauncher_network_spi::Phase::Connect,
                ),
                detail: "connect timeout".into(),
            };

            return Err(error);
        }
        self.inject(url).await?;
        self.measured(url, protocol, range).await
    }
    async fn file(
        &self,
        engine: &DownloadEngine,
        dest: &Path,
        i: usize,
        size: usize,
        sha1: &str,
    ) -> Result<(), String> {
        let hosts: &[&str] = if !self.content {
            &["resources.download.minecraft.net"]
        } else if i.is_multiple_of(2) {
            &["cdn.modrinth.com"]
        } else {
            &[
                "edge.forgecdn.net",
                "media.forgecdn.net",
                "mediafilez.forgecdn.net",
            ]
        };
        let prefix = if !self.content {
            "assets"
        } else if i.is_multiple_of(2) {
            "data"
        } else {
            "files"
        };
        let urls: Vec<_> = hosts
            .iter()
            .map(|host| format!("https://{host}/{prefix}/{i}/{size}"))
            .collect();
        let purpose = if self.content {
            DownloadPurpose::PackFile
        } else if size < MIB {
            DownloadPurpose::GameAsset
        } else {
            DownloadPurpose::GameFile
        };
        engine
            .download(
                self,
                DownloadJob {
                    sources: &urls.iter().map(String::as_str).collect::<Vec<_>>(),
                    destination: dest,
                    sha1: Some(sha1),
                    sha1_alternatives: &[],
                    size: Some(size as u64),
                    purpose,
                },
            )
            .await
    }
    fn report(&self) {
        self.report_assets();
        for (role, origin) in [("official", &self.official), ("mirror", &self.mirror)] {
            let stats = &origin.stats;
            println!(
                "{role} requests={} peak={} bytes={}",
                stats.requests.load(Relaxed),
                stats.peak.load(Relaxed),
                stats.bytes.load(Relaxed)
            );
        }
    }
}

fn digest(size: usize) -> String {
    let mut sha = sha1_smol::Sha1::new();
    let block = [0; 65536];
    for i in (0..size).step_by(block.len()) {
        sha.update(&block[..(size - i).min(block.len())]);
    }
    sha.digest().to_string()
}

struct Request {
    lab: Arc<Lab>,
    dest: std::path::PathBuf,
    i: usize,
    size: usize,
    hash: String,
    reply: tokio::sync::oneshot::Sender<Result<(), String>>,
}

impl Lab {
    async fn run(request: Request) {
        let lab = &request.lab;
        let result = lab
            .file(
                &lab.engine,
                &request.dest,
                request.i,
                request.size,
                &request.hash,
            )
            .await;
        request.reply.send(result).unwrap();
    }
}
fn workload(id: u8, content: bool) -> Vec<usize> {
    if content {
        vec![MIB; 300]
    } else if id == 15 {
        [65536, 16384, 4096]
            .into_iter()
            .cycle()
            .take(10000)
            .collect()
    } else if id >= 10 {
        vec![
            4096;
            match id {
                11 => 4096,
                14 => 1024,
                _ => 2048,
            }
        ]
    } else if matches!(id, 0..=3) {
        std::iter::repeat_n(4096, 3000)
            .chain((0..60).map(|i| (1 + i % 20) * MIB))
            .collect()
    } else {
        vec![MIB; 32]
    }
}

fn digests(sizes: &[usize]) -> std::collections::HashMap<usize, String> {
    sizes
        .iter()
        .copied()
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .map(|n| (n, digest(n)))
        .collect()
}

async fn scenario(id: u8, content: bool) {
    let lab = Arc::new(Lab::new(id, content).await);
    let root = tempfile::tempdir().unwrap();
    let sizes = workload(id, content);
    let hashes = digests(&sizes);
    let before = download_metrics::counts();
    let total = sizes.len();
    let start = Instant::now();
    let paced = id == 4 && std::env::args().any(|a| a == "s4-paced");
    let workers = DownloadWorkers::start(Lab::run).unwrap();
    let mut jobs = stream::iter(sizes.into_iter().enumerate())
        .map(async |(i, n)| {
            assets::pace(paced, i).await;
            let dest = root.path().join(i.to_string());
            let (reply, result) = tokio::sync::oneshot::channel();
            workers
                .submit(Request {
                    lab: lab.clone(),
                    dest: dest.clone(),
                    i,
                    size: n,
                    hash: hashes[&n].clone(),
                    reply,
                })
                .unwrap();
            let result = result.await.unwrap();
            if id == 6 && dest.exists() {
                assert!(
                    axlauncher_network::verify_reader(
                        std::fs::File::open(dest).unwrap(),
                        &hashes[&n]
                    )
                    .unwrap()
                );
            }
            result
        })
        .buffer_unordered(if id >= 10 { 1024 } else { 256 })
        .boxed_local();
    let (mut tail, mut failed) = (start, 0);
    for i in 1..=total {
        if let Err(error) = jobs.next().await.unwrap() {
            failed += 1;
            eprintln!("S{id} failed: {error}");
        }
        if i == total * 95 / 100 {
            tail = Instant::now();
        }
    }
    download_metrics::tail(tail.elapsed());
    let after = download_metrics::counts();
    println!(
        "S{id} content={content} duration={:?} tail={:?} failed={failed} hedge/won/rescue={:?}",
        start.elapsed(),
        tail.elapsed(),
        (after.0 - before.0, after.1 - before.1, after.2 - before.2)
    );
    lab.report();
    assert_eq!(failed, 0);
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let Some(name) = std::env::args().skip(1).find(|arg| !arg.starts_with('-')) else {
        eprintln!("Select a manual download benchmark (s1 through s15)");
        return;
    };
    match name.as_str() {
        "mirror" => scenario(0, false).await,
        "s10" | "s11" | "s12" | "s13" | "s14" | "s15" => {
            scenario(name[1..].parse().unwrap(), false).await
        }
        "s1" => scenario(1, false).await,
        "s2" => {
            scenario(2, false).await;
            scenario(2, true).await;
        }
        "s3" => scenario(3, false).await,
        "s4" | "s4-paced" => scenario(4, false).await,
        "s5" => restart_resume().await,
        "s6" => scenario(6, false).await,
        "s7" => scenario(7, false).await,
        "s8" => scenario(8, true).await,
        "s9" => scenario(9, true).await,
        _ => panic!("Unknown download scenario {name}"),
    }
}

async fn restart_resume() {
    const SIZE: usize = 500 * MIB;
    const CHILD: &str = "AXL_SCENARIO_RESTART_DIR";
    let hash = digest(SIZE);
    if let Some(dir) = std::env::var_os(CHILD) {
        let engine = DownloadEngine::default();
        engine.initialize_storage(axlauncher_storage::DataDir::isolated(&dir).unwrap());
        engine.set_speed_limit(NonZeroU64::new(32 * MIB as u64));
        let lab = Lab::new(5, false).await;
        let dest = Path::new(&dir).join("artifact");
        let run = lab.file(&engine, &dest, 0, SIZE, &hash);
        tokio::select! {
            result=run=>std::process::exit(if result.is_ok(){51}else{52}),
            ()=async {while engine.stats().bytes_received<SIZE as u64/2 {tokio::time::sleep(Duration::from_millis(10)).await;}}=>std::process::exit(50),
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("s5")
        .env(CHILD, dir.path())
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(50));
    let lab = Lab::new(5, false).await;
    let engine = DownloadEngine::default();
    engine.initialize_storage(axlauncher_storage::DataDir::isolated(dir.path()).unwrap());
    lab.file(&engine, &dir.path().join("artifact"), 0, SIZE, &hash)
        .await
        .unwrap();
    assert!(
        axlauncher_network::verify_reader(
            std::fs::File::open(dir.path().join("artifact")).unwrap(),
            &hash
        )
        .unwrap()
    );
    lab.report();
    println!(
        "re-downloaded bytes={}",
        engine
            .stats()
            .bytes_received
            .saturating_sub(SIZE as u64 / 2)
    );
}

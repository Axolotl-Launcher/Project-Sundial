// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! A loopback origin with independently scripted connections.
use std::io;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

#[derive(Clone, Copy, Default)]
pub struct Fault {
    pub latency: Duration,
    pub headers: Duration,
    pub stall: Duration,
    pub rate: usize,
    pub reset: bool,
    pub retry: Option<u32>,
    pub truncate: bool,
    pub ignore_range: bool,
    pub tamper: bool,
}

#[derive(Default)]
pub struct Stats {
    pub requests: AtomicUsize,
    pub peak: AtomicUsize,
    pub bytes: AtomicUsize,
    active: AtomicUsize,
}

pub struct Origin {
    pub url: String,
    pub stats: Arc<Stats>,
    task: JoinHandle<()>,
}

impl Drop for Origin {
    fn drop(&mut self) {
        self.task.abort();
    }
}
struct Active(Arc<Stats>);
impl Drop for Active {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, Ordering::Relaxed);
    }
}

impl Origin {
    pub async fn start(fault: impl Fn(usize) -> Fault + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let stats = Arc::new(Stats::default());
        let counters = stats.clone();
        let task = tokio::spawn(listen(listener, counters, fault));

        Self { url, stats, task }
    }
}
async fn pause(time: Duration) {
    if !time.is_zero() {
        tokio::time::sleep(time).await;
    }
}
async fn serve(stream: TcpStream, fault: Fault, active: Active) -> io::Result<()> {
    pause(fault.latency).await;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).await?;
    let size: usize = line
        .split_whitespace()
        .nth(1)
        .and_then(|path| path.rsplit('/').next()?.parse().ok())
        .unwrap_or(16);
    let mut range = None;
    loop {
        line.clear();
        if reader.read_line(&mut line).await? == 0 || line == "\r\n" {
            break;
        }
        if let Some(value) = line.to_ascii_lowercase().strip_prefix("range: bytes=")
            && !fault.ignore_range
        {
            let (start, end) = value.trim().split_once('-').unwrap();
            range = Some((
                start.parse::<usize>().unwrap(),
                end.parse::<usize>().unwrap() + 1,
            ));
        }
    }
    let mut stream = reader.into_inner();
    if fault.reset {
        return stream.set_zero_linger();
    }
    pause(fault.headers).await;
    if let Some(seconds) = fault.retry {
        return stream
            .write_all(
                format!("HTTP/1.1 429 Busy\r\nRetry-After: {seconds}\r\nContent-Length: 0\r\n\r\n")
                    .as_bytes(),
            )
            .await;
    }
    let (start, end) = range.unwrap_or((0, size));
    let status = if range.is_some() {
        format!(
            "206 Partial Content\r\nContent-Range: bytes {start}-{}/{size}",
            end - 1
        )
    } else {
        "200 OK".into()
    };
    let len = end - start;
    stream
        .write_all(
            format!("HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {len}\r\n\r\n")
                .as_bytes(),
        )
        .await?;
    send_body(stream, len, fault, &active.0).await
}

async fn send_body(
    mut stream: TcpStream,
    len: usize,
    fault: Fault,
    stats: &Stats,
) -> io::Result<()> {
    let chunk = if fault.rate == 0 {
        65536
    } else {
        (fault.rate / 10).max(1)
    };
    let block = vec![if fault.tamper { 1 } else { 0 }; chunk];
    let mut sent = 0;
    while sent < len {
        if sent == len / 2 && fault.truncate {
            break;
        }
        if sent == len / 2 {
            pause(fault.stall).await;
        }
        let end = if sent < len / 2 { len / 2 } else { len };
        let count = chunk.min(end - sent);
        if fault.rate > 0 {
            pause(Duration::from_secs_f64(count as f64 / fault.rate as f64)).await;
        }
        stream.write_all(&block[..count]).await?;
        stats.bytes.fetch_add(count, Ordering::Relaxed);
        sent += count;
    }
    Ok(())
}
async fn listen(listener: TcpListener, counters: Arc<Stats>, fault: impl Fn(usize) -> Fault) {
    let mut tasks = tokio::task::JoinSet::new();
    loop {
        while tasks.try_join_next().is_some() {}
        let (stream, _) = listener.accept().await.unwrap();
        let id = counters.requests.fetch_add(1, Ordering::Relaxed);
        let active = counters.active.fetch_add(1, Ordering::Relaxed) + 1;
        counters.peak.fetch_max(active, Ordering::Relaxed);
        tasks.spawn(serve(stream, fault(id), Active(counters.clone())));
    }
}

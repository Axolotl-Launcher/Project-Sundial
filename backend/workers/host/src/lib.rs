//! Runs the launcher's embedded libraries in on-demand worker processes.

mod bootstrap;
mod client;
#[path = "workers/dns.rs"]
mod dns;
mod limits;
mod native;
mod process;
mod protocol;
pub mod seed_map;
mod server;
pub use axlauncher_spi::Cancellation;
pub use bootstrap::{Images, WorkerShutdown};
pub use client::{
    Lease, LifecycleObserver, LifecycleSubscription, Request, Service, WorkerKind, WorkerLifecycle,
    WorkerState, subscribe_lifecycle,
};
pub use dns::{configure_dns, dns_resolution};
pub use native::Image;
pub use protocol::Event;

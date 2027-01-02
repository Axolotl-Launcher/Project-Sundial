use std::num::{NonZeroU16, NonZeroU64};
use std::time::Duration;

use axlauncher_event::{
    CallbackOptions, EventCategory, EventEnvelope, EventOrigin, EventPayload, LifecyclePhase,
};
use axlauncher_scheduler_backend::{Reply, SchedulerError};

use crate::desktop::data::DataRoot;
use crate::desktop::events::DesktopEvents;
use crate::desktop::instance_discovery::discover_changed_root;
use crate::desktop::instance_model::{
    Instance, InstanceDirectorySnapshot, InstanceDiscovery, InstanceRoot,
};
use crate::desktop::instance_pipeline::{InstanceCommandError, edit_error, submit, submit_traced};
use axlauncher_observability::operation_span;

const DIRECTORY_READ: CallbackOptions =
    CallbackOptions::new("instance-directory-read", 0, DIRECTORY_READ_TIMEOUT);

#[path = "artwork.rs"]
mod artwork;
pub(super) use artwork::normalize_pack_artwork;
pub use artwork::{ArtworkImage, load_artwork, save_artwork};
pub use axlauncher_storage::InstanceArt;

#[path = "wallpaper.rs"]
mod wallpaper;
pub use wallpaper::{WallpaperCover, download_wallpaper, save_wallpaper};

#[path = "browser.rs"]
mod browser;
pub use browser::{BrowseError, BrowserItem, FolderLocation};

const DIRECTORY_READ_TIMEOUT: std::time::Duration = Duration::from_secs(30);

#[path = "screenshots.rs"]
pub mod screenshots;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceFolder {
    Files,
    Schematics,
    Worlds,
    Screenshots,
    Logs,
}

impl InstanceFolder {
    // no-trace: pure folder capability check used during row rendering
    pub fn supports_file_actions(self) -> bool {
        matches!(self, Self::Files | Self::Schematics)
    }
}

pub fn import_schematics(
    events: &DesktopEvents,
    data: DataRoot,
    instance: Instance,
    sources: Vec<std::path::PathBuf>,
) -> Reply<(), InstanceCommandError> {
    let root = instance
        .location()
        .registered_root()
        .cloned()
        .map_or(InstanceRoot::Workspace, InstanceRoot::Minecraft);
    submit_traced(events, root.scope(&data, events), move |trace| {
        let _span = operation_span("instance.schematics.import", trace).entered();
        let target = instance
            .content_instance()
            .ok_or_else(|| edit_error(std::io::ErrorKind::InvalidInput))?;
        let files = target.files(&data.0).map_err(edit_error)?;
        files.import_schematics(&sources).map_err(edit_error)
    })
}

fn query<T: Send + 'static>(
    events: &DesktopEvents,
    read: impl FnOnce() -> std::io::Result<T> + Send + 'static,
) -> Reply<T, BrowseError> {
    let event = EventEnvelope::new(
        axlauncher_event::EventScope::System,
        EventOrigin::User,
        DirectoryRead(()),
    );
    events.query(event, DIRECTORY_READ, move |_| async move {
        tokio::task::spawn_blocking(read)
            .await
            .map_err(|_| SchedulerError::Interrupted)?
            .map_err(BrowseError::Io)
    })
}

pub fn open_folder(
    events: &DesktopEvents,
    data: DataRoot,
    instance: Instance,
) -> Reply<(), InstanceCommandError> {
    let tree = instance
        .location()
        .registered_root()
        .map_or(InstanceRoot::Workspace, |root| {
            InstanceRoot::Minecraft(root.clone())
        });
    submit(events, tree.scope(&data, events), move || {
        reveal_folder(&instance, &data).map_err(edit_error)
    })
}

fn reveal_folder(instance: &Instance, data: &DataRoot) -> std::io::Result<()> {
    let directory = instance.location().directory();
    match instance.profile_id() {
        Some(id) => axlauncher_state::profile::open_folder(&data.0, directory, id),
        None => axlauncher_storage::open_folder(directory),
    }
}

#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct InstanceReadError(#[from] SchedulerError);

#[derive(Clone)]
struct DirectoryRead<T>(T);

impl<T: Send + Sync + 'static> EventPayload for DirectoryRead<T> {
    const PROCESSORS: axlauncher_event::EventProcessors<Self> =
        axlauncher_event::EventProcessors::OBSERVE_ONLY;
    const CATEGORY: EventCategory = EventCategory::Instance;
    const PHASE: LifecyclePhase = LifecyclePhase::Requested;
    const SCHEMA_VERSION: NonZeroU16 = crate::desktop::EVENT_SCHEMA_VERSION;
}

#[derive(Clone)]
pub struct DirectoryCheck(Vec<(InstanceRoot, InstanceDirectorySnapshot)>);

impl DirectoryCheck {
    pub fn new(snapshots: Vec<(InstanceRoot, InstanceDirectorySnapshot)>) -> Self {
        Self(snapshots)
    }

    fn run(self, paths: &DataRoot, events: &DesktopEvents) -> Vec<DirectoryUpdate> {
        self.0
            .into_iter()
            .filter_map(|(root, previous)| {
                let version = root.state_version(paths, events);
                let discovery = discover_changed_root(&paths.0, &root, &previous)?;
                Some(DirectoryUpdate {
                    root,
                    previous,
                    discovery,
                    version,
                })
            })
            .collect()
    }
}

pub struct DirectoryUpdate {
    root: InstanceRoot,
    previous: InstanceDirectorySnapshot,
    discovery: InstanceDiscovery,
    version: Option<NonZeroU64>,
}

impl DirectoryUpdate {
    pub fn root(&self) -> &InstanceRoot {
        &self.root
    }

    pub fn matches(&self, current: &InstanceDiscovery) -> bool {
        current.directory_snapshot().same_scan(&self.previous)
    }

    pub fn into_discovery(self) -> (InstanceDiscovery, Option<NonZeroU64>) {
        (self.discovery, self.version)
    }
}

pub fn check_directories(
    events: &DesktopEvents,
    data: DataRoot,
    check: DirectoryCheck,
) -> Reply<Vec<DirectoryUpdate>, InstanceReadError> {
    let scope = events.root_events(data.identity()).scope().event_scope();
    let envelope = EventEnvelope::new(scope, EventOrigin::System, DirectoryRead(check));
    let reader = events.clone();
    events.query(envelope, DIRECTORY_READ, move |check| async move {
        blocking(move || check.0.run(&data, &reader)).await
    })
}

async fn blocking<T: Send + 'static>(
    read: impl FnOnce() -> T + Send + 'static,
) -> Result<T, InstanceReadError> {
    tokio::task::spawn_blocking(read)
        .await
        .map_err(|_| SchedulerError::Interrupted.into())
}

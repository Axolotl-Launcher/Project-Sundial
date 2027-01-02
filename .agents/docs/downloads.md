<!-- SPDX-FileCopyrightText: 2026-2027 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->

# Download tasks and the transfer control plane

Core owns desktop download tasks through `desktop::downloads::DownloadCenter`.
Core dispatches transfers to two download workers. The
Downloads page projects snapshots and submits typed actions. See
[download protocol behavior](download-protocol.md) for source
selection, admission, retries, verification and mirror limits.

## Rules

1. Get a launcher file downloader only from a task stage:
   `StageHandle::downloader` or `pack_downloader`. Core does not export its
   transport `Downloads` or its route. The desktop-private untracked constructor
   serves only authlib-injector preparation, and a policy test pins its caller.
2. Metadata requests use `Network` and appear as a stage. Never register them
   as files. Every file byte reaches the shared engine, including Java runtime
   objects.
3. One user action is one task. Only its owner (`TaskOwner`) sets the outcome.
   Nested work, such as the game installation inside a modpack import, receives
   `TaskStages` and finishes only its own stages.
4. An owned install task takes its outcome from the same `InstallOutcome` that
   publishes `InstallTerminal`, after the profile or instance write. A caller
   refused with `DownloadsClosed` still publishes its reserved terminal.
5. Downloaders, closures and the page never hold a `TaskOwner`. They hold
   `TaskStages`, a `StageHandle` or a `TaskId`, and cancel by ID. Dropping an
   owner without an outcome records Failed, or Cancelled while it needs action.
6. Stages only move forward within an attempt. A Java retry does not reopen a
   Done stage, totals keep their maximum, and Pending stages end as Skipped.
   A new attempt calls `reset_install_stages`. Add every repeating `Progress`
   variant to the install sampling rule.
7. Only the owner's final publish calls `begin_commit` on the task
   cancellation. After that the task can no longer be cancelled.
8. `DownloadTasksChanged` carries only a revision and is published in
   `EventScope::Downloads`, never in `EventScope::System`, whose slots install
   and content terminals reserve. The page rereads `snapshot()`, samples byte
   counters while a task runs, and never starts follow-up work from a
   notification.
9. Only the current attempt can roll back received bytes. Declared totals
   come from `set_expected`. Each transfer advances an atomic byte counter.
   Snapshots sum the in-flight bytes up to the declared size. A successful
   transfer settles them. A failed transfer drops them. Labels and reasons
   in snapshots are display text. Keep URLs out of events and logs.
10. Core submits owned requests to `DownloadWorkers` in round-robin order.
    Each worker polls local futures on its own runtime. Both share the route
    clients, health book, engine quotas, adaptive window and destination locks.
    Callers await the reply. A transfer stops on cancellation
    or when its caller stops waiting.
11. An installation holds its game and workspace locks for the whole
    in-process run, and its own runtime lock for Java runtime files, so every
    transfer it starts settles under those locks.
12. An installation transfer belongs to the stage active at dispatch. Pass
    its `DownloadPurpose` through the owned request to select the transfer
    profile. A scheduling lane and a user-visible stage have different roles.
13. `configure_limits` applies the settings' connection and bandwidth limits to
    the shared engine immediately.
14. `DownloadCenter` closes before event dispatch closes. It then refuses new
    tasks and cancels running ones.
15. Every stage downloader inherits its task cancellation token. A dropped
    transfer closes the engine reply and commit gate, and bounds its drain wait,
    so cancellation releases install locks and settles the task within a
    deadline.
16. A finished task always has a terminal state and every stage settled. Debug
    invariants and the download pipeline policy gate reject dangling tasks or
    unfinished stages.
17. Metadata install phases stay inside the installation cancellation select
    and never run blocking certificate-chain retrieval on the polling thread.
    Cancelling a stalled metadata request settles the task and releases its
    locks without waiting for a retry or network timeout. The active stage row
    shows the task's cancelling state.

## Reading task and source status

The network owner now emits closed service identifiers at the snapshot boundary.
A response appears at headers and remains visible until the last body closes.
Only the body outcome settles health. Recent throughput refreshes display age
independently of failure decay.

The public metric functions `hedge_started`, `hedge_won` and `rescue` were
removed. Transport adapters forward `DownloadEvent` through
`Network::DOWNLOAD_EVENT` to the provider that owns the counters.

The download center subscribes to the latest `DownloadTasksChanged` revision.
While a task is running, a single 300 ms sampler measures byte deltas for
the title bar and Downloads page. Opening the page refreshes the task
snapshot. Only the visible task list reads `desktop::downloads::source_status()`.
Switching to history or leaving the page clears the source rows. The timer
stops when the last running task finishes or pauses for a user decision.

Source rows summarize recent network observations across the desktop.
Network reads the shared origin health
book without opening a connection, reserving a probe or changing ranking.
It keeps samples from the last minute and circuits that are still open.
Core selects the latest observation for each `SourceName` in stable order.
Unrecognized hosts share the generic Other row. The public row contains
only two enums, optional last response latency and optional estimated
bytes per second. Keep hostnames, URLs, error strings and credentials out
of this contract. Missing measurements display as a dash.

| State | Meaning |
| --- | --- |
| `Ready` | The circuit admits normal requests. |
| `Degraded` | The source still admits requests but has a high recent failure rate. |
| `Open` | The circuit temporarily blocks requests. |
| `Probe` | A limited probe may test whether the source has recovered. |

The warning requires at least ten outcomes, more than two failures after
decay and a failure rate of at least 30%. It clears after 30 seconds below
10%. Response latency, low throughput and losing a connection race do not
trigger the warning. The warning itself never promotes a fallback.

The developer panel reads `ProbeStats` while its probe or batch runs.
`window` is current admission capacity. `hedges_active` counts leased backup
slots. `hedges_won` and `resumed_bytes` accumulate across the shared engine's
lifetime. The connection setting is the upper bound on the window.
Asset admission starts at up to 64 requests. The official asset CDN can
grow to 256 while BMCLAPI remains limited to 16. If the mirror fills,
pending assets can move to an available official slot. The queue rechecks
the circuit deadline even when every file is already waiting. A probe
uses a pending file and keeps the usual digest and publication checks.
The downloads page never schedules recovery or sends diagnostic traffic.
Changing a source preference affects future routes. The mod and modpack
selector controls the MCIM file route independently of Minecraft metadata,
game files and Maven Central.

## Resuming a file

Core activates the resolved storage root with the accepted network settings.
A stale reload cannot replace the current root. Each job takes a snapshot
before waiting for its destination lock, so in-flight transfers keep their
registry across root changes. The standalone converter supplies its own root.
Storage owns the startup sweep and the paths for partial files and journals.

A known or probed length of at least 8 MiB and either a trusted SHA-1 or
SHA-512 digest or a strong ETag qualify a ranged transfer for
[partial staging](filesystem-paths.md#partial-downloads). Smaller files,
transfers without a stable identity and contended locks use temporary files.

If the first range of a fresh transfer returns a whole body, use that
response in a temporary file and release the empty resume journal. A
slow whole response can race a backup. The final digest still decides
whether to keep the file.

A file job shares one locked stage across attempts. The job retains the
resume journal and stage lock when an individual range future is dropped.
Only file-level cancellation skips queued transfers. Submitted cleanup and
active disk work drain before the job releases the stage. A matching length and
trusted digest allow a new source or session to request just the gaps. Without
a trusted digest, probe the representation and match its strong ETag and the
SHA-256 of its full effective URL. Send `If-Range` on subsequent requests.
A persistent range must return the matching strong tag and effective
resource. A missing tag invalidates the saved intervals too. An ordinary
temporary conditional range may omit the ETag. Never persist
the original URL or its signed query string.

Record merged half-open intervals after the data write. Checkpoint every
4 MiB or two seconds and flush on pause, failure and cancellation. Keep
polling active writers while the checkpoint waits for disk access. The disk
mutex grants access in FIFO order. A writer ahead of the checkpoint must be
polled to take its turn or both operations can stall. Finish any checkpoint
in progress before returning. Without a trusted digest,
sync data before replacing the journal. Cancellation drains
submitted disk work before the final checkpoint. Progress starts at the
covered byte count. `TransferStats.resumed_bytes` counts reused bytes separately
from bytes received over the network.

Only full coverage, successful verification and the final commit gate allow
atomic promotion. If reused bytes fail verification, discard the stage and
allow one clean whole-file retry without charging the origin an integrity
failure. Rejection at the commit gate leaves the verified stage available.

Storage rebuilds malformed registry JSON under the document lock.
Unavailable partial-file setup or an unwritable initial journal can fall
back to temporary staging. A later metadata failure leaves the last durable
checkpoint usable. Data writes, required syncs and final verification remain
fallible. An invalid SHA-1 cannot authorize a digest journal or bypass the
final check.

## Sharing ranges between sources

Only a trusted digest permits splitting a file across origins. Fresh ranges
can use ready `Primary` candidates with available host capacity. The first
round shares distinct ranges across sources. Without a speed cap, later
splits prefer measured sources ranked for the size of the new range. The
initial source handles unsampled work after the first round. In automatic mode, a healthy
content CDN keeps MCIM in `Fallback`, including during range discovery.
[Source policy](download-protocol.md) governs failover, slow
hedges and circuit-based promotion. Mirror assets use whole requests.

Reject unsolicited partial responses to whole-file requests. Check the
exact byte interval before writing. A CDN can report a stale Content-Length
or Content-Range total. Use the total only to plan transfers of unknown
size. If the first data range disagrees with the probe and neither a trusted
digest nor a caller-supplied size is available, restart with a whole response
so a growing file cannot be published as a prefix. Verify the received bytes
against the requested digest or, without a verifier, the caller's expected size.
Never send another origin's ETag to a peer. A failed digest on mixed bytes
isolates the contributors for clean whole-file attempts. Attribute an
integrity failure only when a single source supplied the failing file.

## Adding a task type

1. Add a `DownloadTaskKind` variant and any new `StageKind`. The frontend
   matches both exhaustively, so labels and icons fail to compile until added.
2. Begin the task where the user action is accepted, before spawning work, so
   the page can cancel it at once.
3. Download only through `stage.downloader(..)`. Call `set_expected` when the total
   is known, and select on `stages.cancellation().cancelled()`.
4. Map the flow's result to `TaskOwner::finish` in one place.
5. Test the stage sequence, cancellation before and after commit, and owner
   drop.

## Stage sources

| Stage | Started by | File totals from |
| --- | --- | --- |
| GameMetadata | `Progress::Version` | none |
| LoaderInstaller | `Progress::Loader` | relayed transfers |
| GameFiles | `Progress::CheckingFiles` | `Progress::Downloading { total }` |
| JavaRuntime | `Progress::Java` | `Progress::RuntimeFiles { total }` |
| LoaderProcessors | `Progress::Processors` | none |
| PackArchive | modpack service | the selected catalog file |
| PackFiles, ManualFiles, Overrides | modpack service | the install plan |
| ContentFiles | content, catalog and diagnostic flows | the request |
| Publish | the owner's final commit | none |

A modpack task can wait for optional choices, a retry or manual files.
Automatically retry temporarily unavailable files after the batch, with
at most four concurrent files. Start at two seconds, doubling to a minute
when the pending count does not shrink. Reset the delay and the stalled
round count after progress, and stop after 30 consecutive retry rounds
without progress. A permanent error also stops the retry loop at once;
unavailable files stay pending for a later attempt instead of retrying
behind a failure that already decides the outcome. Keep the same task and
staging directory until success or cancellation, so a retry only fetches
the files that are still missing. Files with no automatic source and a
verifiable manual page enter the manual list, and so do files whose
automatic download failed permanently or exhausted the stalled retry
rounds when a verifiable manual page exists. Show that list whenever the
task waits for files, including after a failure, with Retry offered
beside manual resolution; retrying re-attempts the failed files
automatically, while supplying a file settles it without a download.
The Downloads page routes actions by task ID to the session's modpack attempt
registry. Skipping resumes without the missing files. Abandoning releases
the staging lease and cancels the task.

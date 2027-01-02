<!-- SPDX-FileCopyrightText: 2026-2027 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->
# Download protocol behavior

## Numeric constants

The protocol numbers are defined once as named constants in
`backend/owners/download_engine/src/lib.rs` (`mod protocol`). That module
re-exports the constants from their owning modules; update the definition and
its unit tests (`tests/backend/owners/download_engine/src/protocol.rs`) before
changing a number in this document.

| Constant | Value |
| --- | --- |
| `QUICK_OPEN` | 450 ms |
| `MEDIUM` | 4 MiB |
| `LARGE` | 8 MiB |
| `DEFAULT_BUFFER_BUDGET` | 16 MiB |
| `DEFAULT_MIN_SPLIT` | 512 KiB |
| `RANGE_THRESHOLD` | 1 MiB + 1 |
| `INITIAL` | 8 |
| `TRIAL` | 16 |
| `SAMPLE` | 300 ms |
| `MIN_PEERS` | 6 |
| `SEGMENT_TIME` | 2 s |
| `GROUP` | 5 |
| `QUICK` | 8 |
| `KIB` | 1024 |
| `PAIR_MIN` | 48 KiB |
| `BURST` | 320 KiB |
| `FOURTH_SAMPLE` | 1200 ms |
| `INTERVAL` | 900 ms |
| `BUFFER_BYTES` | 64 KiB |
| `CHECKPOINT_BYTES` | 4 MiB |
| `CHECKPOINT_TIME` | 2 s |
| `RECOVERIES` | 3 |
| `FIRST_BACKOFF_MS` | 500 |
| `COOLDOWN_JITTER_MS` | 100 |
| `WAIT_LIMIT` | 30 s |
| `FIRST` | 5 |
| `SECOND` | 9 |
| `PROBES` | 4 |
| `INITIAL_HANDSHAKES` | 3 |
| `HANDSHAKES` | 10 |
| `MIN_SAMPLES` | 4 |
| `TICK` | 250 ms |
| `WINDOW` | 3 s |
| `WINDOW_INITIAL` | 32 |
| `ASSET_FLOOR` | 64 |
| `FREEZE_BYTES_PER_SLOT` | 256 KiB/s |
| `FREEZE_MIN` | 4 |
| `FREEZE_MAX` | 64 |
| `ASSET_TINY_INTERVAL` | 250 ms |
| `TINY_COMPLETION_THRESHOLD` | 32 |
| `EVALUATION_INTERVAL` | 1 s |
| `FAILURE_MIN` | 3 |
| `FAILURE_DIVISOR` | 20 |
| `SHRINK_NUMERATOR` | 7 |
| `SHRINK_DENOMINATOR` | 10 |
| `SHRINK_FLOOR` | 8 |
| `SHRINK_HOLD` | 3 s |
| `GROWTH_THRESHOLD` | 1.20 |
| `REVERT_THRESHOLD` | 1.05 |
| `REVERT_HOLD` | 5 s |
| `GROWTH_DIVISOR` | 8 |
| `GROWTH_MIN_STEP` | 4 |
| `BATCH_EXPAND_DIVISOR` | 2 |
| `TINY_SHARE_FACTOR` | 2 |
| `BUSY_NUMERATOR` | 9 |
| `BUSY_DENOMINATOR` | 10 |

### TLS trust
Outbound HTTPS clients load the installed native roots once through
`rustls-native-certs` and verify certificates with rustls WebPKI using only
those roots. They do not run the platform chain builder's online revocation
retrieval, so validation cannot block a runtime poller or delay cancellation.
Handshake probes use the same trust anchors.

### Admission and limits

Core submits desktop file jobs to the shared engine. `DownloadPurpose` selects
the admission lane. Loader installers, pack archives and individual content
files have priority. When both other lanes have waiters, regular downloads
and pack files alternate. Diagnostics use the regular lane.

The default ceiling is 256 requests. The shared window starts at 32
(`WINDOW_INITIAL`). During slow start, assets, content batches on
high-capacity hosts and files eligible for more than 32 requests can raise
it to 64 (`ASSET_FLOOR`). When saturated, an error-free batch can double
the window after half a window (`BATCH_EXPAND_DIVISOR`) of tiny
completions in one interval. Always observe the configured ceiling.
Count completed files for batches dominated by tiny files
(`TINY_SHARE_FACTOR`) and bytes otherwise. Evaluate once a second
(`EVALUATION_INTERVAL`), or after 250 ms (`ASSET_TINY_INTERVAL`) and at
least 32 (`TINY_COMPLETION_THRESHOLD`) tiny completions during asset slow
start. Remember saturation between evaluations. A busy error-free window
(`BUSY_NUMERATOR`/`BUSY_DENOMINATOR`) can trial more slots even at a
steady rate (`GROWTH_THRESHOLD`, `GROWTH_DIVISOR`, `GROWTH_MIN_STEP`).
Revert gains below 5% (`REVERT_THRESHOLD`) and hold for five seconds
(`REVERT_HOLD`). Isolated asset errors go to the origin circuit while work
continues. Failures across origins or a loss of progress can reduce the
global window (`FAILURE_MIN`, `FAILURE_DIVISOR`, `SHRINK_NUMERATOR`,
`SHRINK_DENOMINATOR`, `SHRINK_FLOOR`, `SHRINK_HOLD`). A speed limit
freezes the window at one slot per 256 KiB/s (`FREEZE_BYTES_PER_SLOT`),
bounded to 4–64 (`FREEZE_MIN`–`FREEZE_MAX`) and capped by the configured
ceiling. All file bodies share the bandwidth bucket. A cap disables
preconnect, speculative requests and throughput learning.

Network supplies host identity and capacity separately. The official asset
CDN and recognized Modrinth and CurseForge content CDNs allow up to 256
requests for assets, pack files and content batches. Individual jobs and
other Mojang hosts allow up to 64. Other hosts, BMCLAPI and Aliyun allow
16 each. MCIM allows four.
HTTP/2 streams count separately even when they share a connection.
The engine acquires a file share when applicable, then origin, host, asset
and global capacity in that order. Minecraft assets also share a 256-request
quota. No connection slot is held during retry delays or rescue parking.

Files, ranges and backup requests share an opening window by origin.
Start with five requests, or six for a known file below 4 MiB. For a
large transfer, five successful responses with bodies still open allow
one more probe. Six live successes allow nine requests. From nine on,
admit at most four probes beyond the live count and test just one slot
beyond each power of two before crossing it. Once a large HTTP/1.1
transfer has a window of nine, keep at most four probes waiting for
headers even if other bodies finish and free slots. A full window of
successes can add four slots even when bodies have already closed.
For a short batch with at least nine slots and at most four live bodies,
a full window of successes adds eight slots. Cancellation before headers
adds no evidence. The recovery ceiling bounds each increase. Responses
at that ceiling cannot accumulate credit for a burst when it expires.
The window disappears with its last user.

When a short batch takes at least 450 ms to get its first successful
headers, pace files up to 1 MiB once the window reaches nine slots.
Allow four sends immediately after an idle period, then space them by
the smaller of 3 ms and 200 ms divided by the window width. Only the
front of the queue waits on a timer so a late wakeup cannot release a
backlog. A throttle cancels both the timer and the queue. Larger files
on the same origin skip this pacing.

Network can overlap connection setup with origin admission. If an
HTTP/1.1 request starts a handshake before admission, it uses a client
without idle pooling so a reused connection cannot bypass admission.
For large HTTP/1.1 transfers, a response already streaming during the
first 450 ms lets peers wait for admission before choosing a connection.
Peers can reuse idle connections until the window reaches nine or
the first 450 ms elapse. A multiplexed shard that has attempted a request
waits for admission before sending another stream. Track first use on
the client because a redirect can warm a different origin on the same
shard. A 429 can leave a
reusable connection in a shard that no longer counts as ready. A
rejection wakes pending requests to cancel them. Every connection
in setup already holds its applicable file, host, asset and global quotas.
The eight-second connection timeout covers setup. Response deadlines,
tiny transfer and cold probe deadlines, and the first-byte health
estimate start at send admission.

### Profiles and ranges

These are the defaults for known sizes. The per-file setting can lower any
width. An explicit HTTP/2 policy selects that protocol.

| Size | Default protocol | Maximum parallel primary requests per file |
| --- | --- | --- |
| Up to 1 MiB | Negotiated | 1 primary, whole file |
| Above 1 MiB and below 2 MiB | Negotiated on Mojang, HTTP/1.1 elsewhere | 4 |
| 2 MiB to below 4 MiB | Negotiated on Mojang, HTTP/1.1 elsewhere | 8 |
| 4 MiB to below 16 MiB | HTTP/1.1 | 16 |
| 16 MiB to below 24 MiB | HTTP/1.1 | 32 |
| 24 MiB to below 32 MiB | HTTP/1.1 | 48 |
| At least 32 MiB | HTTP/1.1 | 64 |

MCIM allows at most two requests per file. Below 8 MiB, widths above four
require a trusted digest, a Mojang or recognized content host and no speed
limit. Apply file, host and live connection limits before scheduling.

For a fresh, verified file of known size on Mojang or a recognized content
CDN, confirm range support with the first stripe before sending the others.
Reuse a whole response when the server ignores Range. A valid partial
response releases the other stripes as soon as its headers arrive. If
headers stall, one same-origin request can race the first stripe within
the existing hedge and request limits. On an unmeasured path, allow
1.25 seconds for the first range handshake in the endgame. Keep the
shorter probe for a cold mirror. Keep saved intervals on resume.

Sample committed bytes every 300 ms during startup. A live bandwidth
cap suspends sampling. A 4 to 8 MiB file with 16 HTTP/1.1 slots can
start with five ranges if each fits the configured minimum. Assign
seven sixteenths to the first response, three to the preconnected
peer and two to each remaining peer. Expand to at most 16 when the
measurements indicate a per-connection cap. Explicit HTTP/2 and
automatic protocol choices remain in effect.

For a verified parallel start with at least 32 full-sized slots, assign
roughly seven sixteenths of the file to the first response and half
as much to its warm peer. Start five disjoint ranges, or eight when the
first headers arrive within 450 ms. On the second sample, a late
handshake can leave unequal totals. Compare each leader with its own
previous byte count before expanding. When relying on two new TLS
records per leader, the slower one must also have received at least a
third of the faster one's bytes, allowing 1 KiB for a record boundary.
Wait for another sample if the leaders are still accelerating rapidly,
even if both pass the byte threshold. Once a cold peer delivers data,
compare peers launched together.

On the third sample, compare the last interval on the leading pair as
well. If they advance at similar rates and the next three streams are
moving together, expand before all five have similar byte counts.
A stalled pair or a burst on one connection cannot trigger this shortcut.
Once the fourth sample arrives, require the later streams to catch up.
A few TLS records arriving together on an upstream bottleneck can
otherwise look like a per-connection limit.

After two seconds, two comparable leaders and two advancing cold peers
can compensate for a delayed TLS record. If neither leader has reached
1.5 MiB and the group would stop growing, measure the next 900 to
1,800 ms from a common baseline. If a leader reaches 1 MiB or the
decision relies on a gain above 320 KiB from that baseline, require
four of the five measured streams to make at least half the fastest
gain. Together the three cold peers must also gain at least two thirds
as many bytes as the leading pair. Allow one TLS record at each
boundary. Otherwise keep those streams intact to leave room for
acknowledgements.
If at least two cold streams had not delivered any bytes at the
baseline and a leader reaches 1 MiB, record a second baseline 600 to
900 ms later. When the first comparison fails, a gain above 320 KiB
over at least 900 ms from this later sample can still qualify under
the same peer checks. Keep the original deadline and any earlier
expansion. An uneven group with slower leaders can still reuse idle
connections.

Stop sampling when an original member finishes. Discard the baseline
when a bandwidth cap interrupts the measurement.

Give earlier groups more work as the number of admission rounds increases.
In the endgame, allow an opening or restarted group to split down to
one third of the normal minimum, subject to the endgame minimum. Warm
connections can still help with smaller pieces once the opening phase
ends. When a late start moves past the planned cut, keep the bytes
reserved for writing on the original stream. Split only the remaining
suffix, reducing its stripe count if needed to preserve the minimum.
A cut must leave every pending write inside its original range.

Other eligible fresh transfers can start with eight stripes. Estimate
sustained throughput after three samples. Probe an uncertain path at
up to 16 requests and a suspected per-stream limit at up to 32. A gain
above 25% can double the width. A gain below 5% returns to eight and
combines adjacent unstarted work. Keep saved intervals, delayed retries
and active ranges intact when combining work.

Objects up to 64 KiB with one SHA-1 and no additional verifier can use a
shared buffer and verify before staging. Mirror assets stay whole. For an
unknown length, installers, pack archives, individual content downloads and
single-file diagnostics can probe byte zero when parallelism permits. Reuse
the probe result when switching to temporary staging. Preconnect uses
an HTTPS HEAD at the origin root, without file paths, query parameters or
redirects. A successful warmup is shared per origin and protocol. Failure
and cancellation release the warmup slot. Skip the extra warmup for a
single-stream file up to 1 MiB. The initial race between different cold
origins remains available.

Weighted shares reserve capacity for other files. Range splitting targets
the segment with the most estimated time left. The normal minimum is
512 KiB, or 4 MiB for large MCIM files. Large non-MCIM transfers and
verified parallel starts with at least eight slots may reduce the
minimum to 64 KiB when the lane has no waiter and fewer than half the
window's slots are active. Measured segment speed also constrains the cut.

### Source selection and recovery

Network ranks eligible candidates by tier, circuit state, estimated response
time, throughput and failure history. Health belongs to the requested
origin even across redirects. Headers supply latency and the body outcome
settles success or failure. An open circuit blocks admission. If all
candidates are open, the earliest to recover may probe. An eligible second
metadata source can race the first after a stagger. Cold races share four
slots across metadata and file downloads.

When multiple ready file primaries have no throughput history, race their
distinct origins for up to two seconds within host and connection limits.
For files up to 1 MiB, existing latency measurements also skip the race.
Recheck the winner against current eligibility before starting the transfer.
Keep the ranked order if no connection wins, a mirror is preferred, a
circuit needs a probe, or a real transfer supplies measurements during the race.
Preconnect outcomes never count as transfer failures. For empirical routes with an
eligible alternate, limit cold original admissions to four or half the window
when smaller. A missed tiny-file deadline counts as a transport failure even
when it cancels the network timer. Report the generation from the actual
admission so late results cannot settle another circuit round.

A dispatched race loser gets a temporary ranking penalty. It contributes
no failure sample. If all cold attempts lose before a latency measurement,
one independent asset request can wait up to 1.5 seconds for headers.
An origin trips on five consecutive failures or at least 50% failures
after ten samples. For a previously responsive official asset CDN, first
restrict admission to probes and require an independent failure. Its
initial backoff is three seconds. Other origins start at 15 seconds.
Double the delay to a five-minute base with 20% jitter. Two integrity
mismatches within ten minutes use a separate ten-minute interval.

Only the head of the waiting asset queue watches host releases and the
earliest circuit or cooldown expiry. Reconsider unsent jobs at admission.
A ready slower primary can take work when a faster host fills up. A
recovering asset source gets one whole-object probe from pending work
without speculative competition. Keep a promoted fallback eligible until a successful probe restores normal
selection. Keep the network maximum of two concurrent official probes
and one per mirror across routes.

In automatic mode, Minecraft and loader sources can compete with approved
mirrors for verified downloads. Files and metadata without verification
stay on official sources in this mode. Modrinth and CurseForge file requests prefer
official CDNs. MCIM requires an approved path and a trusted SHA-1 or SHA-512
under every preference. It remains a fallback until eligible transport or
server failure, a slow transfer hedge or an official circuit opening. Official-only
disables the mirror. Mirror preference changes ranking without relaxing
verification, redirect checks or quotas. Catalog credentials never go to
mirrors. CurseForge edge range 404s may trigger a separate redirect lookup.
A mirror cannot redirect through an open circuit.

A body without progress for 1.25 seconds, or 750 ms in the endgame,
can trigger a hedge. After one second, a rate below 32 KiB/s with more than
128 KiB outstanding can also qualify. With at least four live rate samples
in the same group, require the transfer to fall below a quarter of the
median rate, or half in the endgame. The median includes up to four bodies
of at least 256 KiB completed in the last three seconds so that fast peers
remain visible after they finish. This relative threshold also replaces
the 16 KiB/s floor for sustained slowdowns. Latency and throughput inform
ranking without disqualifying a ready peer. Slow transfers prefer a
different ready primary before a fallback. A non-cold whole-file hedge
may duplicate the original when no alternative is ready. For tiny content
and pack batches, defer same-origin duplicates while another request
is active or the transfer had to queue for origin capacity. Give a
single-source range moving at 32 KiB/s at least 1.5 seconds to warm up.
A fast prefix can conceal a sustained slowdown above 64 KiB/s. Once the
queue drains, require two slow samples, at least 512 KiB received, a
fourfold drop from the average, over three seconds of work remaining
and evidence of a faster peer. Community mirrors never receive
same-origin duplicates. Whole files allow one active hedge and two in
total. Trusted ranges can use four attempts, with up to four more when
a wide transfer has no gaps queued and at most four ranges left.
The engine permits eight hedges at once, including at most two targeting
MCIM and eight targeting BMCLAPI. Whole-file copies have separate progress
and staging. Only a verified winner can commit. A replacement for a
moving range must catch up
before taking over its unwritten suffix. Include in-flight writes when
racing a final buffer and skip any overlap after draining those writes.
See [range verification and resume](downloads.md#resuming-a-file).

Each source has three recoveries. Writing 1 MiB between recoveries refreshes
that allowance. Each source has 12 requests per file, including probes,
hedges and retries. Reserve the last request for rescue. A verified file
with at least eight slots gets additional requests for fresh ranges
starting after byte zero on the first eligible source. Their number is
bounded by the file width minus one. A throttle can restore split slots
for cancelled siblings, keeping at most the original allowance available.
The restoration limit halves after each wave until it reaches zero.
Throttling cannot replenish the ordinary retry budget.
Changing sources does not grant more split slots. On a replacement
source, limit the initial range plan to the ordinary request budget
and keep two requests for recovery. Charge one ordinary recovery per
interrupted wave. Join adjacent unstarted ranges and restored siblings
without crossing completed bytes or retry delays. If this leaves a
single suspended range, keep the recovery charge on its prefix and use
restored split slots for the unwritten suffix. Keep ordinary body
retries separate. Distribute the longest gaps first, using the origin ceiling
when calculating how much work to give each connection. Keep the
file width low enough to recover its siblings after another rejection.
Do not shorten active ranges during recovery or send same-origin range
backups for this interrupted file, even after the shared ceiling expires.
A cancelled response may still count toward the server's concurrency limit.

HTTP 429 cools down the submitted origin across jobs, using local backoff
when no usable hint exists. HTTP 503 does so when it includes `Retry-After`.
For the first 429 during opening, use the peak number of simultaneous
successful responses, capped below the rejected concurrency and with a
floor of one. For short files, also count successful requests sent
before the first successful headers. Their bodies can finish before
the next headers arrive. Later serial completions do not raise that
estimate. For concurrent opening probes, wait at least 500 ms for
late headers. Allow a full second if successful headers have already
arrived, so the origin can release cancelled streams. Always respect a
longer server delay. A single-source segmented transfer can observe late
headers for half the remaining cooldown, up to 600 ms. Other rejection waves
halve the applicable concurrency and round down to a power of two, with
a floor of one. Reduce the limit only once per wave. Keep the ceiling
for 30 seconds after cooldown and wake queued requests at expiry.
A large request that waited past expiry releases its host lease and
rejoins normal origin admission. Short batches keep their shared send
window throughout recovery.
For negotiated and HTTP/2 transfers, prefer pools with successful
responses on this origin during the same window. A server may still
count an idle connection and refuse a new one. Other origins keep
rotating through all pools. Ready alternatives can proceed during cooldown. After transient
exhaustion, the engine waits for the lane to drain or ten seconds,
refreshes candidates and allows one rescue round
with a new 30-second scheduled-wait budget. A second transient exhaustion
produces `DownloadFailure::Unavailable`. For pack files, a 403 or 404
from one replica leaves other transient failures eligible for rescue. Keep
the rejecting replica retired for the rest of the engine attempt.

### Name resolution

The `use_doh` setting, on by default, selects name resolution. The host applies
it with the transfer limits and attaches it to each download, installation and
account request; turning it off sends every lookup to the operating
system resolver. With DoH, direct lookups race weighted upstreams, with two
active per address family. Concurrent lookups for one name share a single
query, and answers stay cached for at least 60 seconds. If neither family
resolves within the DoH budget, the operating system resolves the name. Single-label hosts and local DNS suffixes use the system
resolver directly. Applications can supply more suffixes through `DohConfig`.
The transport handles IP literals and proxy requests without a DNS-over-HTTPS
lookup for the destination.

For direct file downloads from the official CurseForge and Modrinth CDNs,
the file client also queries system DNS so a local proxy can route by domain.
It collects unique IPv4 and IPv6 answers from the system and all configured
DoH providers within a bounded window. Concurrent transfers share the result.
The first verified TLS handshake determines the initial preference. New
connections use observed body throughput and occasionally try an unmeasured
address with a real request. The probes send no HTTP requests. A bandwidth
cap disables speculative handshakes and learning. Metadata, account requests
and room probes keep their own resolution policies.

Modpack icons and covers follow the launcher's DNS setting. Their separate
connection pools keep a DNS setting change effective on the next request.
Only HTTPS URLs on the approved provider CDNs are eligible, including on
redirects. Check all DNS answers for public addresses before connecting,
including system answers returned when DoH is unavailable.

Project description images use the system resolver so their external hosts follow
the user's network routing. Their desktop service shares an HTTP connection pool
and runtime, with up to eight active requests and a 15-second deadline covering
queueing and transfer.

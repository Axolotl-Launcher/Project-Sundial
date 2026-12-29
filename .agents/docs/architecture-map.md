<!-- SPDX-FileCopyrightText: 2026 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->
# Architecture vocabulary: drivers, adapters, core and modules

Four words describe where a piece of behaviour lives. Crate ownership and
resource access rules are in [crate ownership](crates.md); this page only maps
the vocabulary to paths in the repository.

## Drivers

A driver is a replaceable runtime capability port: the process asks for a
capability and the host decides which implementation provides it. Drivers live
in `backend/contracts/` and are implemented in `backend/owners/` or `backend/network/`.

| Capability | Port crate | Desktop implementation |
| --- | --- | --- |
| Metadata and file HTTP | `backend/contracts/network_spi` (`Network`, `FetchError`) | `backend/network` (`ReqwestNetwork`, mirror routing, DNS) |
| Download transport | `backend/contracts/download_spi` | `backend/owners/download_engine` (`DownloadEngine`) |
| Java runtimes | `backend/contracts/spi` (`Java`, `JavaMode`) | `backend/owners/launch` (`SystemJava`) |
| Process launching | `backend/contracts/spi` (`game::Launcher`, `game::ProcessLauncher`) | `backend/owners/launch` |
| Storage and paths | `backend/owners/storage` (`DataDir`, `GameDir`, `write_atomic`) | filesystem under the selected data root |
| Event bus and lifecycle | `backend/owners/event` (`EventEnvelope`, `LifecyclePhase`) | `backend/core/src/desktop/events.rs` (`DesktopLifecycle`) |
| UI and host shell | `backend/contracts/ui` and `frontend/app` | `host/entry` desktop process, `frontend/app` GPUI shell |

## Adapters

An adapter translates one external format or service into a port. The mod
loader adapters are Forge, NeoForge, Fabric, Legacy Fabric, Quilt and OptiFine,
all under `backend/owners/installation/loader` (`backend/owners/installation/loader/src/forge.rs`,
`neoforge.rs`, `lib.rs`, `installer.rs`, `maven_metadata.rs`). They implement
`axlauncher_spi::ModLoader` and declare what they need through
`ModLoader::capabilities`. Adapters translate version metadata and installer
recipes into the shared `LaunchProfile`. Installation and launch consume that
model, including conditional arguments, native libraries and processor data.
The adapter also returns a `VersionDocument` for verbatim persistence when a
game tree needs the source input.

Loader adapters are not drivers. A driver is a host capability that can be
swapped at the process boundary; a loader adapter is an owner-side translation
of a loader's metadata and installer format. OptiFine has no adapter in this
build and is reported as `LoaderError::Unsupported`.

## Core

`backend/core` sequences owners and drivers. It chooses an adapter, checks the
capabilities the adapter declares, and maps typed errors for the UI. Core does
not parse loader documents and does not own HTTP clients. The desktop
composition root in `backend/core/src/desktop/bootstrap/composition.rs` builds the
drivers a desktop session uses so tests and headless entry points can inject
substitutes. Downloads, catalog queries and Java discovery use those drivers.
Root reload and relocation retain them. Command timing uses the session's
monotonic clock.

## Modules

A module is a compile-time business owner crate such as `accounts`, `instances`,
`modpack`, `content_catalog`, `discover`, `downloads`, `rooms` or `lab`. Modules
are linked into the binary; they are not plugins. Frontend contributions such
as navigation pages and settings sections are registered at compile time in
`frontend/app/src/features.rs`. The settings feature's contributions register
section renderers, command reply handling and window-scoped deep-link actions.
The launcher does not load in-process dynamic libraries or scripts as plugins.

## Red lines

1. A loader adapter is never a driver and never gains filesystem, Java or
   launcher state access.
2. Uncontrolled runtimes do not enter the core path; external code runs out of
   process or in an explicitly capability-granted sandbox.
3. Do not extract a broad generic framework to look extensible. Keep fine
   grained SPI ports and declare capabilities instead.

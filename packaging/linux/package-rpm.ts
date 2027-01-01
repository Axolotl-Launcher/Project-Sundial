// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only


import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { fontLicenses } from "../font-licenses.ts";
import {
  EXECUTABLE,
  READABLE,
  argument,
  binaryArchitecture,
  copyInto,
  repoRoot,
  distributionVersion,
} from "./package.ts";

const binary = argument(process.argv[2], "axlauncher binary");
const outDir = argument(process.argv[3], "output directory");
const version = distributionVersion();
const architecture = binaryArchitecture(binary);
const top = mkdtempSync(join(tmpdir(), "axlauncher-rpm-"));
const name = `axlauncher-${version}-1.${architecture}.rpm`;

const DIRECTORIES = ["BUILD", "BUILDROOT", "RPMS", "SOURCES", "SPECS", "SRPMS", "db", "tmp"];

try {
  for (const directory of DIRECTORIES) {
    mkdirSync(join(top, directory), { recursive: true });
  }

  const sources = join(top, "SOURCES");
  copyInto(binary, join(sources, "axlauncher"), EXECUTABLE);
  copyInto(
    join(repoRoot, "packaging/linux/com.axolotl.axlauncher.desktop"),
    join(sources, "com.axolotl.axlauncher.desktop"),
    READABLE,
  );
  copyInto(
    join(repoRoot, "packaging/icons/axolotl-launcher.png"),
    join(sources, "axolotl-launcher.png"),
    READABLE,
  );
  copyInto(join(repoRoot, "LICENSES/GPL-3.0-only.txt"), join(sources, "copyright"), READABLE);
  for (const { name, source } of fontLicenses) {
    copyInto(source, join(sources, name), READABLE);
  }

  const spec = join(top, "SPECS/axlauncher.spec");
  writeFileSync(
    spec,
    `Name:           axlauncher
Version:        ${version}
Release:        1
Summary:        Minecraft launcher
License:        GPL-3.0-only AND OFL-1.1-RFN AND OFL-1.1
URL:            https://github.com/Axolotl-Launcher/Axolotl-2.0
BuildArch:      ${architecture}
# Vulkan replaced OpenGL as the game's default renderer, so the loader is a
# runtime dependency rather than an optional backend.
Requires:       vulkan-loader
# Dlopen'd by the toolkit, so the dependency generator cannot see them.
Requires:       fontconfig
Requires:       freetype

%global debug_package %{nil}
%global __strip /bin/true
%global _build_id_links none

%description
Axolotl installs, launches and manages Minecraft instances. It reads
the upstream manifests, bundles no Mojang code, and keeps its own data under
AXLauncher in the system data directory.

%install
install -Dm755 %{_sourcedir}/axlauncher %{buildroot}%{_bindir}/axlauncher
install -Dm644 %{_sourcedir}/com.axolotl.axlauncher.desktop \\
  %{buildroot}%{_datadir}/applications/com.axolotl.axlauncher.desktop
install -Dm644 %{_sourcedir}/axolotl-launcher.png \\
  %{buildroot}%{_datadir}/icons/hicolor/512x512/apps/axolotl-launcher.png
install -Dm644 %{_sourcedir}/copyright %{buildroot}%{_docdir}/axlauncher/copyright
install -Dm644 -t %{buildroot}%{_docdir}/axlauncher %{_sourcedir}/*-OFL.txt

%files
%{_bindir}/axlauncher
%{_datadir}/applications/com.axolotl.axlauncher.desktop
%{_datadir}/icons/hicolor/512x512/apps/axolotl-launcher.png
%{_docdir}/axlauncher/copyright
%license %{_docdir}/axlauncher/*-OFL.txt
`,
  );

  execFileSync(
    "rpmbuild",
    [
      "--define",
      `_topdir ${top}`,
      "--define",
      "_prefix /usr",
      "--define",
      "_docdir /usr/share/doc",
      "--define",
      `_dbpath ${join(top, "db")}`,
      "--define",
      `_tmppath ${join(top, "tmp")}`,
      "-bb",
      spec,
    ],
    { stdio: ["ignore", "ignore", "inherit"], env: { ...process.env, SOURCE_DATE_EPOCH: "0" } },
  );

  mkdirSync(outDir, { recursive: true });
  copyFileSync(join(top, `RPMS/${architecture}`, name), join(outDir, name));
} finally {
  rmSync(top, { recursive: true, force: true });
}

# SPDX-FileCopyrightText: 2026-2027 Axolotl Team
# SPDX-License-Identifier: GPL-3.0-only


{
  newest,
  pkgs,
  version,
  meta,
}:
pkgs.runCommand "axlauncher-${version}" { inherit meta; } ''
  mkdir -p "$out/bin"
  ln -s ${newest}/bin/axlauncher "$out/bin/axlauncher"
  install -Dm644 -t "$out/share/doc/axlauncher" \
    ${newest}/share/doc/axlauncher/{NotoSansSC,Onest}-OFL.txt
  install -Dm644 ${../packaging/linux/com.axolotl.axlauncher.desktop} \
    "$out/share/applications/com.axolotl.axlauncher.desktop"
  install -Dm644 ${../packaging/icons/axolotl-launcher.png} \
    "$out/share/icons/hicolor/512x512/apps/axolotl-launcher.png"
''

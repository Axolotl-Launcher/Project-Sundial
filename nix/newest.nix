# SPDX-FileCopyrightText: 2026-2027 Axolotl Team
# SPDX-License-Identifier: GPL-3.0-only


{
  craneLib,
  common,
  lib,
  pkgs,
}:
let
  inherit (common) src version meta;

  args = {
    pname = "axlauncher-newest";
    inherit version src meta;
    strictDeps = true;
    nativeBuildInputs = with pkgs; [
      cmake
      patchelf
      perl
      pkg-config
    ];
    buildInputs = with pkgs; [
      fontconfig
      freetype
      libx11
      libxcb
      libxkbcommon
      vulkan-loader
      wayland
    ];
    cargoLock = ../Cargo.lock;
    env.CARGO_NET_OFFLINE = "true";
    doCheck = false;
    doNotPostBuildInstallCargoBinaries = true;
    dontPatchELF = true;
  };

  storeRpath = lib.concatStringsSep ":" [
    "${pkgs.wayland}/lib"
    "${pkgs.vulkan-loader}/lib"
    "/run/opengl-driver/lib"
  ];
  deps = craneLib.buildDepsOnly args;
in
{
  inherit deps;

  binary = craneLib.buildPackage (
    args
    // {
      cargoArtifacts = deps;
      buildPhase = common.buildPhase { };
      outputs = [
        "out"
        "workerProbe"
      ];
      installPhase = common.installPhase;
      postFixup = ''
        patchelf --add-rpath '${storeRpath}' "$out/bin/axlauncher"
        # Install the probe after fixup so it keeps the exact bytes embedded
        # in the platform binary.
        install -Dm644 libseed-map.so "$workerProbe/seed-map-image"
        # The install hooks rewrite toolchain and vendored-source paths in the
        # platform binary, including the embedded worker bytes. Normalize the
        # standalone image the same way so the launcher can verify it byte for
        # byte at startup.
        removeReferencesToVendoredSources "$workerProbe"
        removeReferencesToRustToolchain "$workerProbe"
      '';
    }
  );
}

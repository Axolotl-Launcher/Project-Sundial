# SPDX-FileCopyrightText: 2026-2027 Axolotl Team
# SPDX-License-Identifier: GPL-3.0-only


{
  common,
  craneLib,
  lib,
  pkgs,
  pkgsOld,
  target,
  toolchain,
}:
let
  inherit (common) src version meta;

  vendorDir = craneLib.vendorCargoDeps { cargoLock = ../Cargo.lock; };

  dummySrc = craneLib.mkDummySrc {
    inherit src;
  };

  remap = lib.concatStringsSep " " [
    "--remap-path-prefix=${toolchain}=/build/toolchain"
    "--remap-path-prefix=${vendorDir}=/build/vendor"
    "--remap-path-prefix=${stdenvOld.cc}=/build/cc"
    "--remap-path-prefix=${pkgsOld.glibc}=/build/glibc"
    "--remap-path-prefix=${pkgsOld.fontconfig}=/build/fontconfig"
    "--remap-path-prefix=${pkgsOld.freetype}=/build/freetype"
    "--remap-path-prefix=${pkgsOld.libxkbcommon}=/build/xkbcommon"
    "--remap-path-prefix=${pkgsOld.xorg.libX11}=/build/x11"
    "--remap-path-prefix=${pkgsOld.xorg.libxcb}=/build/xcb"
  ];

  cargoLinkerVariable = "CARGO_TARGET_${target.cargoTarget}_LINKER";

  stdenvOld = pkgsOld.gcc11Stdenv;

  shared = {
    strictDeps = true;
    dontConfigure = true;
    dontFixup = true;

    CC = "${stdenvOld.cc}/bin/cc";
    CXX = "${stdenvOld.cc}/bin/c++";
    CMAKE_C_COMPILER = "${stdenvOld.cc}/bin/cc";
    CMAKE_CXX_COMPILER = "${stdenvOld.cc}/bin/c++";
    "${cargoLinkerVariable}" = "${stdenvOld.cc}/bin/cc";

    nativeBuildInputs = [
      pkgsOld.cmake
      pkgsOld.patchelf
      pkgsOld.perl
      pkgsOld.pkg-config
      toolchain
    ];

    buildInputs = [
      pkgsOld.fontconfig
      pkgsOld.freetype
      pkgsOld.libxkbcommon
      pkgsOld.xorg.libX11
      pkgsOld.xorg.libxcb
    ];
  };

  environment = ''
    # The rust toolchain propagates its own gcc into PATH, so `cc` would
    # otherwise be the compiler of the current nixpkgs and record symbols from
    # its glibc. Put the 22.11 toolchain first for every build script.
    export PATH="${stdenvOld.cc}/bin:${pkgsOld.binutils}/bin:$PATH"

    export RUSTFLAGS="--remap-path-prefix=$PWD=/build/src --remap-path-prefix=$NIX_BUILD_TOP=/build ${remap}"

    export CARGO_HOME="$TMPDIR/cargo-home"
    mkdir -p "$CARGO_HOME"
    cat ${vendorDir}/config.toml >> "$CARGO_HOME/config.toml"
  '';

  deps = stdenvOld.mkDerivation (
    shared
    // {
      pname = "axlauncher-legacy-deps";
      inherit version;

      src = dummySrc;

      buildPhase =
        environment
        + common.buildPhase {

          smoke = false;
        };

      installPhase = ''
        mkdir -p "$out"
        cp -a target "$out/target"
      '';
    }
  );
in
{
  inherit deps;

  binary = stdenvOld.mkDerivation (
    shared
    // {
      pname = "axlauncher-legacy";
      inherit version src meta;

      buildPhase = ''
        cp -a ${deps}/target target
        # The copy comes from the store, so cargo cannot take its build lock
        # until the tree is writable.
        chmod -R u+w target
      ''
      + environment
      + common.buildPhase { };

      installPhase = common.installPhase + ''
        patchelf --set-interpreter ${target.interpreter} \
          --set-rpath '$ORIGIN/../lib' "$out/bin/axlauncher"
      '';
    }
  );
}

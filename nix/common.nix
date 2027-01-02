# SPDX-FileCopyrightText: 2026-2027 Axolotl Team
# SPDX-License-Identifier: GPL-3.0-only

{ lib }:
let
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.lock
      ../vendor/cubiomes
      ../backend/owners/lab/banner/assets
      ../frontend/lab/src/banner_designer/assets
      ../backend/owners/lab/seed_map/src/assets
      ../frontend/lab/src/seed_map/icons
      ../backend/owners/lab/recipe/assets
      ../frontend/lab/src/recipe_generator/assets
      ../frontend/lab/src/workshop/assets
      ../backend/workers/host/seed-map
      ../.cargo/config.toml
      ../packaging/icons
      ../frontend/app/assets
      ../frontend/render/src/shaders
      ../frontend/ui/assets
      ../frontend/content-render/assets
      ../shared/i18n/locales
      ../shared/lab-minecraft/assets
      ../backend/owners/content/content_names/data
      ../backend/owners/crash_analysis/rules/common.toml
      (lib.fileset.fileFilter (file: file.name == "Cargo.toml") ../.)
      (lib.fileset.fileFilter (file: file.hasExt "rs") ../.)
    ];
  };

  manifest = lib.importTOML ../Cargo.toml;
  smokeWorker = ''
    smoke_worker() {
      if printf '\012\000\000\000"Shutdown"' |
          AXLAUNCHER_LOG_FILE=off AXLAUNCHER_LOG_ROOT="$PWD/worker-logs" \
            AXLAUNCHER_LOG_KIND="$2" \
            "$1" --axlauncher-worker "$2" "$3" > worker-ready.frame &&
          printf '\007\000\000\000"Ready"' | cmp - worker-ready.frame; then
        return 0
      fi
      echo "The $2 worker did not return the expected Ready frame." >&2
      od -An -tx1 worker-ready.frame >&2
      return 1
    }
  '';
in
{
  inherit src;

  version = manifest.workspace.package.version;

  meta = {
    description = "Axolotl-2.0, a Minecraft launcher";
    homepage = manifest.workspace.package.repository;
    license = with lib.licenses; [ gpl3Only ofl ];
    mainProgram = "axlauncher";
    platforms = builtins.attrNames (import ./platforms.nix);
  };

  glibcFloor = "2.35";

  buildPhase =
    {
      smoke ? true,
    }:
    let
      report = lib.optionalString smoke " --message-format=json-render-diagnostics > cargo-messages.jsonl";
    in
    ''
      runHook preBuild

      cargo build --locked --offline --release -p axlauncher_platform_linux --bin axlauncher${report}

      ${lib.optionalString smoke ''
        # Use the image selected by include_bytes! even when Cargo has cached multiple builds.
        image=$(perl -MJSON::PP -ne '
          my $message = decode_json($_);
          next unless $message->{reason} eq "build-script-executed";
          for my $entry (@{$message->{env}}) {
            print "$entry->[1]\n" if $entry->[0] eq "AXLAUNCHER_SEED_MAP_IMAGE";
          }
        ' cargo-messages.jsonl)
        if [ ! -f "$image" ]; then
          echo "Cargo did not report a unique Seed Map worker image." >&2
          exit 1
        fi
        cp "$image" libseed-map.so
        ${smokeWorker}
        smoke_worker "$PWD/target/release/axlauncher" seed-map "$PWD/libseed-map.so"
      ''}

      runHook postBuild
    '';

  installPhase = ''
    runHook preInstall

    install -Dm755 target/release/axlauncher "$out/bin/axlauncher"
    install -Dm644 -t "$out/share/doc/axlauncher" \
      frontend/ui/assets/NotoSansSC-OFL.txt frontend/ui/assets/Onest-OFL.txt

    runHook postInstall
  '';
}

# SPDX-FileCopyrightText: 2026 Axolotl Team
# SPDX-License-Identifier: GPL-3.0-only

# What every artifact shares: the cargo inputs, the workspace metadata, the
# glibc floor and the build steps for the embedded worker libraries.

{ lib }:
let
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.lock
      ../vendor/cubiomes
      # Banner designer embeds its pattern masks and tool cover image.
      ../backend/owners/lab/banner/assets
      ../frontend/lab/src/banner_designer/assets
      ../vendor/zbus/README.md
      ../backend/owners/lab/seed_map/src/assets
      ../frontend/lab/src/seed_map/icons
      ../frontend/lab/src/workshop/assets
      ../backend/workers/host/seed-map
      ../.cargo/config.toml
      # frontend/ui embeds the window icon and font faces with include_bytes!.
      ../packaging/icons
      ../frontend/app/assets
      ../frontend/render/src/shaders
      ../frontend/ui/assets
      ../frontend/content-render/assets
      ../shared/i18n/locales
      # The names index build script embeds the schema and seed data.
      ../backend/owners/content/content_names/data
      # Crash analysis embeds its diagnosis rules with include_str!.
      ../backend/owners/crash_analysis/rules/common.toml
      (lib.fileset.fileFilter (file: file.name == "Cargo.toml") ../.)
      (lib.fileset.fileFilter (file: file.hasExt "rs") ../.)
    ];
  };

  # Read the workspace manifest from the tree, not from the filtered source:
  # the filtered path is a derivation, and reading it would make evaluation
  # depend on building it, which `nix flake check --no-build` refuses.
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

  # Crane stubs every local crate for the dependency build. Registry crates
  # such as secret-service need the real patched zbus API even in this stage.
  extraDummyScript = ''
    cp -R --remove-destination ${../vendor/zbus}/. "$out/vendor/zbus/"
  '';

  version = manifest.workspace.package.version;

  meta = {
    description = "Axolotl-2.0, a Minecraft launcher";
    homepage = manifest.workspace.package.repository;
    license = with lib.licenses; [ gpl3Only ofl ];
    mainProgram = "axlauncher";
    platforms = builtins.attrNames (import ./platforms.nix);
  };

  # Symbols baked at link time decide the floor, so this is the oldest glibc the
  # legacy build may be linked against.
  glibcFloor = "2.35";

  buildPhase =
    {
      # The legacy dependency stage compiles a dummy launcher, so it cannot
      # execute the worker handshake. The real artifacts run it where supported.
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

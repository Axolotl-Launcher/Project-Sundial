# SPDX-FileCopyrightText: 2026-2027 Axolotl Team
# SPDX-License-Identifier: GPL-3.0-only

{
  description = "Axolotl-2.0";

  inputs = {
    self.submodules = true;
    crane.url = "github:ipetkov/crane";
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    nixpkgs-old.url = "github:NixOS/nixpkgs/nixos-22.11";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  nixConfig = {
    extra-substituters = [
      "https://axlmc-cache.cachix.org"
      "https://axlmc.cachix.org"
    ];
    extra-trusted-public-keys = [
      "axlmc-cache.cachix.org-1:YuaV70KXFk+xbrhP/LMdCfh/ob6bEzEaDEtLsgWNwrM="
      "axlmc.cachix.org-1:dmsRJqFQqLMfvRveerHV3DxDCW1wq1N+TX1+dryYWZU="
    ];
  };

  outputs =
    {
      self,
      crane,
      nixpkgs,
      nixpkgs-old,
      rust-overlay,
    }:
    let
      inherit (nixpkgs) lib;
      systems = builtins.attrNames (import ./nix/platforms.nix);

      perSystem =
        system:
        let
          pkgs = import nixpkgs {
            inherit system;
            overlays = [ rust-overlay.overlays.default ];
          };
          pkgsOld = import nixpkgs-old { inherit system; };
          toolchain = pkgs.rust-bin.stable."1.100.0".minimal.override {
            extensions = [
              "clippy"
              "rust-src"
              "rustfmt"
            ];
          };
          package = import ./nix {
            inherit pkgs pkgsOld toolchain;
            inherit (pkgs) lib;
            craneLib = (crane.mkLib pkgs).overrideToolchain toolchain;
          };
        in
        {
          packages = package.packages // {
            default = package.packages.axlauncher;
          };

          inherit (package) checks;

          bin = package.bin;

          apps.default = {
            type = "app";
            program = "${package.packages.axlauncher}/bin/axlauncher";
            meta.description = "Axolotl-2.0";
          };

          devShells.default = pkgs.mkShell {
            inputsFrom = [ package.bin.newest ];
            packages = [
              toolchain
              pkgs.nodejs_26
            ];
          };

          formatter = pkgs.nixfmt;
        };
    in
    {
      packages = lib.genAttrs systems (system: (perSystem system).packages);
      checks = lib.genAttrs systems (system: (perSystem system).checks);
      __axlbin = lib.genAttrs systems (system: (perSystem system).bin);
      apps = lib.genAttrs systems (system: (perSystem system).apps);
      devShells = lib.genAttrs systems (system: (perSystem system).devShells);
      formatter = lib.genAttrs systems (system: (perSystem system).formatter);
    };
}

{
  description = "";

  inputs = {
    coolheaded = {
      inputs = {
        flakeParts.follows = "flake-parts";
        gitHooksNix.follows = "git-hooks-nix";
        nixpkgs.follows = "nixpkgs";
        pyprojectBuildSystems.follows = "";
        pyprojectNix.follows = "";
        treefmtNix.follows = "treefmt-nix";
        uv2nix.follows = "";
      };
      url = "github:Kh05ifr4nD/coolheaded";
    };
    flake-parts = {
      inputs.nixpkgs-lib.follows = "nixpkgs";
      url = "github:hercules-ci/flake-parts";
    };
    git-hooks-nix = {
      inputs.flake-compat.follows = "";
      inputs.nixpkgs.follows = "nixpkgs";
      url = "github:cachix/git-hooks.nix";
    };
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    rust-overlay = {
      inputs.nixpkgs.follows = "nixpkgs";
      url = "github:oxalica/rust-overlay";
    };
    treefmt-nix = {
      inputs.nixpkgs.follows = "nixpkgs";
      url = "github:numtide/treefmt-nix";
    };
  };

  outputs =
    inputs:
    inputs.flake-parts.lib.mkFlake { inherit inputs; } {
      systems = [ "aarch64-darwin" ];

      imports = [
        ./flake/checks.nix
        ./flake/dev-shell.nix
        ./flake/hooks.nix
        ./flake/packages.nix
        ./flake/treefmt.nix
        inputs.git-hooks-nix.flakeModule
        inputs.treefmt-nix.flakeModule
      ];

      perSystem =
        { system, ... }:
        let
          pkgs = import inputs.nixpkgs {
            inherit system;
            overlays = [
              inputs.coolheaded.overlays.default
              inputs.rust-overlay.overlays.default
            ];
          };
          fs = pkgs.lib.fileset;
          cargoPackage = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).workspace.package;
          workspaceEdition = cargoPackage.edition;
          workspaceVersion = cargoPackage.version;
          rustToolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
          rustPlatform = pkgs.makeRustPlatform {
            cargo = rustToolchain;
            rustc = rustToolchain;
          };
          mkRustPackage =
            args:
            rustPlatform.buildRustPackage (
              {
                auditable = false;
                cargoLock.lockFile = ./Cargo.lock;
                doCheck = false;
                version = workspaceVersion;
              }
              // args
            );
          rustFiles = fs.unions [
            ./Cargo.lock
            ./Cargo.toml
            (fs.fileFilter (file: file.name == "Cargo.toml" || file.hasExt "rs") ./crates)
          ];
          rustSrc = fs.toSource {
            fileset = rustFiles;
            root = ./.;
          };
          clippySrc = fs.toSource {
            fileset = fs.unions [
              ./clippy.toml
              rustFiles
            ];
            root = ./.;
          };
          verus = pkgs.coolheaded.verus.override { inherit rustToolchain; };
          verusfmt = pkgs.coolheaded.verusfmt.override { rustfmt = rustToolchain; };
        in
        {
          _module.args = {
            inherit
              clippySrc
              mkRustPackage
              pkgs
              rustSrc
              rustToolchain
              verus
              verusfmt
              workspaceEdition
              ;
          };
        };
    };
}

{
  description = "";

  inputs = {
    # keep-sorted start block=yes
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
    # keep-sorted end
  };

  outputs =
    inputs:
    inputs.flake-parts.lib.mkFlake { inherit inputs; } {
      imports = [
        # keep-sorted start
        ./flake/checks.nix
        ./flake/dev-shell.nix
        ./flake/hooks.nix
        ./flake/packages.nix
        ./flake/treefmt.nix
        ./flake/verus.nix
        inputs.git-hooks-nix.flakeModule
        inputs.treefmt-nix.flakeModule
        # keep-sorted end
      ];
      perSystem =
        { system, ... }:
        let
          cargoManifest = builtins.fromTOML (builtins.readFile ./Cargo.toml);
          clippySrc = fs.toSource {
            fileset = fs.unions [
              rustFiles
              ./clippy.toml
            ];
            root = ./.;
          };
          fs = pkgs.lib.fileset;
          pkgs = import inputs.nixpkgs {
            overlays = [ inputs.rust-overlay.overlays.default ];
            inherit system;
          };
          rustFiles = fs.unions [
            ./Cargo.toml
            ./Cargo.lock
            (fs.fileFilter (file: file.name == "Cargo.toml" || file.hasExt "rs") ./crates)
          ];
          rustPlatform = pkgs.makeRustPlatform {
            cargo = rustToolchain;
            rustc = rustToolchain;
          };
          rustSrc = fs.toSource {
            fileset = rustFiles;
            root = ./.;
          };
          rustToolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
          workspaceEdition = cargoManifest.workspace.package.edition;
          workspaceVersion = cargoManifest.workspace.package.version;
        in
        {
          _module.args = {
            inherit
              clippySrc
              pkgs
              rustPlatform
              rustSrc
              rustToolchain
              workspaceEdition
              workspaceVersion
              ;
          };
        };
      systems = [ "aarch64-darwin" ];
    };
}

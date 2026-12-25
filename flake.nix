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
        ./flake/devshell.nix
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
          pkgs = import inputs.nixpkgs {
            overlays = [ inputs.rust-overlay.overlays.default ];
            inherit system;
          };
          rustPlatform = pkgs.makeRustPlatform {
            cargo = rustToolchain;
            rustc = rustToolchain;
          };
          rustSrc = builtins.path {
            filter =
              path: _type:
              let
                rel = pkgs.lib.removePrefix "${toString ./.}/" (toString path);
              in
              rel == "Cargo.lock"
              || rel == "Cargo.toml"
              || rel == "clippy.toml"
              || rel == "crates"
              || pkgs.lib.hasPrefix "crates/" rel
              || rel == "rustfmt.toml";
            name = "jimisights-rust-src";
            path = ./.;
          };
          rustToolchain =
            let
              tc = (builtins.fromTOML (builtins.readFile ./rust-toolchain.toml)).toolchain;
            in
            pkgs.rust-bin.stable.${tc.channel}.${tc.profile}.override {
              extensions = tc.components ++ [
                # keep-sorted start
                "rust-analyzer"
                "rust-src"
                # keep-sorted end
              ];
            };
        in
        {
          _module.args = {
            inherit
              # keep-sorted start
              pkgs
              rustPlatform
              rustSrc
              rustToolchain
              # keep-sorted end
              ;
          };
        };
      systems = [
        # keep-sorted start
        "aarch64-darwin"
        "x86_64-linux"
        # keep-sorted end
      ];
    };
}

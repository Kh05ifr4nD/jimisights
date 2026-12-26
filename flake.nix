{
  description = "";

  inputs = {
    coolheaded = {
      inputs = {
        flakeParts.follows = "";
        gitHooksNix.follows = "";
        nixpkgs.follows = "nixpkgs";
        pyprojectBuildSystems.follows = "";
        pyprojectNix.follows = "";
        treefmtNix.follows = "";
        uv2nix.follows = "";
      };
      url = "github:Kh05ifr4nD/coolheaded";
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
    let
      system = "aarch64-darwin";
      pkgs = import inputs.nixpkgs {
        inherit system;
        overlays = [ inputs.rust-overlay.overlays.default ];
      };
      inherit (pkgs) lib;
      fs = lib.fileset;
      cargoPackage = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).workspace.package;
      rustToolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
      rustPlatform = pkgs.makeRustPlatform {
        cargo = rustToolchain;
        rustc = rustToolchain;
      };
      mkRustPackage =
        args:
        rustPlatform.buildRustPackage (
          {
            inherit (cargoPackage) version;
            auditable = false;
            cargoLock.lockFile = ./Cargo.lock;
            doCheck = false;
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
      jimisights = mkRustPackage {
        RUSTFLAGS = "-C link-arg=-Wl,-x";
        meta = {
          license = lib.licenses.agpl3Plus;
          mainProgram = "jimisights";
        };
        pname = "jimisights";
        src = rustSrc;
      };
      dev = import ./flake/dev.nix {
        inherit
          inputs
          jimisights
          mkRustPackage
          pkgs
          rustFiles
          rustSrc
          rustToolchain
          system
          ;
        workspaceEdition = cargoPackage.edition;
      };
    in
    {
      checks.${system} = dev.checks;
      devShells.${system}.default = dev.devShell;
      formatter.${system} = dev.formatter;
      packages.${system} = {
        default = jimisights;
        inherit jimisights;
      };
    };
}

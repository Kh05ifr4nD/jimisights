{
  inputs,
  jimisights,
  mkRustPackage,
  pkgs,
  rustFiles,
  rustSrc,
  rustToolchain,
  system,
  workspaceEdition,
}:
let
  inherit (pkgs) lib;
  fs = lib.fileset;

  devPkgs = pkgs.extend inputs.coolheaded.overlays.default;
  verus = devPkgs.coolheaded.verus.override { inherit rustToolchain; };
  verusfmt = devPkgs.coolheaded.verusfmt.override { rustfmt = rustToolchain; };

  clippySrc = fs.toSource {
    fileset = fs.unions [
      ../clippy.toml
      rustFiles
    ];
    root = ../.;
  };

  mkRustCheck =
    args:
    mkRustPackage (
      {
        dontFixup = true;
        installPhase = ''
          runHook preInstall
          touch "$out"
          runHook postInstall
        '';
      }
      // args
    );

  verusCoreFiles = [
    "crates/jimisights-core/src/*.rs"
    "crates/jimisights-core/src/**/*.rs"
  ];
  verusfmtWrapper = pkgs.writeShellApplication {
    name = "verusfmt-wrapper";
    runtimeInputs = [ verusfmt ];
    text = ''
      for f in "$@"; do
        if ! verusfmt --edition ${workspaceEdition} --check "$f" >/dev/null 2>&1; then
          verusfmt --edition ${workspaceEdition} "$f"
        fi
      done
    '';
  };

  treefmtEval = inputs.treefmt-nix.lib.evalModule pkgs {
    projectRootFile = "flake.nix";
    programs = {
      deadnix.enable = true;
      nixfmt = {
        enable = true;
        strict = true;
      };
      rustfmt = {
        enable = true;
        package = rustToolchain;
      };
      tombi.enable = true;
    };
    settings.formatter = {
      nixfmt.priority = 1;
      rustfmt.excludes = verusCoreFiles;
      tombi.options = lib.mkAfter [ "--quiet" ];
      verusfmt = {
        command = lib.getExe verusfmtWrapper;
        includes = verusCoreFiles;
      };
    };
  };
  formatter = treefmtEval.config.build.wrapper;

  preCommit = inputs.git-hooks-nix.lib.${system}.run {
    src = inputs.self.outPath;
    excludes = [ "\\.lock$" ];
    hooks = {
      add-dco = {
        enable = true;
        entry = lib.getExe (
          pkgs.writeShellApplication {
            name = "add-dco";
            runtimeInputs = [ pkgs.gitMinimal ];
            text = ''
              ident=$(git var GIT_COMMITTER_IDENT)
              signoff="''${ident%%> *}>"
              git interpret-trailers --in-place --if-exists doNothing \
                --trailer "Signed-off-by: $signoff" "$1"
            '';
          }
        );
        stages = [ "commit-msg" ];
      };
      check-merge-conflicts.enable = true;
      end-of-file-fixer.enable = true;
      source-max-lines = {
        args = [
          "ENDFILE { if (FNR > 1024) { printf \"%s: %d lines (limit 1024)\\n\", FILENAME, FNR; rc = 1 } } END { exit rc }"
        ];
        enable = true;
        entry = lib.getExe pkgs.gawk;
        files = "\\.(nix|rs)$";
      };
      statix.enable = true;
      tombi = {
        enable = true;
        entry = "${lib.getExe pkgs.tombi} lint --offline --quiet";
        files = "\\.toml$";
      };
      treefmt = {
        enable = true;
        package = formatter;
      };
      trim-trailing-whitespace.enable = true;
    };
  };

  devToolchain = rustToolchain.override (prev: {
    extensions = (prev.extensions or [ ]) ++ [
      "rust-analyzer"
      "rust-src"
    ];
  });
in
{
  checks = {
    clippy = mkRustCheck {
      buildPhase = ''
        runHook preBuild
        cargo clippy --offline --workspace --all-targets -- -D warnings
        runHook postBuild
      '';
      pname = "jimisights-clippy";
      src = clippySrc;
    };
    package = jimisights;
    pre-commit = preCommit;
    verus = mkRustCheck {
      buildPhase = ''
        runHook preBuild
        cargo verus focus --offline -p jimisights-core
        runHook postBuild
      '';
      nativeBuildInputs = [ verus ];
      pname = "jimisights-verus";
      src = rustSrc;
    };
  };

  devShell = pkgs.mkShell {
    name = "jimisights";
    packages = [
      devToolchain
      verus
      verusfmt
    ]
    ++ preCommit.enabledPackages;
    shellHook = ''
      {
        ${preCommit.shellHook}
      } 1>&2
    '';
  };

  inherit formatter;
}
